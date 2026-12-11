//! Global application state, host window (notification-area icon),
//! message loop and global shortcuts.
use crate::note::{self, NoteWin};
use crate::popup::Popup;
use crate::rich;
use crate::store::Store;
use crate::util::*;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const HOST_CLASS: &str = "StickyFrog.Host";
pub const WM_APP_TRAY: u32 = WM_APP + 1;
pub const WM_APP_SHOW: u32 = WM_APP + 2;

pub const CMD_NEW: usize = 1;
pub const CMD_SHOW_ALL: usize = 2;
pub const CMD_QUIT: usize = 3;
pub const CMD_AUTOSTART: usize = 4;
pub const CMD_SHORTCUTS: usize = 5;
pub const CMD_NOTE_BASE: usize = 1000;

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "StickyFrog";
const OLD_RUN_VALUE: &str = "StickyRust";

pub struct Fonts {
    pub dpi: u32,
    pub title: HFONT,
    pub icons: HFONT,
    pub tb_bold: HFONT,
    pub tb_italic: HFONT,
    pub tb_under: HFONT,
    pub tb_strike: HFONT,
    pub tb_text: HFONT,
    pub ui: HFONT,
}

pub struct App {
    pub hinst: HINSTANCE,
    pub host: HWND,
    pub store: Store,
    /// Box: every note needs a stable address (stored in GWLP_USERDATA).
    #[allow(clippy::vec_box)]
    pub notes: Vec<Box<NoteWin>>,
    pub popup: Popup,
    fonts: Vec<Fonts>,
    pub icon_small: HICON,
    pub quitting: bool,
    taskbar_created: u32,
    pub cf_png: u32,
    pub cf_rtf: u32,
}

static mut APP: *mut App = null_mut();

/// Access to the global state. The app runs on a single UI thread.
pub fn app() -> &'static mut App {
    unsafe { &mut *APP }
}

fn font(
    name: &str,
    pt10: i32,
    dpi: u32,
    weight: i32,
    italic: bool,
    under: bool,
    strike: bool,
) -> HFONT {
    let h = -((pt10 * dpi as i32) / 720);
    let face = wide(name);
    unsafe {
        CreateFontW(
            h,
            0,
            0,
            0,
            weight,
            italic as u32,
            under as u32,
            strike as u32,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            (DEFAULT_PITCH | FF_DONTCARE) as u32,
            face.as_ptr(),
        )
    }
}

impl App {
    pub fn fonts(&mut self, dpi: u32) -> &Fonts {
        if let Some(i) = self.fonts.iter().position(|f| f.dpi == dpi) {
            return &self.fonts[i];
        }
        let ui = crate::fonts::TEXT_FONT;
        self.fonts.push(Fonts {
            dpi,
            title: font(ui, 95, dpi, FW_SEMIBOLD as i32, false, false, false),
            icons: font(
                "Segoe MDL2 Assets",
                100,
                dpi,
                FW_NORMAL as i32,
                false,
                false,
                false,
            ),
            tb_bold: font(ui, 105, dpi, FW_BOLD as i32, false, false, false),
            tb_italic: font(ui, 105, dpi, FW_NORMAL as i32, true, false, false),
            tb_under: font(ui, 105, dpi, FW_NORMAL as i32, false, true, false),
            tb_strike: font(ui, 105, dpi, FW_NORMAL as i32, false, false, true),
            tb_text: font(ui, 95, dpi, FW_SEMIBOLD as i32, false, false, false),
            ui: font(ui, 95, dpi, FW_NORMAL as i32, false, false, false),
        });
        self.fonts.last().unwrap()
    }

    pub fn note(&mut self, id: u64) -> Option<&mut NoteWin> {
        self.notes
            .iter_mut()
            .map(|b| b.as_mut())
            .find(|n| n.id == id)
    }

    /// Note that owns a window (the note itself, its editor or its rename box).
    pub fn note_by_hwnd(&mut self, h: HWND) -> Option<&mut NoteWin> {
        self.notes
            .iter_mut()
            .map(|b| b.as_mut())
            .find(|n| n.hwnd == h || n.edit == h || (!n.rename.is_null() && n.rename == h))
    }

