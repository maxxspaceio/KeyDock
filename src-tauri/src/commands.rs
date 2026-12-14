use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

use futures_util::StreamExt;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::apps::{self, AppView};
use crate::config::{self, AppEntry, Settings};
use crate::detect;
use crate::release::{self, ReleaseInfo};
use crate::state::AppState;
use crate::{EXITING, SUPPRESS_HIDE};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StateView {
    pub config_path: String,
    pub downloads_dir: String,
    pub settings: Settings,
    pub apps: Vec<AppView>,
    pub active_hotkey: Option<String>,
    pub hotkey_warning: Option<String>,
    pub version: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsResult {
    pub settings: Settings,
    pub active_hotkey: Option<String>,
    pub hotkey_warning: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvCheck {
    pub id: String,
    pub label: String,
    pub status: String,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallProgress {
    pub app_id: String,
    pub phase: String,
    pub percent: f64,
    pub received: u64,
    pub total: u64,
    pub detail: String,
    pub status: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub status: String,
    pub installer_path: String,
    pub version: String,
    pub silent: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub asset_name: String,
    pub size: u64,
    pub page_url: String,
    pub sha256_available: bool,
}

fn build_view(state: &AppState, with_icons: bool) -> StateView {
    let config = state.config.lock().map(|c| c.clone()).unwrap_or_default();
    let stats = state
        .stats
        .lock()
        .map(|stats| stats.clone())
        .unwrap_or_default();
    let apps = config
        .apps
        .iter()
        .map(|app| {
            let stat = stats.get(&app.id).cloned().unwrap_or_default();
            AppView {
                app: app.clone(),
                installed: apps::is_installed(app),
                icon_data_url: if with_icons {
                    apps::icon_data_url(app, &state.icon_cache_dir, &state.icon_memory)
                } else {
                    None
                },
                launch_count: stat.count,
                last_launched: stat.last_launched,
            }
        })
        .collect();
    let active_hotkey = state.active_hotkey.lock().ok().and_then(|v| v.clone());
    let hotkey_warning = if config.settings.hotkey_notice_dismissed {
        None
    } else {
        state.hotkey_warning.lock().ok().and_then(|v| v.clone())
    };
    StateView {
        config_path: state.config_path.to_string_lossy().to_string(),
        downloads_dir: state.downloads_dir.to_string_lossy().to_string(),
        settings: config.settings,
        apps,
        active_hotkey,
        hotkey_warning,
        version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

#[tauri::command]
pub fn get_state(state: State<'_, AppState>) -> StateView {
    // 图标读取涉及文件 IO，放到独立的 load_icons 命令异步补齐，避免阻塞首屏。
    build_view(&state, false)
}

/// 返回所有应用已解析的图标（id -> data URL），由前端在首屏渲染后合并。
#[tauri::command]
pub fn load_icons(state: State<'_, AppState>) -> HashMap<String, String> {
    let config = state.config.lock().map(|c| c.clone()).unwrap_or_default();
    let mut icons = HashMap::new();
    for app in &config.apps {
        if let Some(url) = apps::icon_data_url(app, &state.icon_cache_dir, &state.icon_memory) {
            icons.insert(app.id.clone(), url);
        }
    }
    icons
}

#[tauri::command]
pub fn save_app(state: State<'_, AppState>, app: AppEntry) -> Result<StateView, String> {
    let mut entry = app;
    entry.name = entry.name.trim().to_string();
    if entry.name.is_empty() {
        return Err("应用名称不能为空".into());
    }
    entry.description = entry.description.trim().to_string();
    entry.exe_path = entry.exe_path.trim().to_string();
    entry.working_dir = entry.working_dir.trim().to_string();
    entry.icon_path = entry.icon_path.trim().to_string();
    entry.launch_args = entry.launch_args.trim().to_string();
    entry.install_source.value = entry.install_source.value.trim().to_string();
    if !matches!(
        entry.install_source.kind.as_str(),
        "none" | "github" | "file" | "url"
    ) {
        entry.install_source.kind = "none".into();
    }
    if entry.install_source.kind == "github" {
        release::parse_github_ref(&entry.install_source.value)?;
    }
    if entry.category.trim().is_empty() {
        entry.category = "other".into();
    }
    if entry.id.trim().is_empty() {
        entry.id = uuid::Uuid::new_v4().to_string();
    }

    let mut guard = state.config.lock().map_err(|_| "配置被锁定".to_string())?;
    if let Some(existing) = guard.apps.iter_mut().find(|a| a.id == entry.id) {
        *existing = entry;
    } else {
        guard.apps.push(entry);
    }
    config::save(&state.config_path, &guard)?;
    drop(guard);
    Ok(build_view(&state, true))
}

#[tauri::command]
pub fn delete_app(state: State<'_, AppState>, id: String) -> Result<StateView, String> {
    let mut guard = state.config.lock().map_err(|_| "配置被锁定".to_string())?;
    guard.apps.retain(|app| app.id != id);
    config::save(&state.config_path, &guard)?;
    drop(guard);
    Ok(build_view(&state, true))
}

/// 应用设置产生的系统副作用；配置仍由调用方负责保存。
/// 任一步骤失败都会尽量回滚，避免界面配置与实际系统状态不一致。
pub(crate) fn apply_runtime_settings(
    app: &AppHandle,
    state: &AppState,
    current: &Settings,
    next: &Settings,
    force_hotkey: bool,
) -> Result<(String, Option<String>), String> {
    use tauri_plugin_autostart::ManagerExt as _;

    if next.hotkey.trim().is_empty() {
        return Err("快捷键不能为空".into());
    }
    let hotkey_changed = force_hotkey || current.hotkey != next.hotkey;
    let auto_start_changed = current.auto_start != next.auto_start;
    let apply_auto_start = |enabled: bool| {
        let auto_launch = app.autolaunch();
        let result = if enabled {
            auto_launch.enable()
        } else {
            auto_launch.disable()
        };
        result.map_err(|e| format!("设置开机自启动失败：{e}"))
    };

    if auto_start_changed {
        apply_auto_start(next.auto_start)?;
    }

    let (active, warning) = if hotkey_changed {
        match crate::hotkey::apply(app, &next.hotkey) {
            Ok(result) => result,
            Err(err) => {
                if auto_start_changed {
                    if let Err(rollback_err) = apply_auto_start(current.auto_start) {
                        tracing::error!("KeyDock 回滚开机自启动失败：{rollback_err}");
                    }
                }
                if let Err(rollback_err) = crate::hotkey::apply(app, &current.hotkey) {
                    tracing::error!("KeyDock 回滚快捷键失败：{rollback_err}");
                }
                return Err(err);
            }
        }
    } else {
        (
            state
                .active_hotkey
                .lock()
                .ok()
                .and_then(|value| value.clone())
                .unwrap_or_else(|| next.hotkey.clone()),
            state.hotkey_warning.lock().ok().and_then(|value| value.clone()),
        )
    };

    if hotkey_changed {
        if let Ok(mut slot) = state.active_hotkey.lock() {
            *slot = Some(active.clone());
        }
        if let Ok(mut slot) = state.hotkey_warning.lock() {
            *slot = warning.clone();
        }
    }
    Ok((active, warning))
}

#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<SettingsResult, String> {
    let mut next = settings;
    next.hotkey = next.hotkey.trim().to_string();
    if next.hotkey.is_empty() {
        return Err("快捷键不能为空".into());
    }
    if !matches!(next.theme.as_str(), "system" | "light" | "dark") {
        next.theme = "system".into();
    }
    next.update_repo = next.update_repo.trim().to_string();
    if next.update_repo.is_empty() {
        return Err("更新仓库不能为空".into());
    }
    if !matches!(
        release::parse_github_ref(&next.update_repo)?,
        release::GitHubRef::Repo { .. }
    ) {
        return Err("更新仓库必须是 GitHub 仓库地址".into());
    }

    let current = state
        .config
        .lock()
        .map_err(|_| "配置被锁定".to_string())?
        .settings
        .clone();
    let hotkey_changed = current.hotkey != next.hotkey;
    if hotkey_changed {
        next.hotkey_notice_dismissed = false;
    }

    let (active, warning) = apply_runtime_settings(&app, &state, &current, &next, false)?;

    let mut guard = state.config.lock().map_err(|_| "配置被锁定".to_string())?;
    guard.settings = next.clone();
    config::save(&state.config_path, &guard)?;
    drop(guard);

    Ok(SettingsResult {
        settings: next.clone(),
        active_hotkey: Some(active),
        hotkey_warning: if next.hotkey_notice_dismissed {
            None
        } else {
            warning
        },
    })
}

#[tauri::command]
pub fn reload_config(state: State<'_, AppState>) -> Result<StateView, String> {
    let loaded = config::load_or_create(&state.config_path)?;
    let mut guard = state.config.lock().map_err(|_| "配置被锁定".to_string())?;
    *guard = loaded;
    drop(guard);
    Ok(build_view(&state, true))
}

fn entry_by_id(state: &AppState, id: &str) -> Result<AppEntry, String> {
    state
        .config
        .lock()
        .map_err(|_| "配置被锁定".to_string())?
        .apps
        .iter()
        .find(|app| app.id == id)
        .cloned()
        .ok_or_else(|| "找不到该应用".to_string())
}

/// 记录一次启动，供排序与列表展示使用；写入失败只记录日志。
fn record_launch(state: &AppState, id: &str) {
    let Ok(mut stats) = state.stats.lock() else {
        return;
    };
    let stat = stats.entry(id.to_string()).or_default();
    stat.count = stat.count.saturating_add(1);
    stat.last_launched = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    if let Err(err) = config::save_stats(&state.stats_path, &stats) {
        tracing::error!("KeyDock 启动统计保存失败：{err}");
    }
}

fn hide_launcher_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

#[tauri::command]
pub fn launch_app(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    let entry = entry_by_id(&state, &id)?;
    if !apps::is_installed(&entry) {
        return Err("应用尚未安装".into());
    }
    apps::launch(&entry)?;
    record_launch(&state, &entry.id);
    tracing::info!(app_id = %entry.id, app_name = %entry.name, "应用启动成功");
    hide_launcher_window(&app);
    Ok(())
}

#[tauri::command]
pub fn launch_app_elevated(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let entry = entry_by_id(&state, &id)?;
    if !apps::is_installed(&entry) {
        return Err("应用尚未安装".into());
    }
    apps::launch_elevated(&entry)?;
    record_launch(&state, &entry.id);
    tracing::info!(app_id = %entry.id, app_name = %entry.name, "应用已以管理员身份启动");
    hide_launcher_window(&app);
    Ok(())
}

/// 在资源管理器中打开应用所在目录。
#[tauri::command]
pub fn open_app_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let entry = entry_by_id(&state, &id)?;
    let exe = entry.exe_path.trim();
    if exe.is_empty() {
        return Err("该应用还没有配置可执行文件路径".into());
    }
    let path = std::path::Path::new(exe);
    let dir = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(|parent| parent.to_path_buf())
        .unwrap_or_else(|| path.to_path_buf());
    app.opener()
        .open_path(dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| format!("打开应用目录失败：{e}"))
}

#[tauri::command]
pub fn toggle_pin(state: State<'_, AppState>, id: String) -> Result<StateView, String> {
    let mut guard = state.config.lock().map_err(|_| "配置被锁定".to_string())?;
    let entry = guard
        .apps
        .iter_mut()
        .find(|app| app.id == id)
        .ok_or_else(|| "找不到该应用".to_string())?;
    entry.pinned = !entry.pinned;
    config::save(&state.config_path, &guard)?;
    drop(guard);
    Ok(build_view(&state, true))
}

/// 扫描注册表里的已安装程序；图标提取较慢，放到阻塞线程执行。
#[tauri::command]
pub async fn scan_installed_apps() -> Result<Vec<detect::InstalledApp>, String> {
    tauri::async_runtime::spawn_blocking(detect::scan_installed_apps)
        .await
        .map_err(|error| format!("扫描本机应用失败：{error}"))
}

/// 批量导入应用，按可执行文件路径去重，已存在的条目直接跳过。
#[tauri::command]
pub fn import_apps(state: State<'_, AppState>, apps: Vec<AppEntry>) -> Result<StateView, String> {
    if apps.is_empty() {
        return Err("没有需要导入的应用".into());
    }
    let mut guard = state.config.lock().map_err(|_| "配置被锁定".to_string())?;
    let mut existing: HashSet<String> = guard
        .apps
        .iter()
        .map(|app| app.exe_path.trim().to_lowercase())
        .filter(|path| !path.is_empty())
        .collect();

    let mut imported = 0usize;
    for mut entry in apps {
        entry.name = entry.name.trim().to_string();
        entry.exe_path = entry.exe_path.trim().to_string();
        if entry.name.is_empty() || entry.exe_path.is_empty() {
            continue;
        }
        if !existing.insert(entry.exe_path.to_lowercase()) {
            continue;
        }
        if entry.id.trim().is_empty() {
            entry.id = uuid::Uuid::new_v4().to_string();
        }
        if entry.category.trim().is_empty() {
            entry.category = "other".into();
        }
        guard.apps.push(entry);
        imported += 1;
    }
    if imported == 0 {
        return Err("选中的应用都已在列表中".into());
    }
    config::save(&state.config_path, &guard)?;
    drop(guard);
    Ok(build_view(&state, true))
}

#[tauri::command]
pub fn hide_launcher(app: AppHandle) {
    hide_launcher_window(&app);
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    EXITING.store(true, Ordering::SeqCst);
    app.exit(0);
}

#[tauri::command]
pub fn open_config(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let path = state.config_path.to_string_lossy().to_string();
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|e| format!("打开配置文件失败：{e}"))
}

#[tauri::command]
pub fn open_config_folder(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = state
        .config_path
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    app.opener()
        .open_path(dir, None::<&str>)
        .map_err(|e| format!("打开配置目录失败：{e}"))
}

#[tauri::command]
pub fn open_downloads(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let _ = std::fs::create_dir_all(&state.downloads_dir);
    app.opener()
        .open_path(
            state.downloads_dir.to_string_lossy().to_string(),
            None::<&str>,
        )
        .map_err(|e| format!("打开下载目录失败：{e}"))
}

#[tauri::command]
pub fn open_logs(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    std::fs::create_dir_all(&state.logs_dir).map_err(|e| format!("创建日志目录失败：{e}"))?;
    app.opener()
        .open_path(
            state.logs_dir.to_string_lossy().to_string(),
            None::<&str>,
        )
        .map_err(|e| format!("打开日志目录失败：{e}"))
}

#[tauri::command]
pub async fn pick_file(app: AppHandle, kind: String) -> Result<Option<String>, String> {
    SUPPRESS_HIDE.store(true, Ordering::SeqCst);
    // 文件对话框抢焦点期间临时取消置顶，避免被启动器窗口盖住。
    let window = app.get_webview_window("main");
    if let Some(main) = &window {
        let _ = main.set_always_on_top(false);
    }
    let handle = app.clone();
    let parent = window.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let dialog = handle.dialog();
        let mut builder = dialog.file();
        if let Some(parent) = &parent {
            builder = builder.set_parent(parent);
        }
        match kind.as_str() {
            "installer" => builder
                .add_filter("安装包", &["exe", "msi"])
                .blocking_pick_file(),
            "icon" => builder
                .add_filter("图标", &["png", "ico", "jpg", "jpeg", "svg"])
                .blocking_pick_file(),
            "directory" => builder.blocking_pick_folder(),
            "config" => builder
                .add_filter("KeyDock 配置", &["json"])
                .blocking_pick_file(),
            _ => builder
                .add_filter("可执行文件", &["exe"])
                .blocking_pick_file(),
        }
    })
    .await
    .map_err(|e| format!("打开文件选择器失败：{e}"))?;

    SUPPRESS_HIDE.store(false, Ordering::SeqCst);
    if let Some(main) = &window {
        let _ = main.set_always_on_top(true);
        let _ = main.set_focus();
    }
    Ok(result
        .and_then(|p| p.into_path().ok())
        .map(|p| p.to_string_lossy().to_string()))
}

