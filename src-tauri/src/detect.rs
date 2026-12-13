//! 安装完成后自动检测可执行文件位置并回填配置。
//!
//! 检测顺序：
//! 1. 对比安装前后注册表 Uninstall 键的新增/变化，从 InstallLocation、
//!    DisplayIcon、UninstallString 推导安装目录并挑选主程序 exe；
//! 2. 对比常见安装目录（Program Files、LocalAppData\Programs）中出现的新 exe；
//! 3. 若下载的文件不像安装包（名字不含 setup/install 且非 msi），
//!    视为便携程序，直接把下载文件作为可执行文件。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::Serialize;
use tauri::AppHandle;

#[derive(Clone, Debug)]
pub struct UninstallEntry {
    pub install_location: String,
    pub display_icon: String,
    pub uninstall_string: String,
}

/// 扫描到的本机应用，供前端「导入本机应用」列表使用。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledApp {
    pub name: String,
    pub exe_path: String,
    pub publisher: String,
    pub version: String,
    pub icon_data_url: Option<String>,
}

#[derive(Clone, Debug)]
struct InstalledCandidate {
    name: String,
    publisher: String,
    version: String,
    entry: UninstallEntry,
}

const EXCLUDED_STEMS: [&str; 8] = [
    "uninstall", "unins", "elevate", "setup", "installer", "crash", "msiexec", "update",
];

#[cfg(windows)]
pub fn snapshot_entries() -> HashMap<String, UninstallEntry> {
    scan_uninstall()
}

#[cfg(not(windows))]
pub fn snapshot_entries() -> HashMap<String, UninstallEntry> {
    HashMap::new()
}

#[cfg(windows)]
pub fn snapshot_common_exes() -> HashSet<String> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<Option<(std::time::Instant, HashSet<String>)>>,
    > = std::sync::OnceLock::new();
    const TTL: std::time::Duration = std::time::Duration::from_secs(30);

    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some((captured, snapshot)) = &*guard {
            if captured.elapsed() < TTL {
                return snapshot.clone();
            }
        }
    }

    let snapshot = collect_common_exes();
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((std::time::Instant::now(), snapshot.clone()));
    }
    snapshot
}

#[cfg(not(windows))]
pub fn snapshot_common_exes() -> HashSet<String> {
    HashSet::new()
}

#[cfg(windows)]
fn scan_uninstall() -> HashMap<String, UninstallEntry> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    const PATHS: [&str; 2] = [
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
        r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
    ];
    let mut out = HashMap::new();
    for (root_name, hkey) in [("HKLM", HKEY_LOCAL_MACHINE), ("HKCU", HKEY_CURRENT_USER)] {
        for sub in PATHS {
            let Ok(key) = RegKey::predef(hkey).open_subkey(sub) else {
                continue;
            };
            for sk in key.enum_keys().filter_map(Result::ok) {
                let Ok(item) = key.open_subkey(&sk) else {
                    continue;
                };
                let display_name: String = item.get_value("DisplayName").unwrap_or_default();
                if display_name.trim().is_empty() {
                    continue;
                }
                let entry = UninstallEntry {
                    install_location: item.get_value("InstallLocation").unwrap_or_default(),
                    display_icon: item.get_value("DisplayIcon").unwrap_or_default(),
                    uninstall_string: item.get_value("UninstallString").unwrap_or_default(),
                };
                out.insert(format!("{root_name}\\{sub}\\{sk}"), entry);
            }
        }
    }
    out
}

#[cfg(windows)]
fn collect_common_exes() -> HashSet<String> {
    let mut roots = Vec::new();
    if let Some(value) = std::env::var_os("ProgramFiles") {
        roots.push(PathBuf::from(value));
    }
    if let Some(value) = std::env::var_os("ProgramFiles(x86)") {
        roots.push(PathBuf::from(value));
    }
    if let Some(value) = std::env::var_os("LOCALAPPDATA") {
        roots.push(PathBuf::from(value).join("Programs"));
    }
    let mut out = HashSet::new();
    for root in roots {
        if root.is_dir() {
            collect_exes(&root, 0, &mut out);
        }
    }
    out
}

#[cfg(windows)]
fn collect_exes(dir: &Path, depth: usize, out: &mut HashSet<String>) {
    // 深度 0=根目录，覆盖 根\应用\bin\app.exe 这类三层结构。
    const MAX_DEPTH: usize = 2;
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            collect_exes(&path, depth + 1, out);
        } else if path.extension().map(|e| e.eq_ignore_ascii_case("exe")).unwrap_or(false) {
            out.insert(path.to_string_lossy().to_lowercase());
        }
    }
}