    /// Opens a note (or brings it to the front).
    pub fn open_note(&mut self, id: u64) {
        if let Some(n) = self.note(id) {
            let h = n.hwnd;
            unsafe { ShowWindow(h, SW_SHOWNORMAL) };
            note::bring_to_front(h);
            return;
        }
        if self.store.meta(id).is_none() {
            return;
        }
        if let Some(m) = self.store.meta_mut(id) {
            m.open = true;
        }
        self.store.save_index();
        note::create_window(id);
    }

    /// Creates a new note next to `near` (another note) or next to the cursor.
    pub fn new_note(&mut self, near: HWND) {
        let dpi = if near.is_null() { 96 } else { dpi_of(near) };
        let (w, h) = (px(300, dpi), px(320, dpi));
        let (x, y) = unsafe {
            if !near.is_null() {
                let mut r = rect(0, 0, 0, 0);
                GetWindowRect(near, &mut r);
                (r.left + px(28, dpi), r.top + px(28, dpi))
            } else {
                let mut p = POINT { x: 0, y: 0 };
                GetCursorPos(&mut p);
                (p.x - w / 2, p.y - h / 2)
            }
        };
        let id = self.store.create(None, x, y, w, h);
        if let Some(src) = self.notes.iter().find(|n| n.hwnd == near).map(|n| n.id) {
            let color = self.store.meta(src).map(|m| m.color).unwrap_or(0);
            if let Some(m) = self.store.meta_mut(id) {
                m.color = color;
            }
        }
        self.open_note(id);
    }

    pub fn show_all_or_new(&mut self) {
        if self.notes.is_empty() {
            match self.store.by_recent().first() {
                Some(&(id, _)) => self.open_note(id),
                None => self.new_note(null_mut()),
            }
            return;
        }
        let hs: Vec<HWND> = self.notes.iter().map(|n| n.hwnd).collect();
        for h in hs {
            unsafe {
                ShowWindow(h, SW_SHOWNORMAL);
                SetForegroundWindow(h);
            }
        }
    }

    pub fn save_all(&mut self) {
        let ids: Vec<u64> = self.notes.iter().map(|n| n.id).collect();
        for id in ids {
            if let Some(n) = self.note(id) {
                n.save_now();
                n.store_geometry();
            }
        }
        self.store.save_index();
    }

    pub fn quit(&mut self) {
        self.save_all();
        self.quitting = true;
        self.popup.close();
        let hs: Vec<HWND> = self.notes.iter().map(|n| n.hwnd).collect();
        unsafe {
            for h in hs {
                DestroyWindow(h);
            }
            self.tray(NIM_DELETE);
            PostQuitMessage(0);
        }
    }

    fn tray(&self, msg: NOTIFY_ICON_MESSAGE) {
        unsafe {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.host;
            nid.uID = 1;
            nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.uCallbackMessage = WM_APP_TRAY;
            nid.hIcon = self.icon_small;
            let tip = u16s("Sticky Frog — notas");
            nid.szTip[..tip.len()].copy_from_slice(&tip);
            Shell_NotifyIconW(msg, &nid);
        }
    }

    /// Submenu with every note (most recent first). Returns the ids in item order.
    pub fn notes_submenu(&self) -> (HMENU, Vec<u64>) {
        unsafe {
            let m = CreatePopupMenu();
            let list = self.store.by_recent();
            let mut ids = Vec::new();
            for (i, (id, slug)) in list.iter().take(60).enumerate() {
                let open = self.notes.iter().any(|n| n.id == *id);
                let flags = if open {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING
                };
                let label = wide(&slug.replace('&', "&&"));
                AppendMenuW(m, flags, CMD_NOTE_BASE + i, label.as_ptr());
                ids.push(*id);
            }
            if ids.is_empty() {
                let l = wide("(sem notas)");
                AppendMenuW(m, MF_STRING | MF_GRAYED, 0, l.as_ptr());
            }
            (m, ids)
        }
    }