#[tauri::command]
pub async fn export_config(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    SUPPRESS_HIDE.store(true, Ordering::SeqCst);
    let window = app.get_webview_window("main");
    if let Some(main) = &window {
        let _ = main.set_always_on_top(false);
    }
    let handle = app.clone();
    let parent = window.clone();
    let selected = tauri::async_runtime::spawn_blocking(move || {
        let dialog = handle.dialog();
        let mut builder = dialog
            .file()
            .set_file_name("apps.config.json")
            .add_filter("KeyDock 配置", &["json"]);
        if let Some(parent) = &parent {
            builder = builder.set_parent(parent);
        }
        builder.blocking_save_file()
    })
    .await
    .map_err(|e| format!("打开保存对话框失败：{e}"))?;

    SUPPRESS_HIDE.store(false, Ordering::SeqCst);
    if let Some(main) = &window {
        let _ = main.set_always_on_top(true);
        let _ = main.set_focus();
    }
    let Some(path) = selected.and_then(|path| path.into_path().ok()) else {
        return Ok(None);
    };
    let config = state
        .config
        .lock()
        .map_err(|_| "配置被锁定".to_string())?
        .clone();
    config::save(&path, &config)?;
    Ok(Some(path.to_string_lossy().to_string()))
}

#[tauri::command]
pub async fn import_config(
    app: AppHandle,
    state: State<'_, AppState>,
    mode: String,
) -> Result<Option<StateView>, String> {
    if !matches!(mode.as_str(), "overwrite" | "merge") {
        return Err("导入模式无效".into());
    }
    let Some(path) = pick_file(app.clone(), "config".into()).await? else {
        return Ok(None);
    };
    let raw = std::fs::read_to_string(&path).map_err(|e| format!("读取导入配置失败：{e}"))?;
    let mut imported = config::parse(&raw)?;
    imported.settings.hotkey = imported.settings.hotkey.trim().to_string();
    imported.settings.update_repo = imported.settings.update_repo.trim().to_string();
    config::validate(&imported)?;

    let current = state
        .config
        .lock()
        .map_err(|_| "配置被锁定".to_string())?
        .clone();
    let overwrite = mode == "overwrite";
    let mut next = if overwrite {
        imported
    } else {
        let mut merged = current.clone();
        for app in imported.apps {
            if let Some(existing) = merged.apps.iter_mut().find(|item| item.id == app.id) {
                *existing = app;
            } else {
                merged.apps.push(app);
            }
        }
        merged
    };
    if current.settings.hotkey != next.settings.hotkey {
        next.settings.hotkey_notice_dismissed = false;
    }
    config::validate(&next)?;

    let backup_path = config::backup(&state.config_path, &current)?;
    apply_runtime_settings(
        &app,
        &state,
        &current.settings,
        &next.settings,
        overwrite,
    )?;
    config::save(&state.config_path, &next)?;
    tracing::info!(path = %path, backup = %backup_path.display(), mode = %mode, "配置导入成功");
    let mut guard = state.config.lock().map_err(|_| "配置被锁定".to_string())?;
    *guard = next;
    drop(guard);
    Ok(Some(build_view(&state, true)))
}

