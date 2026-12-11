//! Small shared helpers.
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, RECT};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState;

/// &str -> NUL-terminated UTF-16.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn u16s(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

pub const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

/// Darkens (f < 1) or lightens (f > 1) a colour.
pub fn shade(c: COLORREF, f: f32) -> COLORREF {
    let ch = |v: u32| -> u8 { ((v as f32) * f).round().clamp(0.0, 255.0) as u8 };
    rgb(ch(c & 0xFF), ch((c >> 8) & 0xFF), ch((c >> 16) & 0xFF))
}

pub fn x_lparam(l: LPARAM) -> i32 {
    (l & 0xFFFF) as u16 as i16 as i32
}

pub fn y_lparam(l: LPARAM) -> i32 {
    ((l >> 16) & 0xFFFF) as u16 as i16 as i32
}

pub fn loword(v: usize) -> u32 {
    (v & 0xFFFF) as u32
}

pub fn hiword(v: usize) -> u32 {
    ((v >> 16) & 0xFFFF) as u32
}

pub fn key_down(vk: u16) -> bool {
    unsafe { GetKeyState(vk as i32) < 0 }
}

pub fn dpi_of(h: HWND) -> u32 {
    let d = unsafe { GetDpiForWindow(h) };
    if d == 0 {
        96
    } else {
        d
    }
}

/// Converts DIPs (96 DPI) to pixels for a given DPI.
pub fn px(v: i32, dpi: u32) -> i32 {
    (v * dpi as i32 + 48) / 96
}

pub fn rect(l: i32, t: i32, r: i32, b: i32) -> RECT {
    RECT {
        left: l,
        top: t,
        right: r,
        bottom: b,
    }
}

pub fn in_rect(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