    fn tray_menu(&mut self) {
        unsafe {
            let m = CreatePopupMenu();
            let add = |id: usize, s: &str, flags: u32| {
                let w = wide(s);
                AppendMenuW(m, MF_STRING | flags, id, w.as_ptr());
            };
            add(CMD_NEW, "Nova nota\tCtrl+N", 0);
            add(CMD_SHOW_ALL, "Mostrar notas abertas", 0);
            let (sub, ids) = self.notes_submenu();
            let l = wide("Abrir nota");
            AppendMenuW(m, MF_POPUP, sub as usize, l.as_ptr());
            AppendMenuW(m, MF_SEPARATOR, 0, null());
            add(
                CMD_AUTOSTART,
                "Iniciar com o Windows",
                if autostart_enabled() { MF_CHECKED } else { 0 },
            );
            add(CMD_SHORTCUTS, "Atalhos de teclado", 0);
            AppendMenuW(m, MF_SEPARATOR, 0, null());
            add(CMD_QUIT, "Sair", 0);
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            SetForegroundWindow(self.host);
            let cmd = TrackPopupMenu(
                m,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                p.x,
                p.y,
                0,
                self.host,
                null(),
            ) as usize;
            PostMessageW(self.host, WM_NULL, 0, 0);
            DestroyMenu(m);
            match cmd {
                CMD_NEW => self.new_note(null_mut()),
                CMD_SHOW_ALL => self.show_all_or_new(),
                CMD_AUTOSTART => set_autostart(!autostart_enabled()),
                CMD_SHORTCUTS => show_shortcuts(self.host),
                CMD_QUIT => self.quit(),
                c if c >= CMD_NOTE_BASE && c - CMD_NOTE_BASE < ids.len() => {
                    self.open_note(ids[c - CMD_NOTE_BASE])
                }
                _ => {}
            }
        }
    }
}

pub fn show_shortcuts(owner: HWND) {
    let text = "FORMATAÇÃO\n\
Ctrl+B  Negrito\n\
Ctrl+I  Itálico\n\
Ctrl+U  Sublinhado\n\
Ctrl+T  ou  Ctrl+Shift+X  Riscado\n\
Ctrl++  /  Ctrl+-  Aumentar / diminuir a letra\n\
Ctrl+Shift+L  ou  Ctrl+Shift+8  Lista com marcas\n\
Ctrl+Shift+7  Lista numerada\n\
Ctrl+Shift+9  Checkbox (clique no ☐ para marcar)\n\
Ctrl+Shift+I  Inserir imagem   ·   Ctrl+V  cola imagens\n\
Win+.  Emojis\n\
\n\
ESTILO EDITOR DE CÓDIGO\n\
Tab / Shift+Tab  Indentar / desindentar (também com várias linhas)\n\
Ctrl+]  /  Ctrl+[  Indentar / desindentar\n\
Enter  Mantém a indentação, continua listas e checkboxes\n\
Alt+↑ / Alt+↓  Mover linha\n\
Shift+Alt+↑ / ↓  Duplicar linha\n\
Ctrl+Shift+K  Apagar linha\n\
Ctrl+L  Selecionar linha\n\
Ctrl+Enter / Ctrl+Shift+Enter  Nova linha abaixo / acima\n\
\n\
ESCRITA RÁPIDA (no início da linha)\n\
\"- \" ou \"* \"  lista  ·  \"1. \"  numerada  ·  \"[] \"  checkbox\n\
/nome  Link para outra nota (↑↓ e Enter para escolher)\n\
\n\
NOTAS\n\
Ctrl+N  Nova nota  ·  Ctrl+W  Fechar  ·  Ctrl+S  Gravar já\n\
F2 ou duplo clique no título  Mudar o nome\n\
Ctrl+Shift+T  Sempre visível (on top)";
    let t = wide(text);
    let c = wide("Atalhos de teclado");
    unsafe {
        MessageBoxW(owner, t.as_ptr(), c.as_ptr(), MB_OK | MB_ICONINFORMATION);
    }
}

// ---------------- Start with Windows ----------------

fn autostart_enabled() -> bool {
    unsafe {
        let mut key: HKEY = null_mut();
        let path = wide(RUN_KEY);
        if RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_READ, &mut key) != ERROR_SUCCESS {
            return false;
        }
        let name = wide(RUN_VALUE);
        let ok = RegQueryValueExW(
            key,
            name.as_ptr(),
            null(),
            null_mut(),
            null_mut(),
            null_mut(),
        ) == ERROR_SUCCESS;
        RegCloseKey(key);
        ok
    }
}

fn set_autostart(on: bool) {
    unsafe {
        let mut key: HKEY = null_mut();
        let path = wide(RUN_KEY);
        if RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_SET_VALUE, &mut key)
            != ERROR_SUCCESS
        {
            return;
        }
        let name = wide(RUN_VALUE);
        if on {
            let exe = std::env::current_exe()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            let cmd = wide(&format!("\"{exe}\" --autostart"));
            RegSetValueExW(
                key,
                name.as_ptr(),
                0,
                REG_SZ,
                cmd.as_ptr() as *const u8,
                (cmd.len() * 2) as u32,
            );
        } else {
            RegDeleteValueW(key, name.as_ptr());
        }
        let old = wide(OLD_RUN_VALUE);
        RegDeleteValueW(key, old.as_ptr());
        RegCloseKey(key);
    }
}