fn find_app(state: &AppState, id: &str) -> Result<AppEntry, String> {
    state
        .config
        .lock()
        .map_err(|_| "配置被锁定".to_string())?
        .apps
        .iter()
        .find(|app| app.id == id)
        .cloned()
        .ok_or_else(|| "找不到该应用".to_string())
}

#[tauri::command]
pub async fn resolve_install(
    state: State<'_, AppState>,
    app_id: String,
) -> Result<ReleaseInfo, String> {
    let entry = find_app(&state, &app_id)?;
    resolve_source(&state, &entry).await
}

async fn resolve_source(state: &AppState, entry: &AppEntry) -> Result<ReleaseInfo, String> {
    match entry.install_source.kind.as_str() {
        "github" => {
            let reference = release::parse_github_ref(&entry.install_source.value)?;
            release::resolve_github(&state.http, &reference).await
        }
        "file" => release::resolve_local(&entry.install_source.value),
        "url" => {
            if entry.install_source.value.trim().is_empty() {
                return Err("下载地址为空".into());
            }
            Ok(release::resolve_direct_url(
                entry.install_source.value.trim(),
            ))
        }
        _ => Err("尚未配置安装来源，请先在应用配置里填写 GitHub Release 地址".into()),
    }
}

async fn resolve_update(state: &AppState) -> Result<(ReleaseInfo, bool), String> {
    let repo = state
        .config
        .lock()
        .map_err(|_| "配置被锁定".to_string())?
        .settings
        .update_repo
        .clone();
    let reference = release::parse_github_ref(&repo)?;
    if !matches!(&reference, release::GitHubRef::Repo { .. }) {
        return Err("更新仓库必须是 GitHub 仓库地址".into());
    }
    let info = release::resolve_github(&state.http, &reference).await?;
    if info.version.trim().is_empty() {
        return Err("最新 Release 缺少版本号".into());
    }
    let has_update = release::is_newer_version(&info.version, env!("CARGO_PKG_VERSION"));
    Ok((info, has_update))
}

