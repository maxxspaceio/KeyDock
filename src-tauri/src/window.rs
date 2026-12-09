use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewWindow};

static LAST_SHOW_MS: AtomicU64 = AtomicU64::new(0);
/// 面板显示后是否已锚定左上角：之后只向下延展，不再重新居中。
static ANCHORED: AtomicBool = AtomicBool::new(false);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 刚呼出面板时 Windows 可能把焦点交回上一个前台窗口，
/// 此时不应把这次失焦当成“用户离开”而立即隐藏。
pub fn recently_shown(within_ms: u64) -> bool {
    let last = LAST_SHOW_MS.load(Ordering::SeqCst);
    last != 0 && now_ms().saturating_sub(last) < within_ms
}

/// 面板顶部固定在屏幕工作区高度的 1/4 处（可微调），水平居中。
const TOP_RATIO: f64 = 0.15;

pub fn center(window: &WebviewWindow) {
    let Ok(Some(monitor)) = window.current_monitor() else {
        return;
    };
    let area = monitor.work_area();
    let Ok(size) = window.outer_size() else {
        return;
    };
    let x = area.position.x + ((area.size.width as i32 - size.width as i32) / 2).max(0);
    let desired_y = area.position.y + (area.size.height as f64 * TOP_RATIO) as i32;
    // 面板过高时向上钳制，保证底部不越过工作区。
    let max_y = area.position.y + area.size.height as i32 - size.height as i32 - 16;
    let y = desired_y.min(max_y).max(area.position.y);
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

pub fn show(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let was_visible = window.is_visible().unwrap_or(false);
    center(&window);
    ANCHORED.store(true, Ordering::SeqCst);
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
    let _ = window.set_always_on_top(true);
    LAST_SHOW_MS.store(now_ms(), Ordering::SeqCst);
    if !was_visible {
        let _ = app.emit("launcher-shown", ());
    }

    // 从托盘/资源管理器启动时前台权限可能被系统拦截，稍后再补一次聚焦。
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(220));
        let inner = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            if let Some(window) = inner.get_webview_window("main") {
                let _ = window.set_focus();
            }
        });
    });
}

pub fn toggle(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        let _ = window.hide();
    } else {
        show(app);
    }
}

/// 前端根据自己的面板尺寸调整窗口大小，保证透明窗口不遮挡桌面点击。
/// 宽度固定；首次（未显示时）居中，显示后保持左上角不动，只向下延展。
#[tauri::command]
pub fn fit_window(app: AppHandle, width: f64, height: f64) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let (area_left, area_top, area_right, area_bottom, scale) = window
        .current_monitor()
        .ok()
        .flatten()
        .map(|monitor| {
            let area = monitor.work_area();
            (
                area.position.x as f64,
                area.position.y as f64,
                (area.position.x + area.size.width as i32) as f64,
                (area.position.y + area.size.height as i32) as f64,
                monitor.scale_factor(),
            )
        })
        .unwrap_or((0.0, 0.0, 1920.0, 1080.0, 1.0));

    let max_width = (area_right - area_left) / scale - 24.0;
    let max_height = (area_bottom - area_top) / scale - 24.0;
    let width = width.clamp(520.0, 1040.0).min(max_width);

    if !ANCHORED.load(Ordering::SeqCst) {
        let height = height.clamp(220.0, 940.0).min(max_height);
        let _ = window.set_size(LogicalSize::new(width, height));
        center(&window);
        return;
    }

    // 顶部固定：保持当前左上角，仅调整高度向下延展。
    let (left, top) = window
        .outer_position()
        .map(|p| (p.x as f64, p.y as f64))
        .unwrap_or((area_left, area_top));
    let available = ((area_bottom - 16.0 * scale) - top) / scale;
    let height = height
        .clamp(220.0, 940.0)
        .min(max_height)
        .min(available.max(220.0));
    let _ = window.set_size(LogicalSize::new(width, height));

    // 显示器变化导致越界时，把窗口横向夹回工作区。
    let right_limit = area_right - 16.0 * scale - width * scale;
    if left < area_left || left > right_limit {
        let _ = window.set_position(PhysicalPosition::new(area_left as i32, top as i32));
    }
}