// ---------------- Icon ----------------

/// App icon (resource 1, embedded by build.rs) at the requested size.
fn load_icon(hinst: HINSTANCE, size: i32) -> HICON {
    unsafe {
        let h = LoadImageW(
            hinst,
            #[allow(clippy::manual_dangling_ptr)]
            {
                1usize as *const u16 // MAKEINTRESOURCE(1)
            },
            IMAGE_ICON,
            size,
            size,
            LR_DEFAULTCOLOR,
        );
        if h.is_null() {
            LoadIconW(null_mut(), IDI_APPLICATION)
        } else {
            h as HICON
        }
    }
}

// ---------------- Host window ----------------

unsafe extern "system" fn host_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if APP.is_null() {
        return DefWindowProcW(h, msg, w, l);
    }
    let a = app();
    match msg {
        WM_APP_TRAY => {
            match l as u32 {
                WM_LBUTTONUP => a.show_all_or_new(),
                WM_RBUTTONUP | WM_CONTEXTMENU => a.tray_menu(),
                _ => {}
            }
            0
        }
        WM_APP_SHOW => {
            a.show_all_or_new();
            0
        }
        WM_QUERYENDSESSION => {
            a.save_all();
            1
        }
        WM_ENDSESSION => {
            if w != 0 {
                a.save_all();
            }
            0
        }
        _ if msg == a.taskbar_created && msg != 0 => {
            a.tray(NIM_ADD);
            0
        }
        _ => DefWindowProcW(h, msg, w, l),
    }
}

// ---------------- Startup ----------------

fn log_path() -> std::path::PathBuf {
    let base = std::env::var("APPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| ".".into());
    let dir = base.join("StickyFrog");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("crash.log")
}

fn write_log(line: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path())
    {
        let _ = writeln!(
            f,
            "[{}] v{} {}",
            now_secs(),
            env!("CARGO_PKG_VERSION"),
            line
        );
    }
}

unsafe extern "system" fn on_crash(
    info: *const windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS,
) -> i32 {
    let (code, addr) = if info.is_null() || (*info).ExceptionRecord.is_null() {
        (0, 0)
    } else {
        let r = &*(*info).ExceptionRecord;
        (r.ExceptionCode as u32, r.ExceptionAddress as usize)
    };
    let base = GetModuleHandleW(null()) as usize;
    write_log(&format!(
        "excecao 0x{code:08X} em 0x{addr:X} (exe+0x{:X})",
        addr.wrapping_sub(base)
    ));
    0 // EXCEPTION_CONTINUE_SEARCH
}

/// Logs crashes to %APPDATA%\StickyFrog\crash.log (panics and Windows exceptions).
fn install_crash_log() {
    std::panic::set_hook(Box::new(|p| write_log(&format!("panic: {p}"))));
    unsafe {
        windows_sys::Win32::System::Diagnostics::Debug::SetUnhandledExceptionFilter(Some(on_crash));
    }
}

