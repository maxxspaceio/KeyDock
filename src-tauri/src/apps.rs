use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;

use crate::config::AppEntry;
use crate::icon;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppView {
    #[serde(flatten)]
    pub app: AppEntry,
    pub installed: bool,
    pub icon_data_url: Option<String>,
    pub launch_count: u64,
    pub last_launched: u64,
}

pub fn is_installed(app: &AppEntry) -> bool {
    let path = app.exe_path.trim();
    !path.is_empty() && Path::new(path).is_file()
}

/// 把启动参数字符串拆成参数数组，支持双引号包裹空格。
pub fn split_args(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    for ch in raw.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ' ' | '\t' | '\r' | '\n' if !in_quotes => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(ch),
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

pub fn launch(app: &AppEntry) -> Result<(), String> {
    let exe = app.exe_path.trim();
    if exe.is_empty() {
        return Err("未配置可执行文件路径".into());
    }
    let exe_path = Path::new(exe);
    if !exe_path.is_file() {
        return Err(format!("可执行文件不存在：{exe}"));
    }

    let mut command = std::process::Command::new(exe_path);
    for arg in split_args(&app.launch_args) {
        command.arg(arg);
    }
    if !app.working_dir.trim().is_empty() {
        command.current_dir(PathBuf::from(app.working_dir.trim()));
    } else if let Some(parent) = exe_path.parent() {
        command.current_dir(parent);
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    command
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("启动失败：{e}"))
}

/// 以管理员身份启动应用，触发系统 UAC 确认。
#[cfg(windows)]
pub fn launch_elevated(app: &AppEntry) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    fn wide(value: &OsStr) -> Vec<u16> {
        value.encode_wide().chain(std::iter::once(0)).collect()
    }

    let exe = app.exe_path.trim();
    if exe.is_empty() {
        return Err("未配置可执行文件路径".into());
    }
    let exe_path = Path::new(exe);
    if !exe_path.is_file() {
        return Err(format!("可执行文件不存在：{exe}"));
    }
    let working_dir = if app.working_dir.trim().is_empty() {
        exe_path.parent().map(Path::to_path_buf).unwrap_or_default()
    } else {
        PathBuf::from(app.working_dir.trim())
    };

    let operation = wide(OsStr::new("runas"));
    let file = wide(exe_path.as_os_str());
    let args = app.launch_args.trim();
    let parameters = if args.is_empty() {
        None
    } else {
        Some(wide(OsStr::new(args)))
    };
    let directory = wide(working_dir.as_os_str());

    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(operation.as_ptr()),
            PCWSTR(file.as_ptr()),
            parameters
                .as_ref()
                .map(|value| PCWSTR(value.as_ptr()))
                .unwrap_or(PCWSTR::null()),
            PCWSTR(directory.as_ptr()),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        return Err(format!("以管理员身份启动失败（错误码 {}）", result.0 as isize));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn launch_elevated(_app: &AppEntry) -> Result<(), String> {
    Err("当前平台不支持以管理员身份启动".into())
}

fn cache_key(app: &AppEntry) -> Option<(String, u64)> {
    let path = Path::new(app.exe_path.trim());
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.to_string_lossy().to_lowercase().hash(&mut hasher);
    modified.hash(&mut hasher);
    meta.len().hash(&mut hasher);
    Some((format!("{:016x}", hasher.finish()), modified))
}

/// 取应用图标：优先自定义图标，其次从 exe 提取并缓存到本地目录。
pub fn icon_data_url(
    app: &AppEntry,
    cache_dir: &Path,
    memory: &Mutex<HashMap<String, (u64, String)>>,
) -> Option<String> {
    let custom = app.icon_path.trim();
    if !custom.is_empty() {
        if let Some(url) = icon::custom_icon_data_url(Path::new(custom)) {
            return Some(url);
        }
    }
    if !is_installed(app) {
        return None;
    }
    let (key, modified) = cache_key(app)?;
    if let Ok(memory) = memory.lock() {
        if let Some((cached_modified, url)) = memory.get(&key) {
            if *cached_modified == modified {
                return Some(url.clone());
            }
        }
    }

    let cached_path = cache_dir.join(format!("{key}.png"));
    let bytes = match std::fs::read(&cached_path) {
        Ok(bytes) => bytes,
        Err(_) => {
            let bytes = icon::extract_exe_icon(Path::new(app.exe_path.trim()), 64)?;
            let _ = std::fs::create_dir_all(cache_dir);
            let _ = std::fs::write(&cached_path, &bytes);
            bytes
        }
    };
    let url = icon::png_to_data_url(&bytes);
    if let Ok(mut memory) = memory.lock() {
        memory.insert(key, (modified, url.clone()));
    }
    Some(url)
}

#[cfg(windows)]
pub fn shell_open(path: &Path, params: Option<&str>) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    fn wide(value: &OsStr) -> Vec<u16> {
        value.encode_wide().chain(std::iter::once(0)).collect()
    }

    let operation = wide(OsStr::new("open"));
    let file = wide(path.as_os_str());
    let parameters = params.map(|p| wide(OsStr::new(p)));
    let param_ptr = parameters
        .as_ref()
        .map(|v| PCWSTR(v.as_ptr()))
        .unwrap_or(PCWSTR::null());

    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(operation.as_ptr()),
            PCWSTR(file.as_ptr()),
            param_ptr,
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        Err(format!("无法启动安装程序：{}", path.display()))
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
pub fn shell_open(_path: &Path, _params: Option<&str>) -> Result<(), String> {
    Err("当前平台不支持".into())
}

/// 根据安装包扩展名推断静默参数，识别不出来时返回 None 让调用方决定是否继续。
pub fn infer_silent_flags(name: &str) -> Option<Vec<String>> {
    let lower = name.to_lowercase();
    if lower.ends_with(".msi") {
        // msiexec /i xxx.msi /qn /norestart —— /q+ /q- 会弹进度条，/qn 才是完全静默。
        Some(vec!["/qn".into(), "/norestart".into()])
    } else if lower.ends_with(".exe") {
        // NSIS /S 静默安装；带 /D= 可指定目录但 KeyDock 不需要干预。
        if lower.contains("nsis") {
            return Some(vec!["/S".into()]);
        }
        // Inno Setup：官方推荐 /VERYSILENT /SUPPRESSMSGBOXES /NORESTART。
        if lower.contains("inno") || lower.contains("innosetup") {
            return Some(vec![
                "/VERYSILENT".into(),
                "/SUPPRESSMSGBOXES".into(),
                "/NORESTART".into(),
            ]);
        }
        // WiX Burn / WiX Toolset：/quiet /norestart。
        if lower.contains("wix") || lower.contains("burn") {
            return Some(vec!["/quiet".into(), "/norestart".into()]);
        }
        // 7-Zip 自解压：-y 全部覆盖，自动解压到临时目录。
        if lower.contains("7z") || lower.contains("sevenzip") {
            let tmp = std::env::temp_dir()
                .join(format!("keydock-extract-{}", uuid::Uuid::new_v4()));
            Some(vec![
                "-y".into(),
                "-o".to_string() + &tmp.to_string_lossy(),
            ])
        } else {
            // 各厂商自研安装器：识别不出来，保持 GUI 或让用户自行配置。
            None
        }
    } else {
        None
    }
}

/// 静默启动安装器：msi 走 msiexec，exe 走 Command::spawn。
#[cfg(windows)]
pub fn run_installer_silent(path: &Path) -> Result<(), String> {
    let extension = path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_lowercase();
    let Some(flags) = infer_silent_flags(path.file_name().and_then(|v| v.to_str()).unwrap_or("")) else {
        return Err(format!(
            "未能确定 {} 的静默参数，请先手动确认或改用普通安装",
            path.display()
        ));
    };

    let mut command = if extension == "msi" {
        let mut cmd = std::process::Command::new("msiexec");
        cmd.arg("/i").arg(path);
        cmd
    } else {
        std::process::Command::new(path)
    };
    for flag in flags {
        command.arg(flag);
    }
    // 静默模式下继承父进程标准流即可，不等待子进程。
    let _ = command
        .spawn()
        .map_err(|e| format!("启动静默安装失败：{e}"))?;
    Ok(())
}

#[cfg(not(windows))]
pub fn run_installer_silent(_path: &Path) -> Result<(), String> {
    Err("当前平台不支持".into())
}

#[cfg(test)]
mod tests {
    use super::split_args;
    use super::infer_silent_flags;

    #[test]
    fn splits_plain_arguments() {
        assert_eq!(split_args("--dev --port 8080"), ["--dev", "--port", "8080"]);
    }

    #[test]
    fn keeps_quoted_values_together() {
        assert_eq!(
            split_args(r#"--title "My App" --flag"#),
            ["--title", "My App", "--flag"]
        );
    }

    #[test]
    fn trims_extra_spaces() {
        assert!(split_args("   ").is_empty());
    }

    #[test]
    fn infers_silent_flags_for_known_installers() {
        assert_eq!(
            infer_silent_flags("Setup.msi"),
            Some(vec!["/qn".to_string(), "/norestart".to_string()])
        );
        assert_eq!(
            infer_silent_flags("myapp-inno-setup.exe"),
            Some(vec![
                "/VERYSILENT".to_string(),
                "/SUPPRESSMSGBOXES".to_string(),
                "/NORESTART".to_string(),
            ])
        );
        assert_eq!(
            infer_silent_flags("nsis-installer.exe"),
            Some(vec!["/S".to_string()])
        );
        assert_eq!(
            infer_silent_flags("wix-bundle.exe"),
            Some(vec!["/quiet".to_string(), "/norestart".to_string()])
        );
        // 厂商自研安装器：扩展名是 exe 但关键字不命中，返回 None。
        assert!(infer_silent_flags("VisualStudioSetup.exe").is_none());
        assert!(infer_silent_flags("Something.dmg").is_none());
    }
}