#[cfg(windows)]
fn find_new_common_exe(
    before: &HashSet<String>,
    started: SystemTime,
    hints: &[String],
) -> Option<PathBuf> {
    let after = collect_common_exes();
    let mut candidates = Vec::new();
    for path in after.difference(before) {
        let p = PathBuf::from(path);
        let fresh = std::fs::metadata(&p)
            .ok()
            .map(|meta| {
                let modified_recent = meta
                    .modified()
                    .ok()
                    .map(|t| t >= started)
                    .unwrap_or(false);
                let created_recent = meta
                    .created()
                    .ok()
                    .map(|t| t >= started)
                    .unwrap_or(false);
                modified_recent || created_recent
            })
            .unwrap_or(false);
        if fresh {
            candidates.push(p);
        }
    }
    pick_best(candidates, hints)
}

/// 返回注册表中新增或发生变化的卸载条目。
pub fn find_new_entry(
    before: &HashMap<String, UninstallEntry>,
    after: &HashMap<String, UninstallEntry>,
) -> Option<UninstallEntry> {
    for (key, entry) in after {
        match before.get(key) {
            None => return Some(entry.clone()),
            Some(old) => {
                if old.install_location != entry.install_location
                    || old.display_icon != entry.display_icon
                    || old.uninstall_string != entry.uninstall_string
                {
                    return Some(entry.clone());
                }
            }
        }
    }
    None
}

/// 从带引号/图标序号/参数的字符串中解析出 exe 路径。
fn path_from_field(raw: &str) -> Option<PathBuf> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let candidate = if let Some(rest) = raw.strip_prefix('"') {
        let end = rest.find('"')?;
        &rest[..end]
    } else {
        let token = raw.split_whitespace().next()?;
        token.split(',').next().unwrap_or(token)
    };
    let candidate = candidate.trim();
    if candidate.is_empty() {
        return None;
    }
    let p = PathBuf::from(candidate);
    if p.extension().map(|e| e.eq_ignore_ascii_case("exe")).unwrap_or(false) {
        Some(p)
    } else {
        None
    }
}

fn install_dirs(entry: &UninstallEntry) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let location = entry.install_location.trim().trim_matches(['\\', '/']);
    if !location.is_empty() {
        let dir = PathBuf::from(location);
        // 跳过盘符根目录，避免误扫整个磁盘。
        if dir.parent().is_some() && dir.is_dir() {
            dirs.push(dir);
        }
    }
    if let Some(uninstaller) = path_from_field(&entry.uninstall_string) {
        if let Some(parent) = uninstaller.parent() {
            let parent = parent.to_path_buf();
            if parent.parent().is_some() && parent.is_dir() && !dirs.contains(&parent) {
                dirs.push(parent);
            }
        }
    }
    dirs
}

/// 给候选 exe 打分：与提示词（应用名/安装包名）越接近分越高；安装器辅助程序直接排除。
pub fn exe_score(stem: &str, hints: &[String]) -> i32 {
    let lower = stem.to_lowercase();
    if EXCLUDED_STEMS.iter().any(|e| lower.contains(e)) {
        return -1000;
    }
    hints
        .iter()
        .filter(|h| h.trim().len() >= 3)
        .fold(0i32, |best, hint| {
            let hint = hint.trim().to_lowercase();
            let score = if lower == hint {
                100
            } else if lower.contains(&hint) {
                60
            } else if hint.contains(&lower) && lower.len() >= 3 {
                40
            } else {
                0
            };
            best.max(score)
        })
}

fn pick_best(candidates: Vec<PathBuf>, hints: &[String]) -> Option<PathBuf> {
    let mut scored: Vec<(i32, PathBuf)> = candidates
        .into_iter()
        .filter(|p| p.is_file())
        .map(|p| {
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            (exe_score(&stem, hints), p)
        })
        .filter(|(score, _)| *score > -1000)
        .collect();
    if scored.is_empty() {
        return None;
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    if scored[0].0 > 0 || scored.len() == 1 {
        return Some(scored.remove(0).1);
    }
    None
}

/// 从单个卸载条目推导主程序 exe 路径。
pub fn exe_from_entry(entry: &UninstallEntry, hints: &[String]) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(icon_exe) = path_from_field(&entry.display_icon) {
        candidates.push(icon_exe);
    }
    for dir in install_dirs(entry) {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for item in entries.filter_map(Result::ok) {
                let path = item.path();
                if path.is_file()
                    && path
                        .extension()
                        .map(|e| e.eq_ignore_ascii_case("exe"))
                        .unwrap_or(false)
                {
                    candidates.push(path);
                }
            }
        }
    }
    pick_best(candidates, hints)
}

