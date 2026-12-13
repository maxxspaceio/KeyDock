use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const CONFIG_VERSION: u32 = 1;
pub const DEFAULT_HOTKEY: &str = "Super+Space";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InstallSource {
    /// none | github | file | url
    pub kind: String,
    pub value: String,
}

impl Default for InstallSource {
    fn default() -> Self {
        Self {
            kind: "none".into(),
            value: String::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    /// dev | util | other
    pub category: String,
    pub exe_path: String,
    pub install_source: InstallSource,
    pub launch_args: String,
    pub working_dir: String,
    pub icon_path: String,
    /// 置顶后始终排在启动器最前面。
    pub pinned: bool,
}

impl Default for AppEntry {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            description: String::new(),
            category: "other".into(),
            exe_path: String::new(),
            install_source: InstallSource::default(),
            launch_args: String::new(),
            working_dir: String::new(),
            icon_path: String::new(),
            pinned: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// 用户期望的快捷键（Tauri 语法，Super = Win 键）。
    pub hotkey: String,
    /// system | light | dark
    pub theme: String,
    pub hide_on_blur: bool,
    /// 是否永久关闭快捷键回退提示；修改快捷键时重置。
    pub hotkey_notice_dismissed: bool,
    pub auto_start: bool,
    /// 检查 KeyDock 新版本的 GitHub 仓库。
    pub update_repo: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: DEFAULT_HOTKEY.into(),
            theme: "system".into(),
            hide_on_blur: true,
            hotkey_notice_dismissed: false,
            auto_start: false,
            update_repo: "maxxspace/keydock".into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ConfigFile {
    pub version: u32,
    pub settings: Settings,
    pub apps: Vec<AppEntry>,
}

impl Default for ConfigFile {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            settings: Settings::default(),
            apps: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LaunchStat {
    pub count: u64,
    /// Unix 时间戳（毫秒），0 表示从未启动。
    pub last_launched: u64,
}

pub type StatsFile = HashMap<String, LaunchStat>;

pub fn load_stats(path: &Path) -> Result<StatsFile, String> {
    if !path.exists() {
        return Ok(StatsFile::new());
    }
    let raw = std::fs::read_to_string(path).map_err(|e| format!("读取启动统计失败：{e}"))?;
    let raw = raw.trim_start_matches('\u{feff}');
    serde_json::from_str(raw).map_err(|e| format!("启动统计格式错误：{e}"))
}

pub fn save_stats(path: &Path, stats: &StatsFile) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("创建统计目录失败：{e}"))?;
    }
    let json =
        serde_json::to_string_pretty(stats).map_err(|e| format!("序列化启动统计失败：{e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, format!("{json}\n")).map_err(|e| format!("写入启动统计失败：{e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("保存启动统计失败：{e}"))?;
    Ok(())
}

pub fn parse(raw: &str) -> Result<ConfigFile, String> {
    let raw = raw.trim_start_matches('\u{feff}');
    let mut config: ConfigFile =
        serde_json::from_str(raw).map_err(|e| format!("配置文件格式错误：{e}"))?;
    for app in &mut config.apps {
        if app.id.trim().is_empty() {
            app.id = uuid::Uuid::new_v4().to_string();
        }
        if app.category.trim().is_empty() {
            app.category = "other".into();
        }
    }
    Ok(config)
}

pub fn validate(config: &ConfigFile) -> Result<(), String> {
    if config.version != CONFIG_VERSION {
        return Err(format!(
            "不支持的配置版本：{}（当前支持版本 {}）",
            config.version, CONFIG_VERSION
        ));
    }
    if config.settings.hotkey.trim().is_empty() {
        return Err("快捷键不能为空".into());
    }
    config
        .settings
        .hotkey
        .parse::<tauri_plugin_global_shortcut::Shortcut>()
        .map_err(|e| format!("快捷键格式无效：{e}"))?;
    if !matches!(config.settings.theme.as_str(), "system" | "light" | "dark") {
        return Err("外观主题设置无效".into());
    }
    if config.settings.update_repo.trim().is_empty() {
        return Err("更新仓库不能为空".into());
    }
    if !matches!(
        crate::release::parse_github_ref(&config.settings.update_repo)?,
        crate::release::GitHubRef::Repo { .. }
    ) {
        return Err("更新仓库必须是 GitHub 仓库地址".into());
    }

    let mut ids = HashSet::new();
    for app in &config.apps {
        if app.id.trim().is_empty() {
            return Err("应用 ID 不能为空".into());
        }
        if !ids.insert(app.id.as_str()) {
            return Err(format!("应用 ID 重复：{}", app.id));
        }
        if app.name.trim().is_empty() {
            return Err("应用名称不能为空".into());
        }
        let value = app.install_source.value.trim();
        match app.install_source.kind.as_str() {
            "none" => {}
            "github" => {
                if value.is_empty() {
                    return Err(format!("应用「{}」的 GitHub 地址不能为空", app.name));
                }
                crate::release::parse_github_ref(value)?;
            }
            "file" => {
                if value.is_empty() {
                    return Err(format!("应用「{}」的本地安装包路径不能为空", app.name));
                }
            }
            "url" => {
                if !value.starts_with("https://") && !value.starts_with("http://") {
                    return Err(format!("应用「{}」的下载地址必须是 HTTP(S) 地址", app.name));
                }
            }
            kind => return Err(format!("应用「{}」的安装来源类型无效：{kind}", app.name)),
        }
    }
    Ok(())
}

pub fn backup(path: &Path, config: &ConfigFile) -> Result<PathBuf, String> {
    let directory = path
        .parent()
        .ok_or_else(|| "配置路径没有父目录".to_string())?
        .join("backups");
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    let backup_path = directory.join(format!("apps-config-{timestamp}.json"));
    save(&backup_path, config)?;
    Ok(backup_path)
}

pub fn load_or_create(path: &Path) -> Result<ConfigFile, String> {
    if !path.exists() {
        let config = ConfigFile::default();
        save(path, &config)?;
        return Ok(config);
    }
    let raw = std::fs::read_to_string(path).map_err(|e| format!("读取配置失败：{e}"))?;
    let mut config = parse(&raw)?;
    if config.version == 0 {
        config.version = CONFIG_VERSION;
    }
    Ok(config)
}

pub fn save(path: &Path, config: &ConfigFile) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("创建配置目录失败：{e}"))?;
    }
    let json = serde_json::to_string_pretty(config).map_err(|e| format!("序列化配置失败：{e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, format!("{json}\n")).map_err(|e| format!("写入配置失败：{e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("保存配置失败：{e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir()
            .join(format!("keydock-config-test-{}", uuid::Uuid::new_v4()))
            .join(name)
    }

    fn app(id: &str, name: &str) -> AppEntry {
        AppEntry {
            id: id.into(),
            name: name.into(),
            ..AppEntry::default()
        }
    }

    #[test]
    fn rejects_duplicate_app_ids() {
        let mut config = ConfigFile::default();
        config.apps = vec![app("same", "One"), app("same", "Two")];
        assert!(validate(&config).unwrap_err().contains("应用 ID 重复"));
    }

    #[test]
    fn rejects_unknown_install_sources() {
        let mut config = ConfigFile::default();
        let mut entry = app("one", "One");
        entry.install_source.kind = "unknown".into();
        config.apps.push(entry);
        assert!(validate(&config).unwrap_err().contains("安装来源类型无效"));
    }

    #[test]
    fn missing_pinned_field_defaults_to_false() {
        let raw = r#"{
            "version": 1,
            "settings": {"hotkey": "Super+Space", "theme": "system", "hideOnBlur": true,
                "hotkeyNoticeDismissed": false, "autoStart": false, "updateRepo": "maxxspace/keydock"},
            "apps": [{"id": "one", "name": "One"}]
        }"#;
        let config = parse(raw).unwrap();
        assert!(!config.apps[0].pinned);
    }

    #[test]
    fn persists_launch_stats() {
        let path = temp_path("stats.json");
        let mut stats = StatsFile::new();
        stats.insert(
            "app-1".into(),
            LaunchStat {
                count: 3,
                last_launched: 123456,
            },
        );
        save_stats(&path, &stats).unwrap();
        let loaded = load_stats(&path).unwrap();
        assert_eq!(loaded["app-1"].count, 3);
        assert_eq!(loaded["app-1"].last_launched, 123456);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn creates_a_restorable_config_backup() {
        let path = temp_path("apps.config.json");
        let mut config = ConfigFile::default();
        config.apps.push(app("one", "KeyDock"));
        let backup_path = backup(&path, &config).unwrap();
        let restored = load_or_create(&backup_path).unwrap();
        assert_eq!(restored.apps[0].name, "KeyDock");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