#[tauri::command]
pub async fn check_update(state: State<'_, AppState>) -> Result<UpdateInfo, String> {
    let (info, has_update) = resolve_update(&state).await?;
    Ok(UpdateInfo {
        current_version: env!("CARGO_PKG_VERSION").into(),
        latest_version: info.version,
        has_update,
        asset_name: info.asset_name,
        size: info.size,
        page_url: info.page_url,
        sha256_available: info.sha256_url.is_some(),
    })
}

async fn install_update_inner(
    app: &AppHandle,
    state: &AppState,
    allow_unverified: bool,
    cancel: Arc<std::sync::atomic::AtomicBool>,
) -> Result<bool, String> {
    let (info, has_update) = resolve_update(state).await?;
    if !has_update {
        return Err("当前已是最新版本".into());
    }
    if info.sha256_url.is_none() {
        if !allow_unverified {
            return Err("该 Release 未提供 SHA-256 校验文件，必须明确确认后才能继续".into());
        }
        tracing::warn!("用户确认继续安装未提供 SHA-256 校验文件的更新");
    }

    std::fs::create_dir_all(&state.downloads_dir).map_err(|e| format!("创建下载目录失败：{e}"))?;
    let dest = release::destination_path(&state.downloads_dir, "keydock-update", &info.asset_name);
    let downloaded = download(
        app,
        state.http.clone(),
        "keydock-update",
        &info.download_url,
        &dest,
        info.size,
        info.sha256_url.as_deref(),
        cancel,
    )
    .await?;
    if !downloaded {
        emit_progress(
            app,
            &progress(
                "keydock-update",
                "download",
                0.0,
                0,
                info.size,
                "更新下载已取消",
                "cancelled",
            ),
        );
        return Ok(false);
    }
    tracing::info!(version = %info.version, installer = %dest.display(), "启动 KeyDock 更新安装器");
    apps::shell_open(&dest, None)?;
    EXITING.store(true, Ordering::SeqCst);
    app.exit(0);
    Ok(true)
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    state: State<'_, AppState>,
    allow_unverified: bool,
) -> Result<(), String> {
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    {
        let mut map = state.cancels.lock().map_err(|_| "下载状态被锁定".to_string())?;
        if map.contains_key("keydock-update") {
            return Err("已有更新下载正在进行".into());
        }
        map.insert("keydock-update".into(), cancel.clone());
    }

    let result = install_update_inner(&app, &state, allow_unverified, cancel).await;
    if let Ok(mut map) = state.cancels.lock() {
        map.remove("keydock-update");
    }
    match result {
        Ok(_) => Ok(()),
        Err(err) => {
            emit_progress(
                &app,
                &progress(
                    "keydock-update",
                    "download",
                    0.0,
                    0,
                    0,
                    err.clone(),
                    "error",
                ),
            );
            Err(err)
        }
    }
}