/// 读取注册表里所有可见的已安装程序，过滤系统组件与更新补丁。
#[cfg(windows)]
fn registry_candidates() -> Vec<InstalledCandidate> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    const PATHS: [&str; 2] = [
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
        r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
    ];

    let mut out = Vec::new();
    for hkey in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        for sub in PATHS {
            let Ok(key) = RegKey::predef(hkey).open_subkey(sub) else {
                continue;
            };
            for sk in key.enum_keys().filter_map(Result::ok) {
                let Ok(item) = key.open_subkey(&sk) else {
                    continue;
                };
                let name = item
                    .get_value::<String, _>("DisplayName")
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if name.is_empty() {
                    continue;
                }
                // 更新补丁、系统组件和子条目都不是可启动的应用。
                let system_component: u32 = item.get_value("SystemComponent").unwrap_or(0);
                let parent: String = item.get_value("ParentKeyName").unwrap_or_default();
                if system_component == 1 || !parent.trim().is_empty() {
                    continue;
                }
                if name.starts_with("Update for ") || name.starts_with("KB") {
                    continue;
                }
                out.push(InstalledCandidate {
                    name,
                    publisher: item.get_value("Publisher").unwrap_or_default(),
                    version: item.get_value("DisplayVersion").unwrap_or_default(),
                    entry: UninstallEntry {
                        install_location: item.get_value("InstallLocation").unwrap_or_default(),
                        display_icon: item.get_value("DisplayIcon").unwrap_or_default(),
                        uninstall_string: item.get_value("UninstallString").unwrap_or_default(),
                    },
                });
            }
        }
    }
    out
}

/// 优先用 DisplayIcon 指向的 exe，其次在安装目录里挑一个最匹配的主程序。
#[cfg(windows)]
fn exe_for_candidate(candidate: &InstalledCandidate) -> Option<PathBuf> {
    if let Some(exe) = path_from_field(&candidate.entry.display_icon) {
        if exe.is_file() {
            return Some(exe);
        }
    }
    exe_from_entry(&candidate.entry, &[candidate.name.to_lowercase()])
}

/// 扫描本机已安装的三方应用，跳过无法定位主程序的条目并按名称排序。
#[cfg(windows)]
pub fn scan_installed_apps() -> Vec<InstalledApp> {
    let current = std::env::current_exe()
        .ok()
        .map(|path| path.to_string_lossy().to_lowercase());
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    for candidate in registry_candidates() {
        let Some(exe) = exe_for_candidate(&candidate) else {
            continue;
        };
        let exe_path = exe.to_string_lossy().to_string();
        let key = exe_path.to_lowercase();
        if Some(&key) == current.as_ref() || !seen.insert(key) {
            continue;
        }
        let icon_data_url =
            crate::icon::extract_exe_icon(&exe, 48).map(|bytes| crate::icon::png_to_data_url(&bytes));
        apps.push(InstalledApp {
            name: candidate.name,
            exe_path,
            publisher: candidate.publisher.trim().to_string(),
            version: candidate.version.trim().to_string(),
            icon_data_url,
        });
    }
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}

#[cfg(not(windows))]
pub fn scan_installed_apps() -> Vec<InstalledApp> {
    Vec::new()
}

