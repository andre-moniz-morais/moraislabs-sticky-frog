//! Montserrat font (SIL OFL 1.1), bundled in the executable.
//!
//! In Direct2D mode RichEdit uses DirectWrite, which does not see memory-only fonts.
//! So the font is installed for the current user (no admin rights needed), in
//! %LOCALAPPDATA%\Microsoft\Windows\Fonts + HKCU\...\Fonts, just like Windows does when
//! you choose "Install" on a .ttf. It is also registered as a process-private GDI font
//! so it is available immediately, even on the very first run.
use crate::util::wide;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::Graphics::Gdi::{AddFontResourceExW, FR_PRIVATE};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, HWND_BROADCAST, WM_FONTCHANGE};

/// Family used for the note text and the UI.
pub const TEXT_FONT: &str = "Montserrat";
/// Font for the checkbox symbols (☐ ☑), which Montserrat does not have.
pub const SYMBOL_FONT: &str = "Segoe UI Symbol";

const FONTS: [(&str, &str, &[u8]); 4] = [
    (
        "Montserrat-Regular.ttf",
        "Montserrat Regular (TrueType)",
        include_bytes!("../assets/fonts/Montserrat-Regular.ttf"),
    ),
    (
        "Montserrat-Italic.ttf",
        "Montserrat Italic (TrueType)",
        include_bytes!("../assets/fonts/Montserrat-Italic.ttf"),
    ),
    (
        "Montserrat-Bold.ttf",
        "Montserrat Bold (TrueType)",
        include_bytes!("../assets/fonts/Montserrat-Bold.ttf"),
    ),
    (
        "Montserrat-BoldItalic.ttf",
        "Montserrat Bold Italic (TrueType)",
        include_bytes!("../assets/fonts/Montserrat-BoldItalic.ttf"),
    ),
];

const FONTS_KEY: &str = "Software\\Microsoft\\Windows NT\\CurrentVersion\\Fonts";

/// Makes sure Montserrat is installed for the user and loaded in this process.
pub fn install() {
    let Ok(local) = std::env::var("LOCALAPPDATA") else {
        return;
    };
    let dir = PathBuf::from(local)
        .join("Microsoft")
        .join("Windows")
        .join("Fonts");
    let _ = std::fs::create_dir_all(&dir);
    let mut changed = false;
    for (file, reg_name, data) in FONTS {
        let path = dir.join(file);
        let ok = std::fs::metadata(&path)
            .map(|m| m.len() == data.len() as u64)
            .unwrap_or(false);
        if !ok {
            if std::fs::write(&path, data).is_err() {
                continue;
            }
            changed = true;
        }
        let wpath = wide(&path.display().to_string());
        if register(reg_name, &wpath) {
            changed = true;
        }
        unsafe {
            AddFontResourceExW(wpath.as_ptr(), FR_PRIVATE, null());
        }
    }
    if changed {
        unsafe {
            PostMessageW(HWND_BROADCAST, WM_FONTCHANGE, 0, 0);
        }
    }
}

/// Registers the font under HKCU. Returns true if it wrote something new.
fn register(name: &str, wpath: &[u16]) -> bool {
    unsafe {
        let mut key: HKEY = null_mut();
        let k = wide(FONTS_KEY);
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            k.as_ptr(),
            0,
            null(),
            0,
            KEY_READ | KEY_SET_VALUE,
            null(),
            &mut key,
            null_mut(),
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let n = wide(name);
        let mut buf = vec![0u16; 1024];
        let mut size = (buf.len() * 2) as u32;
        let mut ty = 0u32;
        let same = RegQueryValueExW(
            key,
            n.as_ptr(),
            null(),
            &mut ty,
            buf.as_mut_ptr() as *mut u8,
            &mut size,
        ) == ERROR_SUCCESS
            && ty == REG_SZ
            && {
                let len = (size as usize / 2).min(buf.len());
                let cur: Vec<u16> = buf[..len].iter().copied().take_while(|&c| c != 0).collect();
                cur.as_slice() == &wpath[..wpath.len() - 1]
            };
        let mut wrote = false;
        if !same {
            wrote = RegSetValueExW(
                key,
                n.as_ptr(),
                0,
                REG_SZ,
                wpath.as_ptr() as *const u8,
                (wpath.len() * 2) as u32,
            ) == ERROR_SUCCESS;
        }
        RegCloseKey(key);
        wrote
    }
}