#[tauri::command]
pub async fn check_environment(state: State<'_, AppState>) -> Result<Vec<EnvCheck>, String> {
    let mut checks = Vec::new();

    let network = state
        .http
        .get("https://api.github.com/rate_limit")
        .header("User-Agent", "KeyDock")
        .timeout(std::time::Duration::from_secs(6))
        .send()
        .await;
    match network {
        Ok(response) => {
            checks.push(EnvCheck {
                id: "github".into(),
                label: "GitHub 连通性".into(),
                status: "ok".into(),
                detail: format!("api.github.com 响应 HTTP {}", response.status().as_u16()),
            });
        }
        Err(err) => checks.push(EnvCheck {
            id: "github".into(),
            label: "GitHub 连通性".into(),
            status: "error".into(),
            detail: format!("无法连接 api.github.com：{err}"),
        }),
    }

    let _ = std::fs::create_dir_all(&state.downloads_dir);
    let probe = state.downloads_dir.join(".write-test");
    let writable = std::fs::write(&probe, b"ok").is_ok();
    let _ = std::fs::remove_file(&probe);
    checks.push(EnvCheck {
        id: "download".into(),
        label: "下载目录可写".into(),
        status: if writable { "ok" } else { "error" }.into(),
        detail: state.downloads_dir.to_string_lossy().to_string(),
    });

    let active = state.active_hotkey.lock().ok().and_then(|v| v.clone());
    let warning = state.hotkey_warning.lock().ok().and_then(|v| v.clone());
    checks.push(EnvCheck {
        id: "hotkey".into(),
        label: "全局快捷键".into(),
        status: match (&active, &warning) {
            (Some(_), None) => "ok",
            (Some(_), Some(_)) => "warn",
            _ => "error",
        }
        .into(),
        detail: match (active, warning) {
            (Some(hotkey), None) => format!("已注册 {hotkey}"),
            (Some(hotkey), Some(message)) => format!("{hotkey}（{message}）"),
            (None, _) => "未注册快捷键，只能通过托盘打开".into(),
        },
    });

    Ok(checks)
}