/// 判断下载的文件是不是安装包（msi 或名字带 setup/install）。
pub fn looks_like_installer(path: &Path) -> bool {
    if path
        .extension()
        .map(|e| e.eq_ignore_ascii_case("msi"))
        .unwrap_or(false)
    {
        return true;
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    stem.contains("setup") || stem.contains("install")
}

/// 去掉安装包名里的常见后缀词，得到更干净的主程序名提示。
fn strip_installer_tokens(stem: &str) -> String {
    const TOKENS: [&str; 11] = [
        "-setup", "_setup", "setup-", "-installer", "installer-", "-win64", "-x64", "-amd64",
        "-windows", "-win32", "-x86",
    ];
    let mut current = stem.to_string();
    for token in TOKENS {
        current = current.replace(token, "");
    }
    current
}

/// 安装程序启动后的后台检测：轮询注册表与常见目录，找到后写回配置并通知前端。
#[allow(clippy::too_many_arguments)]
pub fn detect_and_configure(
    app: AppHandle,
    app_id: String,
    app_name: String,
    asset_name: String,
    installer_path: PathBuf,
    started: SystemTime,
    before_entries: HashMap<String, UninstallEntry>,
    before_exes: HashSet<String>,
) {
    use tauri::Emitter;
    use tauri::Manager;

    let notify = |detail: &str, status: &str| {
        let payload = crate::commands::progress(&app_id, "detect", 100.0, 0, 0, detail, status);
        let _ = app.emit("install-progress", payload);
    };
    notify("正在自动检测安装位置…", "running");

    let stem = installer_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let cleaned = strip_installer_tokens(&stem);
    let hints = vec![app_name.to_lowercase(), stem.clone(), cleaned];

    // 1) 轮询注册表新增/变化的卸载条目（最多约 90 秒，覆盖 UAC 等待）。
    let mut found: Option<PathBuf> = None;
    for _ in 0..45 {
        std::thread::sleep(std::time::Duration::from_secs(2));
        let after = snapshot_entries();
        if let Some(entry) = find_new_entry(&before_entries, &after) {
            if let Some(exe) = exe_from_entry(&entry, &hints) {
                found = Some(exe);
                break;
            }
        }
    }

    // 2) 常见安装目录里出现的新 exe。
    if found.is_none() {
        found = find_new_common_exe(&before_exes, started, &hints);
    }

    // 3) 便携程序：下载的文件本身就是可执行文件。
    if found.is_none() && !looks_like_installer(&installer_path) && installer_path.is_file() {
        found = Some(installer_path);
    }

    match found {
        Some(exe) => {
            let result = (|| -> Result<(), String> {
                let state = app.state::<crate::state::AppState>();
                let mut guard = state.config.lock().map_err(|_| "配置被锁定".to_string())?;
                let entry = guard
                    .apps
                    .iter_mut()
                    .find(|a| a.id == app_id)
                    .ok_or_else(|| "找不到该应用".to_string())?;
                entry.exe_path = exe.to_string_lossy().to_string();
                crate::config::save(&state.config_path, &guard)?;
                Ok(())
            })();
            match result {
                Ok(()) => notify(&format!("已自动配置可执行文件：{}", exe.display()), "done"),
                Err(err) => notify(&format!("自动配置失败：{err}"), "error"),
            }
        }
        None => notify("未自动检测到安装位置，请在应用配置中手动填写可执行文件路径", "error"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hints() -> Vec<String> {
        vec![
            "huecopy".into(),
            "huecopy-1.2-setup".into(),
            "huecopy-1.2".into(),
        ]
    }

    #[test]
    fn scores_exact_match_higher() {
        assert!(exe_score("HueCopy", &hints()) > exe_score("HueCopyHelper", &hints()));
        assert!(exe_score("HueCopy", &hints()) > exe_score("SomethingElse", &hints()));
    }

    #[test]
    fn excludes_installer_helpers() {
        assert_eq!(exe_score("unins000", &hints()), -1000);
        assert_eq!(exe_score("Uninstall HueCopy", &hints()), -1000);
        assert_eq!(exe_score("Setup", &hints()), -1000);
    }

    #[test]
    fn finds_new_or_changed_entry() {
        let mut before = HashMap::new();
        before.insert(
            "k".to_string(),
            UninstallEntry {
                install_location: String::new(),
                display_icon: "a".into(),
                uninstall_string: String::new(),
            },
        );
        let after = before.clone();
        assert!(find_new_entry(&before, &after).is_none());

        let mut after = before.clone();
        after.insert(
            "new".to_string(),
            UninstallEntry {
                install_location: String::new(),
                display_icon: String::new(),
                uninstall_string: String::new(),
            },
        );
        assert!(find_new_entry(&before, &after).is_some());

        let mut changed = before.clone();
        changed.get_mut("k").unwrap().display_icon = "b".into();
        assert!(find_new_entry(&before, &changed).is_some());
    }

    #[test]
    fn parses_display_icon_paths() {
        assert_eq!(
            path_from_field(r#"C:\Apps\HueCopy\HueCopy.exe,0"#),
            Some(PathBuf::from(r"C:\Apps\HueCopy\HueCopy.exe"))
        );
        assert_eq!(
            path_from_field(r#""C:\Program Files\App\app.exe""#),
            Some(PathBuf::from(r"C:\Program Files\App\app.exe"))
        );
        assert_eq!(path_from_field(r"C:\Apps\icon.ico"), None);
    }

    #[test]
    fn detects_portable_names() {
        assert!(looks_like_installer(Path::new("app-setup.exe")));
        assert!(looks_like_installer(Path::new("installer.exe")));
        assert!(looks_like_installer(Path::new("app.msi")));
        assert!(!looks_like_installer(Path::new("jq-windows-amd64.exe")));
    }

    #[test]
    #[cfg(windows)]
    #[ignore] // 需要真实系统注册表，仅本机手动验证
    fn scan_uninstall_finds_entries() {
        assert!(!snapshot_entries().is_empty());
        assert!(!snapshot_common_exes().is_empty());
    }

    #[test]
    #[cfg(windows)]
    #[ignore] // 需要真实系统注册表，仅本机手动验证
    fn scan_installed_lists_real_apps() {
        let apps = scan_installed_apps();
        assert!(!apps.is_empty());
        assert!(apps
            .iter()
            .all(|app| Path::new(&app.exe_path).is_file()));
    }
}