pub fn run() {
    install_crash_log();
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let autostart = std::env::args().any(|a| a == "--autostart");

        // Single instance: if the app is already running, ask it to show its notes.
        let mname = wide("Local\\StickyFrog.SingleInstance");
        let _mutex = CreateMutexW(null(), 0, mname.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let cls = wide(HOST_CLASS);
            let other = FindWindowW(cls.as_ptr(), null());
            if !other.is_null() {
                AllowSetForegroundWindow(ASFW_ANY);
                PostMessageW(other, WM_APP_SHOW, 0, 0);
            }
            return;
        }

        let dll = wide("msftedit.dll");
        if LoadLibraryW(dll.as_ptr()).is_null() {
            let t = wide("Não foi possível carregar o msftedit.dll (RichEdit).");
            MessageBoxW(null_mut(), t.as_ptr(), null(), MB_ICONERROR);
            return;
        }
        let hinst = GetModuleHandleW(null());
        crate::fonts::install();
        let icon_big = load_icon(hinst, GetSystemMetrics(SM_CXICON).max(32));
        let icon_small = load_icon(hinst, GetSystemMetrics(SM_CXSMICON).max(16));

        let host_cls = wide(HOST_CLASS);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(host_proc),
            hInstance: hinst,
            lpszClassName: host_cls.as_ptr(),
            hIcon: icon_big,
            hIconSm: icon_small,
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wc);
        note::register_class(hinst, icon_big, icon_small);
        crate::popup::register_class(hinst);

        let tb = wide("TaskbarCreated");
        let a = Box::new(App {
            hinst,
            host: null_mut(),
            store: Store::load(),
            notes: Vec::new(),
            popup: Popup::default(),
            fonts: Vec::new(),
            icon_small,
            quitting: false,
            taskbar_created: RegisterWindowMessageW(tb.as_ptr()),
            cf_png: RegisterClipboardFormatW(wide("PNG").as_ptr()),
            cf_rtf: RegisterClipboardFormatW(wide("Rich Text Format").as_ptr()),
        });
        APP = Box::into_raw(a);
        let a = app();
        let title = wide("Sticky Frog");
        a.host = CreateWindowExW(
            0,
            host_cls.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        a.tray(NIM_ADD);

        let open: Vec<u64> = a
            .store
            .index
            .notes
            .iter()
            .filter(|m| m.open)
            .map(|m| m.id)
            .collect();
        for id in &open {
            note::create_window(*id);
        }
        if open.is_empty() && !autostart {
            a.show_all_or_new();
        }

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if pre_translate(&msg) {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Shortcuts handled before TranslateMessage (so Ctrl+I does not also type a Tab, etc.).
fn pre_translate(msg: &MSG) -> bool {
    if msg.message != WM_KEYDOWN && msg.message != WM_SYSKEYDOWN {
        return false;
    }
    let a = app();
    let vk = msg.wParam as u16;
    let Some(n) = a.note_by_hwnd(msg.hwnd) else {
        return false;
    };
    if !n.rename.is_null() && msg.hwnd == n.rename {
        match vk {
            VK_RETURN => {
                n.finish_rename(true);
                true
            }
            VK_ESCAPE => {
                n.finish_rename(false);
                true
            }
            _ => false,
        }
    } else if msg.hwnd == n.edit {
        let id = n.id;
        let edit = n.edit;
        if a.popup.is_open_for(edit) && a.popup.handle_key(vk) {
            return true;
        }
        match a.note(id) {
            Some(n) => n.handle_key(vk),
            None => false,
        }
    } else {
        false
    }
}

/// Resolves a clicked link: the id of the note to open, or a URL.
pub fn resolve_link(edit: HWND, cp_min: i32, cp_max: i32) -> Option<Result<u64, String>> {
    let inner = rich::range(edit, cp_min, cp_max);
    if let Some(id) = crate::editor::parse_note_url(&inner, false) {
        return Some(Ok(id));
    }
    let before = rich::range(edit, (cp_min - 400).max(0), cp_min);
    if let Some(id) = crate::editor::parse_note_url(&before, true) {
        return Some(Ok(id));
    }
    let visible = String::from_utf16_lossy(&inner)
        .trim()
        .trim_start_matches('/')
        .to_string();
    let lower = visible.to_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("www.")
        || lower.starts_with("mailto:")
        || (lower.contains('@') && !lower.contains(' '))
    {
        return Some(Err(visible));
    }
    app().store.find_by_slug(&visible).map(Ok)
}

pub fn open_url(url: &str) {
    let lower = url.to_lowercase();
    let full = if lower.starts_with("www.") {
        format!("https://{url}")
    } else if lower.contains('@') && !lower.contains("://") && !lower.starts_with("mailto:") {
        format!("mailto:{url}")
    } else {
        url.to_string()
    };
    let op = wide("open");
    let u = wide(&full);
    unsafe {
        ShellExecuteW(
            null_mut(),
            op.as_ptr(),
            u.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Sends Win+. to open the Windows emoji panel.
pub fn open_emoji_panel() {
    unsafe {
        let key = |vk: u16, up: bool| {
            let mut i: INPUT = std::mem::zeroed();
            i.r#type = INPUT_KEYBOARD;
            i.Anonymous.ki.wVk = vk;
            i.Anonymous.ki.dwFlags = if up { KEYEVENTF_KEYUP } else { 0 };
            i
        };
        let inputs = [
            key(VK_LWIN, false),
            key(VK_OEM_PERIOD, false),
            key(VK_OEM_PERIOD, true),
            key(VK_LWIN, true),
        ];
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}