fn emit_progress(app: &AppHandle, payload: &InstallProgress) {
    let _ = app.emit("install-progress", payload.clone());
}

pub(crate) fn progress(
    app_id: &str,
    phase: &str,
    percent: f64,
    received: u64,
    total: u64,
    detail: impl Into<String>,
    status: &str,
) -> InstallProgress {
    InstallProgress {
        app_id: app_id.to_string(),
        phase: phase.into(),
        percent,
        received,
        total,
        detail: detail.into(),
        status: status.into(),
    }
}

#[tauri::command]
pub async fn start_install(
    app: AppHandle,
    state: State<'_, AppState>,
    app_id: String,
    silent: Option<bool>,
) -> Result<InstallResult, String> {
    let entry = find_app(&state, &app_id)?;
    let silent = silent.unwrap_or(false);
    emit_progress(
        &app,
        &progress(
            &app_id,
            "resolve",
            0.0,
            0,
            0,
            "正在解析安装来源…",
            "running",
        ),
    );

    let info = match resolve_source(&state, &entry).await {
        Ok(info) => info,
        Err(err) => {
            emit_progress(
                &app,
                &progress(&app_id, "error", 0.0, 0, 0, err.clone(), "error"),
            );
            return Err(err);
        }
    };

    let installer_path = if info.is_local {
        std::path::PathBuf::from(&info.download_url)
    } else {
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        if let Ok(mut map) = state.cancels.lock() {
            map.insert(app_id.clone(), cancel.clone());
        }

        let _ = std::fs::create_dir_all(&state.downloads_dir);
        let dest = release::destination_path(&state.downloads_dir, &app_id, &info.asset_name);
        let _ = std::fs::remove_file(&dest);

        emit_progress(
            &app,
            &progress(
                &app_id,
                "download",
                0.0,
                0,
                info.size,
                format!("开始下载 {}（{}）", info.asset_name, human_size(info.size)),
                "running",
            ),
        );

        let result = download(
            &app,
            state.http.clone(),
            &app_id,
            &info.download_url,
            &dest,
            info.size,
            info.sha256_url.as_deref(),
            cancel.clone(),
        )
        .await;

        if let Ok(mut map) = state.cancels.lock() {
            map.remove(&app_id);
        }

        match result {
            Ok(true) => dest,
            Ok(false) => {
                emit_progress(
                    &app,
                    &progress(&app_id, "cancelled", 0.0, 0, 0, "已取消下载", "cancelled"),
                );
                return Ok(InstallResult {
                    status: "cancelled".into(),
                    installer_path: String::new(),
                    version: info.version,
                    silent,
                });
            }
            Err(err) => {
                emit_progress(
                    &app,
                    &progress(&app_id, "error", 0.0, 0, 0, err.clone(), "error"),
                );
                return Err(err);
            }
        }
    };

    // 静默安装需要先确认扩展名能推断出参数，不行就拒绝执行避免半截静默。
    let use_silent = if silent {
        match apps::infer_silent_flags(
            installer_path.file_name().and_then(|v| v.to_str()).unwrap_or(""),
        ) {
            Some(_) => true,
            None => {
                let hint = "该安装器无法自动推断静默参数（MSI/NSIS/Inno/WiX 自动支持），已退回普通安装界面。如需完全静默，建议直接用命令行确认参数。";
                emit_progress(&app, &progress(&app_id, "warn", 0.0, 0, 0, hint, "warn"));
                false
            }
        }
    } else {
        false
    };

    emit_progress(
        &app,
        &progress(
            &app_id,
            "install",
            100.0,
            0,
            0,
            if use_silent {
                "正在执行静默安装…"
            } else {
                "正在启动安装程序…"
            },
            "running",
        ),
    );

    // 安装前快照注册表卸载项与常见安装目录，供安装后自动检测可执行文件。
    let before_entries = crate::detect::snapshot_entries();
    let before_exes = crate::detect::snapshot_common_exes();
    let started = std::time::SystemTime::now();

    if use_silent {
        if let Err(err) = apps::run_installer_silent(&installer_path) {
            emit_progress(
                &app,
                &progress(&app_id, "error", 100.0, 0, 0, err.clone(), "error"),
            );
            return Err(err);
        }
    } else if let Err(err) = apps::shell_open(&installer_path, None) {
        emit_progress(
            &app,
            &progress(&app_id, "error", 100.0, 0, 0, err.clone(), "error"),
        );
        return Err(err);
    }

    emit_progress(
        &app,
        &progress(
            &app_id,
            "install",
            100.0,
            0,
            0,
            if use_silent {
                "静默安装已启动，正在自动检测安装位置…"
            } else {
                "安装程序已启动，正在自动检测安装位置…"
            },
            "done",
        ),
    );

    // 后台轮询检测安装位置，找到后自动回填 exePath 并通知前端。
    let detect_app = app.clone();
    let detect_id = app_id.clone();
    let detect_name = entry.name.clone();
    let detect_asset = info.asset_name.clone();
    let detect_installer = installer_path.clone();
    std::thread::spawn(move || {
        crate::detect::detect_and_configure(
            detect_app,
            detect_id,
            detect_name,
            detect_asset,
            detect_installer,
            started,
            before_entries,
            before_exes,
        );
    });

    Ok(InstallResult {
        status: "launched".into(),
        installer_path: installer_path.to_string_lossy().to_string(),
        version: info.version,
        silent: use_silent,
    })
}

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", bytes, UNITS[unit])
    } else {
        format!("{:.1} {}", value, UNITS[unit])
    }
}

