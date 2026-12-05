use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// 注册全局快捷键。首选用户配置；若被系统占用（如 Win+Space），
/// 依次回退到备用组合，并返回实际生效的组合与提示。
pub fn apply(app: &AppHandle, desired: &str) -> Result<(String, Option<String>), String> {
    let manager = app.global_shortcut();
    let _ = manager.unregister_all();

    let mut candidates: Vec<String> = Vec::new();
    let desired = desired.trim();
    if !desired.is_empty() {
        candidates.push(desired.to_string());
    }
    for fallback in ["Ctrl+Alt+Space", "Ctrl+Shift+Space", "Alt+Space"] {
        if !candidates.iter().any(|c| c.eq_ignore_ascii_case(fallback)) {
            candidates.push(fallback.to_string());
        }
    }

    let mut failures: Vec<String> = Vec::new();
    for (index, candidate) in candidates.iter().enumerate() {
        let shortcut: Shortcut = match candidate.parse() {
            Ok(value) => value,
            Err(err) => {
                failures.push(format!("{candidate}：{err}"));
                continue;
            }
        };
        match manager.on_shortcut(shortcut, |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                crate::window::toggle(app);
            }
        }) {
            Ok(()) => {
                let warning = if index == 0 {
                    None
                } else {
                    Some(format!(
                        "{desired} 已被系统占用，已临时回退到 {candidate}，可在设置中更换"
                    ))
                };
                return Ok((candidate.clone(), warning));
            }
            Err(err) => failures.push(format!("{candidate}：{err}")),
        }
    }

    Err(format!(
        "无法注册全局快捷键（{}）",
        failures.join("；")
    ))
}
