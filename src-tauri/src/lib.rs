mod apps;
mod commands;
mod config;
mod detect;
mod hotkey;
mod icon;
mod release;
mod state;
mod window;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};

pub static SUPPRESS_HIDE: AtomicBool = AtomicBool::new(false);
pub static EXITING: AtomicBool = AtomicBool::new(false);

pub(crate) fn cleanup_old_logs(directory: &std::path::Path, retention: std::time::Duration) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    let now = std::time::SystemTime::now();
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if !path.is_file()
            || !entry
                .file_name()
                .to_string_lossy()
                .starts_with("keydock.log")
        {
            continue;
        }
        let expired = entry
            .metadata()
            .ok()
            .and_then(|metadata| metadata.modified().ok())
            .and_then(|modified| now.duration_since(modified).ok())
            .map(|age| age > retention)
            .unwrap_or(false);
        if expired {
            match std::fs::remove_file(&path) {
                Ok(_) => tracing::info!(path = %path.display(), "已清理过期日志"),
                Err(err) => tracing::warn!(path = %path.display(), "清理过期日志失败：{err}"),
            }
        }
    }
}

fn install_panic_hook() {
    std::panic::set_hook(Box::new(|panic_info| {
        let message = panic_info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| {
                panic_info
                    .payload()
                    .downcast_ref::<String>()
                    .map(String::as_str)
            })
            .unwrap_or("未知 panic");
        let location = panic_info
            .location()
            .map(|location| {
                format!(
                    "{}:{}:{}",
                    location.file(),
                    location.line(),
                    location.column()
                )
            })
            .unwrap_or_else(|| "未知位置".into());
        let backtrace = std::backtrace::Backtrace::force_capture();
        tracing::error!(%location, %backtrace, "KeyDock 未处理 panic：{message}");
    }));
}

