use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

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
