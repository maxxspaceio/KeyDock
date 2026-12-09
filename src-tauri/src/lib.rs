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
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::show(app);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let home = app.path().home_dir()?;
            let config_path = home.join(".keydock").join("apps.config.json");
            let loaded = config::load_or_create(&config_path).unwrap_or_else(|err| {
                eprintln!("KeyDock 配置加载失败：{err}");
                config::ConfigFile::default()
            });
            let stats_path = home.join(".keydock").join("stats.json");
            let stats = config::load_stats(&stats_path).unwrap_or_else(|err| {
                eprintln!("KeyDock 启动统计加载失败：{err}");
                config::StatsFile::new()
            });
            let local_dir = app.path().app_local_data_dir()?;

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
                icon_memory: Mutex::new(HashMap::new()),
            });

            setup_tray(app)?;

            let desired = app
                .state::<state::AppState>()
                .config
                .lock()
                .map(|config| config.settings.hotkey.clone())
                .unwrap_or_else(|_| config::DEFAULT_HOTKEY.to_string());

            match hotkey::apply(app.handle(), &desired) {
                Ok((active, warning)) => {
                    let state = app.state::<state::AppState>();
                    if let Ok(mut slot) = state.active_hotkey.lock() {
                        *slot = Some(active);
                    };
                    if let Ok(mut slot) = state.hotkey_warning.lock() {
                        *slot = warning;
                    };
                }
                Err(err) => {
                    eprintln!("KeyDock 快捷键注册失败：{err}");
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
            commands::save_app,
            commands::delete_app,
            commands::update_settings,
            commands::reload_config,
            commands::launch_app,
            commands::hide_launcher,
            commands::quit_app,
            commands::open_config,
            commands::open_config_folder,
            commands::open_downloads,
            commands::pick_file,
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