fn verify_sha256_file(path: &std::path::Path, expected: &str) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;

    let mut file = std::fs::File::open(path).map_err(|e| format!("读取安装包失败：{e}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|e| format!("读取安装包失败：{e}"))?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    let actual = format!("{:x}", hasher.finalize());
    if actual != expected {
        let _ = std::fs::remove_file(path);
        return Err(format!(
            "SHA-256 校验失败：期望 {expected}，实际 {actual}"
        ));
    }
    tracing::info!("安装包 SHA-256 校验通过");
    Ok(())
}

async fn verify_sha256(
    client: &reqwest::Client,
    url: &str,
    path: &std::path::Path,
) -> Result<(), String> {
    let response = client
        .get(url)
        .header("User-Agent", "KeyDock")
        .send()
        .await
        .map_err(|e| format!("下载 SHA-256 校验文件失败：{e}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "下载 SHA-256 校验文件失败：HTTP {}",
            response.status().as_u16()
        ));
    }
    let body = response
        .text()
        .await
        .map_err(|e| format!("读取 SHA-256 校验文件失败：{e}"))?;
    let expected = release::parse_sha256_checksum(&body)
        .ok_or_else(|| "SHA-256 校验文件格式无效".to_string())?;

    let path = path.to_path_buf();
    tauri::async_runtime::spawn_blocking(move || verify_sha256_file(&path, &expected))
        .await
        .map_err(|e| format!("SHA-256 校验任务失败：{e}"))??;
    Ok(())
}

