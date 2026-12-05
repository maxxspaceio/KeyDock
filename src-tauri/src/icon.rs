use std::io::Cursor;
use std::path::Path;

use base64::Engine;
use image::ImageFormat;

pub fn png_to_data_url(bytes: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

/// 读取用户指定的自定义图标。SVG 直接按原样内联，位图统一转成 PNG data URL。
pub fn custom_icon_data_url(path: &Path) -> Option<String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "svg" {
        let raw = std::fs::read(path).ok()?;
        return Some(format!(
            "data:image/svg+xml;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(raw)
        ));
    }
    let img = image::open(path).ok()?;
    let resized = if img.width() > 256 || img.height() > 256 {
        img.resize(128, 128, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    let mut out = Cursor::new(Vec::new());
    resized.write_to(&mut out, ImageFormat::Png).ok()?;
    Some(png_to_data_url(out.get_ref()))
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::null_mut;

    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BI_RGB,
        BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
    };
    use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
    use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
    use windows::Win32::UI::WindowsAndMessaging::{
        DestroyIcon, DrawIconEx, HICON, DI_NORMAL,
    };

    pub fn extract_icon_rgba(exe: &Path, size: u32) -> Option<image::RgbaImage> {
        let wide: Vec<u16> = exe
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut info = SHFILEINFOW::default();
        let ok = unsafe {
            SHGetFileInfoW(
                PCWSTR(wide.as_ptr()),
                FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&mut info),
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            )
        };
        if ok == 0 || info.hIcon.is_invalid() {
            return None;
        }
        let pixel = unsafe { render_icon(info.hIcon, size) };
        unsafe {
            let _ = DestroyIcon(info.hIcon);
        }
        pixel
    }

    unsafe fn render_icon(hicon: HICON, size: u32) -> Option<image::RgbaImage> {
        let hdc: HDC = CreateCompatibleDC(None);
        if hdc.is_invalid() {
            return None;
        }

        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            biHeight: -(size as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };

        let mut bits: *mut c_void = null_mut();
        let dib: HBITMAP =
            match CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bitmap) => bitmap,
                Err(_) => {
                    let _ = DeleteDC(hdc);
                    return None;
                }
            };
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(dib.0));
            let _ = DeleteDC(hdc);
            return None;
        }

        let old = SelectObject(hdc, HGDIOBJ(dib.0));
        let _ = DrawIconEx(hdc, 0, 0, hicon, size as i32, size as i32, 0, None, DI_NORMAL);

        let mut rgba = vec![0u8; (size * size * 4) as usize];
        unsafe {
            let src = std::slice::from_raw_parts(bits as *const u8, rgba.len());
            let mut has_alpha = false;
            for i in 0..(size * size) as usize {
                let b = src[i * 4];
                let g = src[i * 4 + 1];
                let r = src[i * 4 + 2];
                let a = src[i * 4 + 3];
                if a != 0 {
                    has_alpha = true;
                }
                rgba[i * 4] = r;
                rgba[i * 4 + 1] = g;
                rgba[i * 4 + 2] = b;
                rgba[i * 4 + 3] = a;
            }
            if !has_alpha {
                // 部分旧图标不带 alpha 通道，退化为按亮度抠图。
                for i in 0..(size * size) as usize {
                    let r = rgba[i * 4] as u32;
                    let g = rgba[i * 4 + 1] as u32;
                    let b = rgba[i * 4 + 2] as u32;
                    if r + g + b > 0 {
                        rgba[i * 4 + 3] = 255;
                    }
                }
            }
        }

        unsafe {
            if !old.is_invalid() {
                SelectObject(hdc, old);
            }
            let _ = DeleteObject(HGDIOBJ(dib.0));
            let _ = DeleteDC(hdc);
        }

        if rgba.iter().all(|v| *v == 0) {
            return None;
        }

        image::RgbaImage::from_raw(size, size, rgba)
    }
}

#[cfg(windows)]
pub fn extract_exe_icon(exe: &Path, size: u32) -> Option<Vec<u8>> {
    let image = win::extract_icon_rgba(exe, size)?;
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut out, ImageFormat::Png)
        .ok()?;
    Some(out.into_inner())
}

#[cfg(not(windows))]
pub fn extract_exe_icon(_exe: &Path, _size: u32) -> Option<Vec<u8>> {
    None
}