fn setup_config_watcher(app: &tauri::AppHandle) -> Result<(), String> {
    use notify::{RecursiveMode, Watcher};

    let path = app.state::<state::AppState>().config_path.clone();
    let directory = path
        .parent()
        .map(|parent| parent.to_path_buf())
        .ok_or_else(|| "配置路径没有父目录".to_string())?;
    let (sender, receiver) = std::sync::mpsc::channel();
    let mut watcher = notify::recommended_watcher(
        move |event: notify::Result<notify::Event>| {
            let _ = sender.send(event);
        },
    )
    .map_err(|e| format!("创建配置监听器失败：{e}"))?;
    watcher
        .watch(&directory, RecursiveMode::NonRecursive)
        .map_err(|e| format!("监听配置目录失败：{e}"))?;

    let handle = app.clone();
    std::thread::Builder::new()
        .name("keydock-config-watch".into())
        .spawn(move || {
            // 监听器必须随接收线程存活，否则 drop 后会停止收到事件。
            let _watcher = watcher;
            while let Ok(event) = receiver.recv() {
                let relevant = event
                    .as_ref()
                    .map(|event| {
                        matches!(
                            event.kind,
                            notify::EventKind::Create(_)
                                | notify::EventKind::Modify(_)
                                | notify::EventKind::Remove(_)
                        ) && event.paths.iter().any(|candidate| candidate == &path)
                    })
                    .unwrap_or(false);
                if !relevant || !path.exists() {
                    continue;
                }

                // 编辑器一次保存常产生多个事件，合并后读取最终内容。
                std::thread::sleep(std::time::Duration::from_millis(150));
                while receiver.try_recv().is_ok() {}

                let mut loaded = match config::load_or_create(&path) {
                    Ok(config) => config,
                    Err(err) => {
                        tracing::error!("KeyDock 配置热加载失败：{err}");
                        continue;
                    }
                };
                let serialized = match serde_json::to_string(&loaded) {
                    Ok(value) => value,
                    Err(err) => {
                        tracing::error!("KeyDock 配置序列化失败：{err}");
                        continue;
                    }
                };
                let state = handle.state::<state::AppState>();
                let changed = match state.config.lock() {
                    Ok(mut current) => {
                        let current_serialized = serde_json::to_string(&*current).ok();
                        if current_serialized.as_deref() == Some(serialized.as_str()) {
                            false
                        } else {
                            let previous = current.settings.clone();
                            if previous.hotkey != loaded.settings.hotkey {
                                loaded.settings.hotkey_notice_dismissed = false;
                            }
                            match commands::apply_runtime_settings(
                                &handle,
                                &state,
                                &previous,
                                &loaded.settings,
                                false,
                            ) {
                                Ok(_) => {
                                    *current = loaded;
                                    true
                                }
                                Err(err) => {
                                    tracing::error!("KeyDock 配置热加载已取消：{err}");
                                    false
                                }
                            }
                        }
                    }
                    Err(_) => false,
                };
                if changed {
                    tracing::info!("检测到外部配置变更，已热加载");
                    let _ = handle.emit("config-changed", ());
                }
            }
        })
        .map_err(|e| format!("启动配置监听线程失败：{e}"))?;
    Ok(())
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "打开 KeyDock", true, None::<&str>)?;
    let config_item = MenuItem::with_id(app, "config", "应用配置", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出 KeyDock", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &config_item, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id("keydock-tray")
        .tooltip("KeyDock")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => window::show(app),
            "config" => {
                window::show(app);
                let _ = app.emit("navigate", "config");
            }
            "quit" => {
                EXITING.store(true, Ordering::SeqCst);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                window::toggle(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::show(app);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let home = app.path().home_dir()?;
            let local_dir = app.path().app_local_data_dir()?;
            let logs_dir = local_dir.join("logs");
            let file_appender = tracing_appender::rolling::daily(&logs_dir, "keydock.log");
            if let Err(err) = tracing_subscriber::fmt()
                .with_ansi(false)
                .with_max_level(tracing::Level::INFO)
                .with_writer(file_appender)
                .try_init()
            {
                eprintln!("KeyDock 日志初始化失败：{err}");
            }
            install_panic_hook();
            cleanup_old_logs(
                &logs_dir,
                std::time::Duration::from_secs(14 * 24 * 60 * 60),
            );
            tracing::info!(version = env!("CARGO_PKG_VERSION"), "KeyDock 启动");

            let config_path = home.join(".keydock").join("apps.config.json");
            let loaded = config::load_or_create(&config_path).unwrap_or_else(|err| {
                tracing::error!("KeyDock 配置加载失败：{err}");
                config::ConfigFile::default()
            });
            let auto_start = loaded.settings.auto_start;
            let stats_path = home.join(".keydock").join("stats.json");
            let stats = config::load_stats(&stats_path).unwrap_or_else(|err| {
                tracing::error!("KeyDock 启动统计加载失败：{err}");
                config::StatsFile::new()
            });

            app.manage(state::AppState {
                config_path,
                config: Mutex::new(loaded),
                stats_path,
                stats: Mutex::new(stats),
                active_hotkey: Mutex::new(None),
                hotkey_warning: Mutex::new(None),
                cancels: Mutex::new(HashMap::new()),
                http: reqwest::Client::builder()
                    .connect_timeout(std::time::Duration::from_secs(10))
                    .build()
                    .expect("构建 HTTP 客户端失败"),
                icon_cache_dir: local_dir.join("icons"),
                downloads_dir: local_dir.join("downloads"),
                logs_dir,
                icon_memory: Mutex::new(HashMap::new()),
            });

            use tauri_plugin_autostart::ManagerExt as _;
            let auto_launch = app.autolaunch();
            let auto_start_result = if auto_start {
                auto_launch.enable()
            } else {
                auto_launch.disable()
            };
            if let Err(err) = auto_start_result {
                tracing::error!("KeyDock 开机自启动设置失败：{err}");
            }

            if let Err(err) = setup_config_watcher(app.handle()) {
                tracing::error!("KeyDock {err}");
            }

            setup_tray(app)?;

            let desired = app
                .state::<state::AppState>()
                .config
                .lock()
                .map(|config| config.settings.hotkey.clone())
                .unwrap_or_else(|_| config::DEFAULT_HOTKEY.to_string());

            match hotkey::apply(app.handle(), &desired) {
                Ok((active, warning)) => {
                    tracing::info!(hotkey = %active, "全局快捷键已注册");
                    let state = app.state::<state::AppState>();
                    if let Ok(mut slot) = state.active_hotkey.lock() {
                        *slot = Some(active);
                    };
                    if let Ok(mut slot) = state.hotkey_warning.lock() {
                        *slot = warning;
                    };
                }
                Err(err) => {
                    tracing::error!("KeyDock 快捷键注册失败：{err}");
                    let state = app.state::<state::AppState>();
                    if let Ok(mut slot) = state.hotkey_warning.lock() {
                        *slot = Some(err);
                    };
                }
            }

            if let Some(main) = app.get_webview_window("main") {
                let handle = main.clone();
                main.on_window_event(move |event| match event {
                    tauri::WindowEvent::CloseRequested { api, .. } => {
                        if !EXITING.load(Ordering::SeqCst) {
                            api.prevent_close();
                            let _ = handle.hide();
                        }
                    }
                    tauri::WindowEvent::Focused(false) => {
                        if SUPPRESS_HIDE.load(Ordering::SeqCst) || window::recently_shown(900) {
                            return;
                        }
                        let app = handle.app_handle();
                        let hide_on_blur = app
                            .state::<state::AppState>()
                            .config
                            .lock()
                            .map(|config| config.settings.hide_on_blur)
                            .unwrap_or(true);
                        if hide_on_blur {
                            let _ = handle.hide();
                        }
                    }
                    _ => {}
                });
            }

            // 手动启动时直接展示启动器；之后关闭面板即缩回托盘。
            window::show(app.handle());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::load_icons,
            commands::save_app,
            commands::delete_app,
            commands::update_settings,
            commands::reload_config,
            commands::launch_app,
            commands::launch_app_elevated,
            commands::open_app_folder,
            commands::toggle_pin,
            commands::scan_installed_apps,
            commands::import_apps,
            commands::hide_launcher,
            commands::quit_app,
            commands::open_config,
            commands::open_config_folder,
            commands::open_downloads,
            commands::open_logs,
            commands::pick_file,
            commands::export_config,
            commands::import_config,
            commands::check_update,
            commands::install_update,
            commands::resolve_install,
            commands::check_environment,
            commands::start_install,
            commands::cancel_install,
            commands::preview_icon,
            window::fit_window
        ])
        .run(tauri::generate_context!())
        .expect("error while running KeyDock");
}

#[cfg(test)]
mod tests {
    use super::cleanup_old_logs;

    #[test]
    fn cleans_only_expired_keydock_logs() {
        let directory = std::env::temp_dir().join(format!("keydock-logs-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap();
        let log = directory.join("keydock.log.2020-01-01");
        let other = directory.join("other.log");
        std::fs::write(&log, b"old").unwrap();
        std::fs::write(&other, b"keep").unwrap();

        cleanup_old_logs(&directory, std::time::Duration::from_secs(3600));
        assert!(log.exists());
        std::thread::sleep(std::time::Duration::from_millis(2));
        cleanup_old_logs(&directory, std::time::Duration::ZERO);
        assert!(!log.exists());
        assert!(other.exists());
        let _ = std::fs::remove_dir_all(directory);
    }
}