async fn download(
    app: &AppHandle,
    client: reqwest::Client,
    app_id: &str,
    url: &str,
    dest: &std::path::Path,
    expected_size: u64,
    checksum_url: Option<&str>,
    cancel: Arc<std::sync::atomic::AtomicBool>,
) -> Result<bool, String> {
    let response = client
        .get(url)
        .header("User-Agent", "KeyDock")
        .send()
        .await
        .map_err(|e| format!("下载失败：{e}"))?;
    if !response.status().is_success() {
        return Err(format!("下载失败：HTTP {}", response.status().as_u16()));
    }
    let total = response.content_length().unwrap_or(expected_size);
    let mut file = std::fs::File::create(dest).map_err(|e| format!("创建下载文件失败：{e}"))?;
    let mut stream = response.bytes_stream();
    let mut received: u64 = 0;
    let mut last_emit = Instant::now();

    while let Some(chunk) = stream.next().await {
        if cancel.load(Ordering::SeqCst) {
            drop(file);
            let _ = std::fs::remove_file(dest);
            return Ok(false);
        }
        let chunk = chunk.map_err(|e| format!("下载中断：{e}"))?;
        use std::io::Write;
        file.write_all(&chunk)
            .map_err(|e| format!("写入下载文件失败：{e}"))?;
        received += chunk.len() as u64;

        if last_emit.elapsed().as_millis() >= 80 {
            last_emit = Instant::now();
            let percent = if total > 0 {
                (received as f64 / total as f64 * 100.0).min(99.9)
            } else {
                0.0
            };
            emit_progress(
                app,
                &progress(
                    app_id,
                    "download",
                    percent,
                    received,
                    total,
                    format!("下载中 {} / {}", human_size(received), human_size(total)),
                    "running",
                ),
            );
        }
    }

    drop(file);
    if let Some(checksum_url) = checksum_url {
        emit_progress(
            app,
            &progress(
                app_id,
                "download",
                100.0,
                received,
                total,
                "正在校验安装包 SHA-256…",
                "running",
            ),
        );
        if let Err(err) = verify_sha256(&client, checksum_url, dest).await {
            let _ = std::fs::remove_file(dest);
            return Err(format!("{err}，已删除安装包"));
        }
    }
    emit_progress(
        app,
        &progress(
            app_id,
            "download",
            100.0,
            received,
            total,
            format!("下载完成（{}）", human_size(received)),
            "done",
        ),
    );
    Ok(true)
}

#[tauri::command]
pub fn cancel_install(state: State<'_, AppState>, app_id: String) {
    if let Ok(map) = state.cancels.lock() {
        if let Some(flag) = map.get(&app_id) {
            flag.store(true, Ordering::SeqCst);
        }
    }
}

/// 允许前端以 base64 直接读取自定义图标（用于新增应用时的即时预览）。
#[tauri::command]
pub fn preview_icon(path: String) -> Option<String> {
    crate::icon::custom_icon_data_url(std::path::Path::new(&path))
}

#[cfg(test)]
mod tests {
    use super::verify_sha256_file;

    fn temp_file() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("keydock-sha-{}", uuid::Uuid::new_v4()))
    }

    #[test]
    fn accepts_matching_sha256() {
        let path = temp_file();
        std::fs::write(&path, b"abc").unwrap();
        assert!(verify_sha256_file(
            &path,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        )
        .is_ok());
        assert!(path.exists());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn removes_download_when_sha256_mismatches() {
        let path = temp_file();
        std::fs::write(&path, b"abc").unwrap();
        let error = verify_sha256_file(&path, &"0".repeat(64)).unwrap_err();
        assert!(error.contains("SHA-256 校验失败"));
        assert!(!path.exists());
    }
}
