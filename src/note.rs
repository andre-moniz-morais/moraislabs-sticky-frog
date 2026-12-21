//! A note window: custom title bar, RichEdit editor, formatting toolbar,
//! menus, colours, always-on-top, renaming and autosave.
use crate::app::{self, app, CMD_NEW, CMD_NOTE_BASE, CMD_SHORTCUTS};
use crate::editor;
use crate::rich::*;
use crate::util::*;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::System::Ole::{CF_DIB, CF_UNICODETEXT};
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, MEASUREITEMSTRUCT, NMHDR, ODS_SELECTED, ODT_MENU, WM_MOUSELEAVE,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASS: &str = "StickyFrog.Note";
const TIMER_SAVE: usize = 1;
const SAVE_DELAY_MS: u32 = 700;
const ID_EDIT: usize = 100;
const ID_RENAME: usize = 101;
const EM_PASTESPECIAL: u32 = 1088;
const EM_EMPTYUNDOBUFFER: u32 = 0x00CD;
const WM_APP_OPEN_NOTE: u32 = WM_APP + 20;

/// Current name of a note (used to update link text).
fn slug_of(id: u64) -> Option<String> {
    app().store.meta(id).map(|m| m.slug.clone())
}

const CMD_RENAME: usize = 10;
const CMD_PIN: usize = 11;
const CMD_DELETE: usize = 12;
const CMD_COLOR_BASE: usize = 100;

// ---------------- Colours ----------------

pub struct Theme {
    pub name: &'static str,
    pub bg: COLORREF,
    pub bar: COLORREF,
    pub text: COLORREF,
    pub dark: bool,
}

/// Indices are stored in notes.json: new colours always go at the end.
pub const THEMES: [Theme; 11] = [
    Theme {
        name: "Yellow",
        bg: rgb(0xFF, 0xF7, 0xD1),
        bar: rgb(0xFF, 0xEB, 0x99),
        text: rgb(0x20, 0x20, 0x20),
        dark: false,
    },
    Theme {
        name: "Green",
        bg: rgb(0xE4, 0xF9, 0xE0),
        bar: rgb(0xC5, 0xEF, 0xBC),
        text: rgb(0x20, 0x20, 0x20),
        dark: false,
    },
    Theme {
        name: "Pink",
        bg: rgb(0xFF, 0xE4, 0xF1),
        bar: rgb(0xFF, 0xC8, 0xE2),
        text: rgb(0x20, 0x20, 0x20),
        dark: false,
    },
    Theme {
        name: "Purple",
        bg: rgb(0xF2, 0xE6, 0xFF),
        bar: rgb(0xE0, 0xCA, 0xFF),
        text: rgb(0x20, 0x20, 0x20),
        dark: false,
    },
    Theme {
        name: "Blue",
        bg: rgb(0xE2, 0xF1, 0xFF),
        bar: rgb(0xC6, 0xE4, 0xFF),
        text: rgb(0x20, 0x20, 0x20),
        dark: false,
    },
    Theme {
        name: "Gray",
        bg: rgb(0xF3, 0xF2, 0xF1),
        bar: rgb(0xDF, 0xDE, 0xDC),
        text: rgb(0x20, 0x20, 0x20),
        dark: false,
    },
    Theme {
        name: "Charcoal",
        bg: rgb(0x3A, 0x3A, 0x3A),
        bar: rgb(0x2A, 0x2A, 0x2A),
        text: rgb(0xF2, 0xF2, 0xF2),
        dark: true,
    },
    Theme {
        name: "Orange",
        bg: rgb(0xFF, 0xE9, 0xD6),
        bar: rgb(0xFF, 0xD0, 0xA8),
        text: rgb(0x20, 0x20, 0x20),
        dark: false,
    },
    Theme {
        name: "Teal",
        bg: rgb(0xDD, 0xF6, 0xF3),
        bar: rgb(0xB5, 0xEA, 0xE3),
        text: rgb(0x20, 0x20, 0x20),
        dark: false,
    },
    Theme {
        name: "Sand",
        bg: rgb(0xF6, 0xEF, 0xDF),
        bar: rgb(0xE8, 0xDC, 0xBE),
        text: rgb(0x20, 0x20, 0x20),
        dark: false,
    },
    Theme {
        name: "Midnight",
        bg: rgb(0x24, 0x30, 0x49),
        bar: rgb(0x18, 0x21, 0x3A),
        text: rgb(0xEE, 0xF2, 0xFF),
        dark: true,
    },
];

/// Order in which the colours appear in the menu.
const MENU_ORDER: [usize; 11] = [0, 7, 2, 1, 8, 4, 3, 9, 5, 6, 10];

fn theme(i: usize) -> &'static Theme {
    &THEMES[i.min(THEMES.len() - 1)]
}

impl Theme {
    /// Colour of links between notes.
    pub fn link(&self) -> COLORREF {
        if self.dark {
            rgb(0x8C, 0xC8, 0xFF)
        } else {
            rgb(0x1A, 0x5F, 0xB4)
        }
    }
}

/// (link colour, text colour) of a note.
pub fn link_colors(note_id: u64) -> (COLORREF, COLORREF) {
    let t = theme(app().store.meta(note_id).map(|m| m.color).unwrap_or(0));
    (t.link(), t.text)
}

// ---------------- Buttons ----------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Btn {
    New,
    Pin,
    Color,
    Menu,
    Close,
    Bold,
    Italic,
    Under,
    Strike,
    Bullets,
    Numbers,
    Check,
    Image,
    Emoji,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub struct Fmt {
    bold: bool,
    italic: bool,
    under: bool,
    strike: bool,
    bullets: bool,
    numbers: bool,
}

pub struct NoteWin {
    pub id: u64,
    pub hwnd: HWND,
    pub edit: HWND,
    pub rename: HWND,
    old_proc: WNDPROC,
    hover: Option<Btn>,
    pressed: Option<Btn>,
    tracking: bool,
    active: bool,
    dirty: bool,
    deleting: bool,
    fmt: Fmt,
    bar_brush: HBRUSH,
    /// Cached text (to detect links on hover), invalidated on every change.
    text_cache: Option<Vec<u16>>,
    /// Click position, if the click started on a link.
    link_down: Option<(i32, i32)>,
}

pub fn register_class(hinst: HINSTANCE, big: HICON, small: HICON) {
    let cls = wide(CLASS);
    unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(note_proc),
            hInstance: hinst,
            hIcon: big,
            hIconSm: small,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: cls.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wc);
    }
}

/// Creates the window of an existing note (metadata already in the index).
pub fn create_window(id: u64) {
    let a = app();
    let Some(meta) = a.store.meta(id).cloned() else {
        return;
    };
    let mut nb = Box::new(NoteWin {
        id,
        hwnd: null_mut(),
        edit: null_mut(),
        rename: null_mut(),
        old_proc: None,
        hover: None,
        pressed: None,
        tracking: false,
        active: false,
        dirty: false,
        deleting: false,
        fmt: Fmt::default(),
        bar_brush: null_mut(),
        text_cache: None,
        link_down: None,
    });
    let np: *mut NoteWin = &mut *nb;
    a.notes.push(nb);

    unsafe {
        // Make sure the note is visible on a monitor (e.g. after unplugging a screen).
        let (mut x, mut y, mut w, mut h) = (meta.x, meta.y, meta.w, meta.h);
        if w < 120 || h < 100 {
            w = 300;
            h = 320;
        }
        let r = rect(x, y, x + w, y + h);
        if MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_null() {
            x = 120;
            y = 120;
        }
        let cls = wide(CLASS);
        let title = wide(&meta.slug);
        // Each note is a top-level window with no owner, so activating one brings only
        // that note to the front. (Notes owned by the shared host window were moved in the
        // z-order as a group.) WS_EX_TOOLWINDOW keeps them off the taskbar, as before.
        let ex = WS_EX_TOOLWINDOW | if meta.topmost { WS_EX_TOPMOST } else { 0 };
        let hwnd = CreateWindowExW(
            ex,
            cls.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_THICKFRAME | WS_CLIPCHILDREN,
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            a.hinst,
            np as *const c_void,
        );
        if hwnd.is_null() {
            a.notes.retain(|n| n.id != id);
            return;
        }
        ShowWindow(hwnd, SW_SHOWNORMAL);
        bring_to_front(hwnd);
    }
}

/// Puts the window above the other notes (always-on-top notes stay above everything).
pub fn bring_to_front(hwnd: HWND) {
    unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOP,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
    }
}

struct Metrics {
    title_h: i32,
    tb_h: i32,
    btn: i32,
    tbtn: i32,
}

fn metrics(dpi: u32) -> Metrics {
    Metrics {
        title_h: px(32, dpi),
        tb_h: px(38, dpi),
        btn: px(34, dpi),
        tbtn: px(30, dpi),
    }
}

impl NoteWin {
    fn dpi(&self) -> u32 {
        dpi_of(self.hwnd)
    }

    fn theme(&self) -> &'static Theme {
        theme(app().store.meta(self.id).map(|m| m.color).unwrap_or(0))
    }

    fn slug(&self) -> String {
        app()
            .store
            .meta(self.id)
            .map(|m| m.slug.clone())
            .unwrap_or_default()
    }

    fn topmost(&self) -> bool {
        app()
            .store
            .meta(self.id)
            .map(|m| m.topmost)
            .unwrap_or(false)
    }

    fn client(&self) -> RECT {
        let mut r = rect(0, 0, 0, 0);
        unsafe { GetClientRect(self.hwnd, &mut r) };
        r
    }

    fn title_rect(&self) -> RECT {
        let m = metrics(self.dpi());
        let c = self.client();
        rect(m.btn, 0, c.right - 4 * m.btn, m.title_h)
    }

    /// Positions of every visible button (title bar always; toolbar only when focused).
    fn buttons(&self) -> Vec<(Btn, RECT)> {
        let dpi = self.dpi();
        let m = metrics(dpi);
        let c = self.client();
        let mut v = vec![(Btn::New, rect(0, 0, m.btn, m.title_h))];
        for (i, b) in [Btn::Close, Btn::Menu, Btn::Color, Btn::Pin]
            .iter()
            .enumerate()
        {
            let r = c.right - (i as i32 + 1) * m.btn;
            v.push((*b, rect(r, 0, r + m.btn, m.title_h)));
        }
        if self.active {
            let y = c.bottom - m.tb_h + (m.tb_h - m.tbtn) / 2;
            let mut x = px(6, dpi);
            let groups: [&[Btn]; 3] = [
                &[Btn::Bold, Btn::Italic, Btn::Under, Btn::Strike],
                &[Btn::Bullets, Btn::Numbers, Btn::Check],
                &[Btn::Image, Btn::Emoji],
            ];
            for g in groups {
                for b in g {
                    if x + m.tbtn <= c.right {
                        v.push((*b, rect(x, y, x + m.tbtn, y + m.tbtn)));
                    }
                    x += m.tbtn + px(1, dpi);
                }
                x += px(8, dpi);
            }
        }
        v
    }

    fn hit(&self, x: i32, y: i32) -> Option<Btn> {
        self.buttons()
            .into_iter()
            .find(|(_, r)| in_rect(r, x, y))
            .map(|(b, _)| b)
    }

    fn layout(&self) {
        if self.edit.is_null() {
            return;
        }
        let dpi = self.dpi();
        let m = metrics(dpi);
        let c = self.client();
        let top = m.title_h + px(2, dpi);
        let bottom = if self.active {
            c.bottom - m.tb_h
        } else {
            c.bottom - px(8, dpi)
        };
        let left = px(10, dpi);
        let right = c.right - px(6, dpi);
        unsafe {
            MoveWindow(
                self.edit,
                left,
                top,
                (right - left).max(10),
                (bottom - top).max(10),
                1,
            );
            if !self.rename.is_null() {
                let r = self.title_rect();
                let ih = px(24, dpi);
                MoveWindow(
                    self.rename,
                    r.left,
                    (m.title_h - ih) / 2,
                    r.right - r.left,
                    ih,
                    1,
                );
            }
            InvalidateRect(self.hwnd, null(), 0);
        }
    }

    // ---------- Creation ----------

    fn on_create(&mut self) -> bool {
        let a = app();
        let d2d = a.store.index.d2d;
        let style = WS_CHILD
            | WS_VISIBLE
            | WS_VSCROLL
            | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN | ES_NOHIDESEL) as u32;
        let classes: &[&str] = if d2d {
            &["RICHEDITD2D", "RICHEDIT50W"]
        } else {
            &["RICHEDIT50W"]
        };
        unsafe {
            for cls in classes {
                let c = wide(cls);
                let e = CreateWindowExW(
                    0,
                    c.as_ptr(),
                    null(),
                    style,
                    0,
                    0,
                    10,
                    10,
                    self.hwnd,
                    ID_EDIT as HMENU,
                    a.hinst,
                    null(),
                );
                if e.is_null() {
                    continue;
                }
                if *cls != "RICHEDIT50W" && send(e, EM_GETTEXTMODE, 0, 0) & TM_RICHTEXT == 0 {
                    DestroyWindow(e);
                    continue;
                }
                self.edit = e;
                break;
            }
            if self.edit.is_null() {
                return false;
            }
            let e = self.edit;
            // Real size before loading the text (needed to measure list item indents).
            self.layout();
            send(e, EM_EXLIMITTEXT, 0, 0x7FFF_FFFE);
            send(e, EM_SETUNDOLIMIT, 200, 0);
            send(
                e,
                EM_SETTYPOGRAPHYOPTIONS,
                TO_ADVANCEDTYPOGRAPHY,
                TO_ADVANCEDTYPOGRAPHY as isize,
            );
            send(
                e,
                EM_AUTOURLDETECT,
                AURL_ENABLEURL | AURL_ENABLEEMAILADDR,
                0,
            );
            send(
                e,
                EM_SETEDITSTYLEEX,
                SES_EX_HANDLEFRIENDLYURL,
                SES_EX_HANDLEFRIENDLYURL as isize,
            );

            let t = self.theme();
            send(e, EM_SETBKGNDCOLOR, 0, t.bg as isize);
            self.bar_brush = CreateSolidBrush(t.bar);

            match a.store.load_content(self.id) {
                Some(rtf) => {
                    stream_in(e, &rtf, SF_RTF);
                    // Note text always uses Montserrat (sizes, colours and styles are kept).
                    let face = editor::face_cf(crate::fonts::TEXT_FONT);
                    set_cf(e, SCF_ALL, &face);
                    set_cf(e, SCF_DEFAULT, &face);
                    editor::style_all_markers(e);
                    editor::refresh_links(e, t.link(), &slug_of);
                    send(e, EM_EMPTYUNDOBUFFER, 0, 0);
                }
                None => {
                    let mut cf = editor::face_cf(crate::fonts::TEXT_FONT);
                    cf.dwMask |= CFM_SIZE | CFM_COLOR;
                    cf.yHeight = 210; // 10.5 pt
                    cf.crTextColor = t.text;
                    set_cf(e, SCF_ALL, &cf);
                    set_cf(e, SCF_DEFAULT, &cf);
                }
            }
            send(
                e,
                EM_SETEVENTMASK,
                0,
                (ENM_CHANGE | ENM_SELCHANGE | ENM_LINK) as isize,
            );
            set_sel(e, 0, 0);

            let prev = SetWindowLongPtrW(e, GWLP_WNDPROC, edit_proc as *const () as isize);
            self.old_proc = std::mem::transmute::<isize, WNDPROC>(prev);

            let pref: i32 = DWMWCP_ROUND;
            DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                &pref as *const i32 as *const c_void,
                4,
            );
        }
        self.dirty = false;
        self.refresh_fmt();
        true
    }

    // ---------- Saving ----------

    pub fn save_now(&mut self) {
        unsafe { KillTimer(self.hwnd, TIMER_SAVE) };
        if !self.dirty || self.edit.is_null() || self.deleting {
            return;
        }
        let rtf = stream_out(self.edit, SF_RTF);
        let a = app();
        a.store.save_content(self.id, &rtf);
        a.store.save_index();
        self.dirty = false;
    }

    fn mark_dirty(&mut self) {
        self.dirty = true;
        unsafe { SetTimer(self.hwnd, TIMER_SAVE, SAVE_DELAY_MS, None) };
    }

    pub fn store_geometry(&self) {
        unsafe {
            if IsIconic(self.hwnd) != 0 || IsZoomed(self.hwnd) != 0 {
                return;
            }
            let mut r = rect(0, 0, 0, 0);
            GetWindowRect(self.hwnd, &mut r);
            if let Some(m) = app().store.meta_mut(self.id) {
                m.x = r.left;
                m.y = r.top;
                m.w = r.right - r.left;
                m.h = r.bottom - r.top;
            }
        }
    }

    // ---------- Formatting / toolbar state ----------

    fn refresh_fmt(&mut self) {
        let e = self.edit;
        let cf = get_cf(e, SCF_SELECTION);
        let on = |m: u32| (cf.dwMask & m) != 0 && (cf.dwEffects & m) != 0;
        let pf = get_pf(e);
        let (caret, _) = get_sel(e);
        let t = self.text_cache.get_or_insert_with(|| text(e));
        let ps = editor::para_start(t, caret.max(0) as usize);
        let has_bullet = editor::bullet_at(t, ps).is_some();
        let f = Fmt {
            bold: on(CFM_BOLD),
            italic: on(CFM_ITALIC),
            under: on(CFM_UNDERLINE),
            strike: on(CFM_STRIKEOUT),
            bullets: has_bullet,
            numbers: pf.wNumbering != 0 && pf.wNumbering != PFN_BULLET,
        };
        if f != self.fmt {
            self.fmt = f;
            unsafe { InvalidateRect(self.hwnd, null(), 0) };
        }
    }

    fn btn_on(&self, b: Btn) -> bool {
        match b {
            Btn::Bold => self.fmt.bold,
            Btn::Italic => self.fmt.italic,
            Btn::Under => self.fmt.under,
            Btn::Strike => self.fmt.strike,
            Btn::Bullets => self.fmt.bullets,
            Btn::Numbers => self.fmt.numbers,
            Btn::Pin => self.topmost(),
            _ => false,
        }
    }

    fn click(&mut self, b: Btn) {
        let e = self.edit;
        match b {
            Btn::New => app().new_note(self.hwnd),
            Btn::Pin => self.toggle_topmost(),
            Btn::Color => self.color_menu(),
            Btn::Menu => {
                let id = self.id;
                self.main_menu();
                // Only give focus back here if this note is still the active window
                // (the menu may have created/opened another note, which must stay in front).
                if let Some(n) = app().note(id) {
                    unsafe {
                        if GetForegroundWindow() == n.hwnd {
                            SetFocus(n.edit);
                        }
                    }
                }
            }
            Btn::Close => unsafe {
                PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
            },
            Btn::Bold => toggle_effect(e, CFM_BOLD),
            Btn::Italic => toggle_effect(e, CFM_ITALIC),
            Btn::Under => toggle_effect(e, CFM_UNDERLINE),
            Btn::Strike => toggle_effect(e, CFM_STRIKEOUT),
            Btn::Bullets => editor::toggle_bullets(e),
            Btn::Numbers => editor::toggle_numbers(e),
            Btn::Check => editor::toggle_checkbox(e),
            Btn::Image => self.insert_image_dialog(),
            Btn::Emoji => unsafe {
                SetFocus(e);
                app::open_emoji_panel();
            },
        }
        // The menu may have deleted this note: do not touch `self` again in that case.
        if !matches!(b, Btn::Close | Btn::Emoji | Btn::Menu | Btn::New) && !self.edit.is_null() {
            unsafe { SetFocus(self.edit) };
            self.text_cache = None;
            self.refresh_fmt();
        }
    }

    fn toggle_topmost(&mut self) {
        let a = app();
        let on = !self.topmost();
        if let Some(m) = a.store.meta_mut(self.id) {
            m.topmost = on;
        }
        a.store.save_index();
        unsafe {
            SetWindowPos(
                self.hwnd,
                if on { HWND_TOPMOST } else { HWND_NOTOPMOST },
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            InvalidateRect(self.hwnd, null(), 0);
        }
    }

    fn set_color(&mut self, i: usize) {
        let a = app();
        let old_dark = self.theme().dark;
        if let Some(m) = a.store.meta_mut(self.id) {
            m.color = i.min(THEMES.len() - 1);
        }
        a.store.save_index();
        let t = self.theme();
        unsafe {
            send(self.edit, EM_SETBKGNDCOLOR, 0, t.bg as isize);
            if !self.bar_brush.is_null() {
                DeleteObject(self.bar_brush);
            }
            self.bar_brush = CreateSolidBrush(t.bar);
            if old_dark != t.dark {
                let mut cf = CHARFORMAT2W::new();
                cf.dwMask = CFM_COLOR;
                cf.crTextColor = t.text;
                set_cf(self.edit, SCF_ALL, &cf);
                set_cf(self.edit, SCF_DEFAULT, &cf);
                editor::refresh_links(self.edit, t.link(), &slug_of);
                self.mark_dirty();
            }
            InvalidateRect(self.hwnd, null(), 1);
            InvalidateRect(self.edit, null(), 1);
        }
    }

    // ---------- Menus ----------

    fn menu_point(&self, b: Btn) -> POINT {
        let r = self
            .buttons()
            .into_iter()
            .find(|(x, _)| *x == b)
            .map(|(_, r)| r)
            .unwrap_or(rect(0, 0, 0, 0));
        let mut p = POINT {
            x: r.left,
            y: r.bottom,
        };
        unsafe { ClientToScreen(self.hwnd, &mut p) };
        p
    }

    fn colors_submenu(&self) -> HMENU {
        unsafe {
            let m = CreatePopupMenu();
            for i in MENU_ORDER {
                AppendMenuW(m, MF_OWNERDRAW, CMD_COLOR_BASE + i, i as *const u16);
            }
            m
        }
    }

    fn color_menu(&mut self) {
        let p = self.menu_point(Btn::Color);
        unsafe {
            let m = self.colors_submenu();
            let cmd = TrackPopupMenu(m, TPM_RETURNCMD, p.x, p.y, 0, self.hwnd, null()) as usize;
            DestroyMenu(m);
            if (CMD_COLOR_BASE..CMD_COLOR_BASE + THEMES.len()).contains(&cmd) {
                self.set_color(cmd - CMD_COLOR_BASE);
            }
        }
    }

    fn main_menu(&mut self) {
        let p = self.menu_point(Btn::Menu);
        let a = app();
        unsafe {
            let m = CreatePopupMenu();
            let add = |id: usize, s: &str, flags: u32| {
                let w = wide(s);
                AppendMenuW(m, MF_STRING | flags, id, w.as_ptr());
            };
            add(CMD_NEW, "New note\tCtrl+N", 0);
            add(CMD_RENAME, "Rename…\tF2", 0);
            add(
                CMD_PIN,
                "Always on top\tCtrl+Shift+T",
                if self.topmost() { MF_CHECKED } else { 0 },
            );
            let colors = self.colors_submenu();
            let l = wide("Color");
            AppendMenuW(m, MF_POPUP, colors as usize, l.as_ptr());
            let (notes, ids) = a.notes_submenu();
            let l2 = wide("Open note");
            AppendMenuW(m, MF_POPUP, notes as usize, l2.as_ptr());
            AppendMenuW(m, MF_SEPARATOR, 0, null());
            add(CMD_SHORTCUTS, "Keyboard shortcuts", 0);
            AppendMenuW(m, MF_SEPARATOR, 0, null());
            add(CMD_DELETE, "Delete note…", 0);
            let cmd = TrackPopupMenu(m, TPM_RETURNCMD, p.x, p.y, 0, self.hwnd, null()) as usize;
            DestroyMenu(m);
            match cmd {
                CMD_NEW => a.new_note(self.hwnd),
                CMD_RENAME => self.start_rename(),
                CMD_PIN => self.toggle_topmost(),
                CMD_SHORTCUTS => app::show_shortcuts(self.hwnd),
                CMD_DELETE => {
                    delete_note(self.id);
                }
                c if (CMD_COLOR_BASE..CMD_COLOR_BASE + THEMES.len()).contains(&c) => {
                    self.set_color(c - CMD_COLOR_BASE)
                }
                c if c >= CMD_NOTE_BASE && c - CMD_NOTE_BASE < ids.len() => {
                    a.open_note(ids[c - CMD_NOTE_BASE])
                }
                _ => {}
            }
        }
    }

    // ---------- Renaming ----------

    pub fn start_rename(&mut self) {
        if !self.rename.is_null() {
            return;
        }
        let dpi = self.dpi();
        let r = self.title_rect();
        let m = metrics(dpi);
        let ih = px(24, dpi);
        unsafe {
            let cls = wide("EDIT");
            let txt = wide(&self.slug());
            self.rename = CreateWindowExW(
                0,
                cls.as_ptr(),
                txt.as_ptr(),
                WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
                r.left,
                (m.title_h - ih) / 2,
                r.right - r.left,
                ih,
                self.hwnd,
                ID_RENAME as HMENU,
                app().hinst,
                null(),
            );
            let f = app().fonts(dpi).title;
            SendMessageW(self.rename, WM_SETFONT, f as usize, 1);
            SendMessageW(self.rename, EM_SETSEL, 0, -1);
            SetFocus(self.rename);
            InvalidateRect(self.hwnd, null(), 0);
        }
    }

    pub fn finish_rename(&mut self, commit: bool) {
        let h = std::mem::replace(&mut self.rename, null_mut());
        if h.is_null() {
            return;
        }
        unsafe {
            let len = GetWindowTextLengthW(h);
            let mut buf = vec![0u16; len as usize + 1];
            let n = GetWindowTextW(h, buf.as_mut_ptr(), len + 1);
            buf.truncate(n.max(0) as usize);
            DestroyWindow(h);
            if commit {
                let name = String::from_utf16_lossy(&buf);
                if let Some(slug) = app().store.rename(self.id, &name) {
                    let t = wide(&slug);
                    SetWindowTextW(self.hwnd, t.as_ptr());
                    refresh_links_everywhere();
                }
            }
            InvalidateRect(self.hwnd, null(), 0);
            SetFocus(self.edit);
        }
    }

    // ---------- Images ----------

    fn image_max_width(&self) -> u32 {
        let mut r = rect(0, 0, 0, 0);
        unsafe { GetClientRect(self.edit, &mut r) };
        let logical = (r.right - r.left) * 96 / self.dpi() as i32;
        (logical - 28).max(60) as u32
    }

    fn insert_image_bytes(&mut self, data: &[u8], dims: Option<(u32, u32)>) {
        let dims = dims.or_else(|| {
            imagesize::blob_size(data)
                .ok()
                .map(|s| (s.width as u32, s.height as u32))
        });
        let ok = match dims {
            Some((w, h)) => editor::insert_image(self.edit, data, w, h, self.image_max_width()),
            None => false,
        };
        if !ok {
            let t = wide("Could not insert the image (supported formats: PNG, JPEG, GIF, BMP; requires Windows 8 or later).");
            let c = wide("Image");
            unsafe { MessageBoxW(self.hwnd, t.as_ptr(), c.as_ptr(), MB_OK | MB_ICONWARNING) };
        }
    }

    fn insert_image_dialog(&mut self) {
        let mut file = vec![0u16; 1024];
        let filter: Vec<u16> = u16s("Images\0*.png;*.jpg;*.jpeg;*.gif;*.bmp\0All files\0*.*\0\0");
        let title = wide("Insert image");
        unsafe {
            let mut ofn: OPENFILENAMEW = std::mem::zeroed();
            ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
            ofn.hwndOwner = self.hwnd;
            ofn.lpstrFilter = filter.as_ptr();
            ofn.lpstrFile = file.as_mut_ptr();
            ofn.nMaxFile = file.len() as u32;
            ofn.lpstrTitle = title.as_ptr();
            ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_EXPLORER;
            if GetOpenFileNameW(&mut ofn) == 0 {
                return;
            }
        }
        let end = file.iter().position(|&c| c == 0).unwrap_or(file.len());
        let path = String::from_utf16_lossy(&file[..end]);
        if let Ok(data) = std::fs::read(&path) {
            unsafe { SetFocus(self.edit) };
            self.insert_image_bytes(&data, None);
        }
    }

    /// Ctrl+V: if the clipboard only holds an image, insert it. Otherwise a normal paste.
    fn paste(&mut self) -> bool {
        let a = app();
        unsafe {
            if IsClipboardFormatAvailable(CF_UNICODETEXT as u32) != 0
                || IsClipboardFormatAvailable(a.cf_rtf) != 0
            {
                let e = self.edit;
                send(e, EM_STOPGROUPTYPING, 0, 0);
                let (s0, _) = get_sel(e);
                SendMessageW(e, WM_PASTE, 0, 0);
                let (s1, _) = get_sel(e);
                if s1 > s0 {
                    editor::set_face_range(e, s0 as usize, s1 as usize, crate::fonts::TEXT_FONT);
                    let t = text(e);
                    let mut ps = editor::para_start(&t, s0 as usize);
                    while ps < s1 as usize {
                        if let Some((mi, _)) = editor::marker_at(&t, ps) {
                            editor::style_marker(e, mi);
                        }
                        ps = editor::para_end(&t, ps) + 1;
                    }
                }
                return true;
            }
            let has_png = IsClipboardFormatAvailable(a.cf_png) != 0;
            let has_dib = IsClipboardFormatAvailable(CF_DIB as u32) != 0;
            if !has_png && !has_dib {
                return false;
            }
            if OpenClipboard(self.hwnd) == 0 {
                return false;
            }
            let grab = |fmt: u32| -> Option<Vec<u8>> {
                let hmem = GetClipboardData(fmt);
                if hmem.is_null() {
                    return None;
                }
                let p = GlobalLock(hmem as _) as *const u8;
                if p.is_null() {
                    return None;
                }
                let v = std::slice::from_raw_parts(p, GlobalSize(hmem as _)).to_vec();
                GlobalUnlock(hmem as _);
                Some(v)
            };
            type Img = (Vec<u8>, Option<(u32, u32)>);
            let mut img: Option<Img> = None;
            if has_png {
                img = grab(a.cf_png).map(|v| (v, None));
            }
            if img.is_none() && has_dib {
                img = grab(CF_DIB as u32)
                    .and_then(|d| editor::dib_to_bmp(&d))
                    .map(|(b, w, h)| (b, Some((w, h))));
            }
            CloseClipboard();
            match img {
                Some((data, dims)) => {
                    self.insert_image_bytes(&data, dims);
                    true
                }
                None => false,
            }
        }
    }

    fn edit_context_menu(&mut self, mut x: i32, mut y: i32) {
        let e = self.edit;
        let (a, b) = get_sel(e);
        unsafe {
            if x == -1 && y == -1 {
                // Opened from the keyboard (Shift+F10 / menu key): show it at the caret.
                let mut p = pos_from_char(e, a);
                ClientToScreen(e, &mut p);
                x = p.x;
                y = p.y + px(20, self.dpi());
            }
            let m = CreatePopupMenu();
            let add = |id: usize, s: &str, enabled: bool| {
                let w = wide(s);
                AppendMenuW(
                    m,
                    MF_STRING | if enabled { 0 } else { MF_GRAYED },
                    id,
                    w.as_ptr(),
                );
            };
            let sel = a != b;
            add(1, "Cut\tCtrl+X", sel);
            add(2, "Copy\tCtrl+C", sel);
            add(3, "Paste\tCtrl+V", true);
            add(4, "Paste as plain text\tCtrl+Shift+V", true);
            AppendMenuW(m, MF_SEPARATOR, 0, null());
            add(5, "Insert image…\tCtrl+Shift+I", true);
            add(6, "Checkbox\tCtrl+Shift+9", true);
            add(8, "Bigger text\tCtrl++", true);
            add(9, "Smaller text\tCtrl+-", true);
            AppendMenuW(m, MF_SEPARATOR, 0, null());
            add(7, "Select all\tCtrl+A", true);
            let cmd = TrackPopupMenu(
                m,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                x,
                y,
                0,
                self.hwnd,
                null(),
            ) as usize;
            DestroyMenu(m);
            match cmd {
                1 => {
                    SendMessageW(e, WM_CUT, 0, 0);
                }
                2 => {
                    SendMessageW(e, WM_COPY, 0, 0);
                }
                3 => {
                    if !self.paste() {
                        SendMessageW(e, WM_PASTE, 0, 0);
                    }
                }
                4 => {
                    send(e, EM_PASTESPECIAL, CF_UNICODETEXT as usize, 0);
                }
                5 => self.insert_image_dialog(),
                6 => editor::toggle_checkbox(e),
                7 => set_sel(e, 0, -1),
                8 => editor::change_font_size(e, 1),
                9 => editor::change_font_size(e, -1),
                _ => {}
            }
            self.refresh_fmt();
        }
    }

    // ---------- Links ----------

    /// Link to another note under the point (editor client coordinates).
    fn link_under(&mut self, x: i32, y: i32) -> Option<u64> {
        let e = self.edit;
        let line_h = px(40, self.dpi());
        let t = self.text_cache.get_or_insert_with(|| text(e));
        editor::link_at(e, t, x, y, line_h)
    }

    fn open_link_target(&self, id: u64) {
        if app().store.meta(id).is_some() {
            app().open_note(id);
        } else {
            let t = wide("The note this link points to no longer exists.");
            let c = wide("Link");
            unsafe {
                MessageBoxW(
                    self.hwnd,
                    t.as_ptr(),
                    c.as_ptr(),
                    MB_OK | MB_ICONINFORMATION,
                )
            };
        }
    }

    fn on_link(&mut self, link: &ENLINK) -> LRESULT {
        match link.msg {
            WM_LBUTTONDOWN => 1,
            WM_LBUTTONUP => {
                match app::resolve_link(self.edit, link.chrg.cpMin, link.chrg.cpMax) {
                    Some(Ok(id)) => self.open_link_target(id),
                    Some(Err(url)) => app::open_url(&url),
                    _ => {
                        let t = wide("The note this link points to no longer exists.");
                        let c = wide("Link");
                        unsafe {
                            MessageBoxW(
                                self.hwnd,
                                t.as_ptr(),
                                c.as_ptr(),
                                MB_OK | MB_ICONINFORMATION,
                            )
                        };
                    }
                }
                1
            }
            _ => 0,
        }
    }

    // ---------- Keyboard ----------

    /// Shortcuts (called from the message loop, before TranslateMessage).
    pub fn handle_key(&mut self, vk: u16) -> bool {
        let ctrl = key_down(VK_CONTROL);
        let shift = key_down(VK_SHIFT);
        let alt = key_down(VK_MENU);
        let e = self.edit;
        let handled = if ctrl && !alt {
            match (vk, shift) {
                (0x42, false) => toggle_effect(e, CFM_BOLD),      // B
                (0x49, false) => toggle_effect(e, CFM_ITALIC),    // I
                (0x55, false) => toggle_effect(e, CFM_UNDERLINE), // U
                (0x54, false) | (0x58, true) => toggle_effect(e, CFM_STRIKEOUT), // T, Shift+X
                (0x54, true) => self.toggle_topmost(),            // Shift+T
                (0x4C, true) | (0x38, true) => editor::toggle_bullets(e), // Shift+L, Shift+8
                (0x37, true) => editor::toggle_numbers(e),        // Shift+7
                (0x39, true) => editor::toggle_checkbox(e),       // Shift+9
                (0x49, true) => self.insert_image_dialog(),       // Shift+I
                (0x4B, true) => editor::delete_lines(e),          // Shift+K
                (0x4C, false) => editor::select_lines(e),         // L
                (0x4E, false) => app().new_note(self.hwnd),       // N
                (0x57, false) => unsafe {
                    PostMessageW(self.hwnd, WM_CLOSE, 0, 0); // W
                },
                (0x53, false) => {
                    self.dirty = true; // S
                    self.save_now();
                }
                (0x56, false) => return self.paste(), // V
                (0x56, true) => {
                    send(e, EM_PASTESPECIAL, CF_UNICODETEXT as usize, 0); // paste as plain text
                }
                (VK_OEM_6, false) => editor::tab(e, false), // ]
                (VK_OEM_4, false) => editor::tab(e, true),  // [
                (VK_RETURN, s) => editor::new_line(e, s),
                (VK_OEM_PLUS, _) | (VK_ADD, _) => editor::change_font_size(e, 1),
                (VK_OEM_MINUS, _) | (VK_SUBTRACT, _) => editor::change_font_size(e, -1),
                _ => return false,
            }
            true
        } else if alt && !ctrl {
            match vk {
                VK_UP if shift => editor::duplicate_lines(e, false),
                VK_DOWN if shift => editor::duplicate_lines(e, true),
                VK_UP => editor::move_lines(e, true),
                VK_DOWN => editor::move_lines(e, false),
                _ => return false,
            }
            true
        } else if !ctrl && !alt {
            match vk {
                VK_TAB => {
                    editor::tab(e, shift);
                    true
                }
                VK_RETURN if !shift => editor::enter(e),
                VK_BACK if !shift => editor::backspace(e),
                VK_INSERT if shift => return self.paste(),
                VK_F2 => {
                    self.start_rename();
                    true
                }
                _ => false,
            }
        } else {
            false
        };
        if handled {
            send(e, EM_SCROLLCARET, 0, 0);
            self.text_cache = None;
            self.refresh_fmt();
        }
        handled
    }

    // ---------- Painting ----------

    fn paint(&self) {
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc0 = BeginPaint(self.hwnd, &mut ps);
            let c = self.client();
            let (w, h) = (c.right.max(1), c.bottom.max(1));
            let hdc = CreateCompatibleDC(hdc0);
            let bmp = CreateCompatibleBitmap(hdc0, w, h);
            let old_bmp = SelectObject(hdc, bmp);

            let dpi = self.dpi();
            let m = metrics(dpi);
            let t = self.theme();
            let fill = |r: &RECT, col: COLORREF| {
                let b = CreateSolidBrush(col);
                FillRect(hdc, r, b);
                DeleteObject(b);
            };
            fill(&c, t.bg);
            fill(&rect(0, 0, w, m.title_h), t.bar);
            if self.active {
                fill(&rect(0, h - m.tb_h, w, h), t.bar);
            }
            SetBkMode(hdc, TRANSPARENT as i32);

            let a = app();
            let fonts = a.fonts(dpi);
            let (f_title, f_icons, f_b, f_i, f_u, f_s, f_txt) = (
                fonts.title,
                fonts.icons,
                fonts.tb_bold,
                fonts.tb_italic,
                fonts.tb_under,
                fonts.tb_strike,
                fonts.tb_text,
            );
            let draw = |font: HFONT, s: &str, r: &RECT, col: COLORREF, flags: DRAW_TEXT_FORMAT| {
                let old = SelectObject(hdc, font);
                SetTextColor(hdc, col);
                let mut r2 = *r;
                let mut txt = u16s(s);
                DrawTextW(
                    hdc,
                    txt.as_mut_ptr(),
                    txt.len() as i32,
                    &mut r2,
                    flags | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
                );
                SelectObject(hdc, old);
            };

            // Title
            if self.rename.is_null() {
                let mut r = self.title_rect();
                r.left += px(4, dpi);
                let col = if t.dark {
                    shade(t.text, 0.85)
                } else {
                    shade(t.text, 1.9)
                };
                draw(f_title, &self.slug(), &r, col, DT_LEFT | DT_END_ELLIPSIS);
            }

            // Buttons
            for (b, r) in self.buttons() {
                let hot = self.hover == Some(b);
                let on = self.btn_on(b);
                if hot || on {
                    let f = if t.dark {
                        if on {
                            1.9
                        } else {
                            1.45
                        }
                    } else if on {
                        0.82
                    } else {
                        0.9
                    };
                    let rr = px(4, dpi);
                    let rgn = CreateRoundRectRgn(r.left + 1, r.top + 1, r.right, r.bottom, rr, rr);
                    let br = CreateSolidBrush(shade(t.bar, f));
                    FillRgn(hdc, rgn, br);
                    DeleteObject(br);
                    DeleteObject(rgn);
                }
                let col = if b == Btn::Close && hot {
                    rgb(0xC4, 0x2B, 0x1C)
                } else {
                    t.text
                };
                let center = DT_CENTER;
                match b {
                    Btn::New => draw(f_icons, "\u{E710}", &r, col, center),
                    Btn::Pin => draw(
                        f_icons,
                        if self.topmost() {
                            "\u{E840}"
                        } else {
                            "\u{E718}"
                        },
                        &r,
                        col,
                        center,
                    ),
                    Btn::Color => draw(f_icons, "\u{E790}", &r, col, center),
                    Btn::Menu => draw(f_icons, "\u{E712}", &r, col, center),
                    Btn::Close => draw(f_icons, "\u{E8BB}", &r, col, center),
                    Btn::Bold => draw(f_b, "B", &r, col, center),
                    Btn::Italic => draw(f_i, "I", &r, col, center),
                    Btn::Under => draw(f_u, "U", &r, col, center),
                    Btn::Strike => draw(f_s, "S", &r, col, center),
                    Btn::Bullets => draw(f_icons, "\u{E8FD}", &r, col, center),
                    Btn::Numbers => draw(f_txt, "1.", &r, col, center),
                    Btn::Check => draw(f_icons, "\u{E73A}", &r, col, center),
                    Btn::Image => draw(f_icons, "\u{E8B9}", &r, col, center),
                    Btn::Emoji => draw(f_icons, "\u{E76E}", &r, col, center),
                }
            }

            BitBlt(hdc0, 0, 0, w, h, hdc, 0, 0, SRCCOPY);
            SelectObject(hdc, old_bmp);
            DeleteObject(bmp);
            DeleteDC(hdc);
            EndPaint(self.hwnd, &ps);
        }
    }

    fn nc_hit(&self, sx: i32, sy: i32) -> LRESULT {
        let dpi = self.dpi();
        let mut wr = rect(0, 0, 0, 0);
        unsafe { GetWindowRect(self.hwnd, &mut wr) };
        let b = px(6, dpi);
        let (l, t, r, bt) = (
            sx < wr.left + b,
            sy < wr.top + b,
            sx >= wr.right - b,
            sy >= wr.bottom - b,
        );
        let code = match (l, t, r, bt) {
            (true, true, _, _) => HTTOPLEFT,
            (_, true, true, _) => HTTOPRIGHT,
            (true, _, _, true) => HTBOTTOMLEFT,
            (_, _, true, true) => HTBOTTOMRIGHT,
            (true, _, _, _) => HTLEFT,
            (_, _, true, _) => HTRIGHT,
            (_, true, _, _) => HTTOP,
            (_, _, _, true) => HTBOTTOM,
            _ => {
                let (cx, cy) = (sx - wr.left, sy - wr.top);
                if cy < metrics(dpi).title_h && self.hit(cx, cy).is_none() {
                    HTCAPTION
                } else {
                    HTCLIENT
                }
            }
        };
        code as LRESULT
    }
}

/// Updates the visible name of links in every open note (after a rename).
pub fn refresh_links_everywhere() {
    let ids: Vec<u64> = app().notes.iter().map(|n| n.id).collect();
    for id in ids {
        if let Some(n) = app().note(id) {
            let (link, _) = link_colors(id);
            if editor::refresh_links(n.edit, link, &slug_of) {
                n.text_cache = None;
            }
        }
    }
}

/// Deletes a note (after confirmation).
pub fn delete_note(id: u64) {
    let a = app();
    let Some(n) = a.note(id) else { return };
    let hwnd = n.hwnd;
    let slug = a.store.meta(id).map(|m| m.slug.clone()).unwrap_or_default();
    let t = wide(&format!(
        "Delete the note \"{slug}\"?\n\nThis cannot be undone."
    ));
    let c = wide("Delete note");
    unsafe {
        if MessageBoxW(
            hwnd,
            t.as_ptr(),
            c.as_ptr(),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        ) != IDYES
        {
            return;
        }
        if let Some(n) = a.note(id) {
            n.deleting = true;
        }
        a.popup.close();
        DestroyWindow(hwnd);
    }
    a.store.delete(id);
}

// ---------------- Window procedures ----------------

unsafe extern "system" fn note_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(l as *const CREATESTRUCTW);
        let np = cs.lpCreateParams as *mut NoteWin;
        (*np).hwnd = h;
        SetWindowLongPtrW(h, GWLP_USERDATA, np as isize);
        return DefWindowProcW(h, msg, w, l);
    }
    let np = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut NoteWin;
    if np.is_null() {
        return DefWindowProcW(h, msg, w, l);
    }
    let n = &mut *np;
    match msg {
        WM_CREATE => {
            if n.on_create() {
                n.layout();
                0
            } else {
                -1
            }
        }
        WM_NCCALCSIZE if w != 0 => 0,
        WM_NCACTIVATE => DefWindowProcW(h, msg, w, -1),
        WM_NCHITTEST => n.nc_hit(x_lparam(l), y_lparam(l)),
        WM_NCLBUTTONDBLCLK if w == HTCAPTION as usize => {
            n.start_rename();
            0
        }
        WM_GETMINMAXINFO => {
            let mmi = &mut *(l as *mut MINMAXINFO);
            let dpi = dpi_of(h);
            mmi.ptMinTrackSize = POINT {
                x: px(210, dpi),
                y: px(150, dpi),
            };
            0
        }
        WM_SIZE => {
            n.layout();
            0
        }
        WM_ACTIVATE => {
            let active = loword(w) != WA_INACTIVE;
            if n.active != active {
                n.active = active;
                n.layout();
            }
            if active {
                if n.rename.is_null() {
                    SetFocus(n.edit);
                }
            } else if app().popup.is_open_for(n.edit) {
                app().popup.close();
            }
            0
        }
        WM_SETFOCUS => {
            if n.rename.is_null() {
                SetFocus(n.edit);
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            n.paint();
            0
        }
        WM_MOUSEMOVE => {
            let hot = n.hit(x_lparam(l), y_lparam(l));
            if hot != n.hover {
                n.hover = hot;
                InvalidateRect(h, null(), 0);
            }
            if !n.tracking {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tme);
                n.tracking = true;
            }
            0
        }
        WM_MOUSELEAVE => {
            n.tracking = false;
            if n.hover.take().is_some() {
                InvalidateRect(h, null(), 0);
            }
            0
        }
        WM_LBUTTONDOWN => {
            n.pressed = n.hit(x_lparam(l), y_lparam(l));
            0
        }
        WM_LBUTTONUP => {
            let b = n.hit(x_lparam(l), y_lparam(l));
            if let Some(btn) = b.filter(|x| Some(*x) == n.pressed.take()) {
                n.click(btn);
            }
            0
        }
        WM_COMMAND => {
            let code = hiword(w);
            let src = l as HWND;
            if src == n.edit && code == EN_CHANGE {
                n.text_cache = None;
                n.mark_dirty();
            } else if !n.rename.is_null() && src == n.rename && code == EN_KILLFOCUS {
                n.finish_rename(true);
            }
            0
        }
        WM_NOTIFY => {
            let nm = &*(l as *const NMHDR);
            if nm.hwndFrom == n.edit {
                match nm.code {
                    EN_SELCHANGE => {
                        n.text_cache = None;
                        n.refresh_fmt();
                    }
                    EN_LINK => return n.on_link(&*(l as *const ENLINK)),
                    _ => {}
                }
            }
            0
        }
        WM_CTLCOLOREDIT if l as HWND == n.rename => {
            let t = n.theme();
            let hdc = w as HDC;
            SetBkColor(hdc, t.bar);
            SetTextColor(hdc, t.text);
            n.bar_brush as LRESULT
        }
        WM_MEASUREITEM => {
            let mi = &mut *(l as *mut MEASUREITEMSTRUCT);
            if mi.CtlType == ODT_MENU {
                let dpi = dpi_of(h);
                mi.itemWidth = px(150, dpi) as u32;
                mi.itemHeight = px(30, dpi) as u32;
                return 1;
            }
            DefWindowProcW(h, msg, w, l)
        }
        WM_DRAWITEM => {
            let di = &*(l as *const DRAWITEMSTRUCT);
            if di.CtlType == ODT_MENU {
                draw_color_item(n, di);
                return 1;
            }
            DefWindowProcW(h, msg, w, l)
        }
        WM_APP_OPEN_NOTE => {
            n.open_link_target(w as u64);
            0
        }
        WM_TIMER if w == TIMER_SAVE => {
            n.save_now();
            0
        }
        WM_EXITSIZEMOVE => {
            n.store_geometry();
            app().store.save_index();
            0
        }
        WM_DPICHANGED => {
            let r = &*(l as *const RECT);
            SetWindowPos(
                h,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            n.layout();
            0
        }
        WM_CLOSE => {
            DestroyWindow(h);
            0
        }
        WM_DESTROY => {
            let a = app();
            if a.popup.is_open_for(n.edit) {
                a.popup.close();
            }
            if !n.deleting {
                n.save_now();
                n.store_geometry();
                if !a.quitting {
                    if let Some(m) = a.store.meta_mut(n.id) {
                        m.open = false;
                    }
                }
                a.store.save_index();
            }
            if !n.bar_brush.is_null() {
                DeleteObject(n.bar_brush);
                n.bar_brush = null_mut();
            }
            0
        }
        WM_NCDESTROY => {
            let r = DefWindowProcW(h, msg, w, l);
            SetWindowLongPtrW(h, GWLP_USERDATA, 0);
            let id = n.id;
            app().notes.retain(|b| b.id != id);
            r
        }
        _ => DefWindowProcW(h, msg, w, l),
    }
}

fn draw_color_item(n: &NoteWin, di: &DRAWITEMSTRUCT) {
    let i = di.itemData.min(THEMES.len() - 1);
    let t = &THEMES[i];
    let current = app().store.meta(n.id).map(|m| m.color).unwrap_or(0) == i;
    let dpi = dpi_of(n.hwnd);
    unsafe {
        let hdc = di.hDC;
        let r = di.rcItem;
        let sel = di.itemState & ODS_SELECTED != 0;
        let bg = CreateSolidBrush(if sel {
            rgb(0xE5, 0xE5, 0xE5)
        } else {
            GetSysColor(COLOR_MENU)
        });
        FillRect(hdc, &r, bg);
        DeleteObject(bg);
        let d = px(18, dpi);
        let cx = r.left + px(12, dpi);
        let cy = (r.top + r.bottom - d) / 2;
        let br = CreateSolidBrush(t.bar);
        let pen = CreatePen(
            PS_SOLID,
            1,
            if current {
                rgb(0x40, 0x40, 0x40)
            } else {
                rgb(0xA0, 0xA0, 0xA0)
            },
        );
        let ob = SelectObject(hdc, br);
        let op = SelectObject(hdc, pen);
        Ellipse(hdc, cx, cy, cx + d, cy + d);
        SelectObject(hdc, ob);
        SelectObject(hdc, op);
        DeleteObject(br);
        DeleteObject(pen);
        let fonts = app().fonts(dpi);
        let f = if current { fonts.title } else { fonts.ui };
        let of = SelectObject(hdc, f);
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, GetSysColor(COLOR_MENUTEXT));
        let mut tr = rect(cx + d + px(10, dpi), r.top, r.right, r.bottom);
        let mut s = u16s(t.name);
        DrawTextW(
            hdc,
            s.as_mut_ptr(),
            s.len() as i32,
            &mut tr,
            DT_SINGLELINE | DT_VCENTER | DT_LEFT,
        );
        SelectObject(hdc, of);
    }
}

/// RichEdit subclass: clickable checkboxes and links, link popup, autoformat.
unsafe extern "system" fn edit_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // We do not use the RichEdit's GWLP_USERDATA: look up the note that owns this editor.
    let np: *mut NoteWin = match app().notes.iter_mut().find(|n| n.edit == h) {
        Some(n) => &mut **n,
        None => return DefWindowProcW(h, msg, w, l),
    };
    let old = (*np).old_proc;
    match msg {
        WM_LBUTTONDOWN => {
            let a = app();
            if a.popup.is_open_for(h) {
                a.popup.close();
            }
            if key_down(VK_SHIFT) || key_down(VK_CONTROL) {
                return CallWindowProcW(old, h, msg, w, l);
            }
            if editor::click_checkbox(h, x_lparam(l), y_lparam(l)) {
                SetFocus(h);
                (*np).refresh_fmt();
                return 0;
            }
            let (x, y) = (x_lparam(l), y_lparam(l));
            (*np).link_down = (*np).link_under(x, y).map(|_| (x, y));
            CallWindowProcW(old, h, msg, w, l)
        }
        WM_LBUTTONUP => {
            let r = CallWindowProcW(old, h, msg, w, l);
            let (x, y) = (x_lparam(l), y_lparam(l));
            if let Some((dx, dy)) = (*np).link_down.take() {
                let (a, b) = get_sel(h);
                if (x - dx).abs() < 5 && (y - dy).abs() < 5 && a == b {
                    if let Some(id) = (*np).link_under(x, y) {
                        // Open it after RichEdit has finished handling the click.
                        PostMessageW((*np).hwnd, WM_APP_OPEN_NOTE, id as usize, 0);
                    }
                }
            }
            r
        }
        WM_SETCURSOR if loword(l as usize) == HTCLIENT => {
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            ScreenToClient(h, &mut p);
            if (*np).link_under(p.x, p.y).is_some() {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                return 1;
            }
            CallWindowProcW(old, h, msg, w, l)
        }
        WM_CONTEXTMENU => {
            (*np).edit_context_menu(x_lparam(l), y_lparam(l));
            0
        }
        WM_KILLFOCUS => {
            let a = app();
            if a.popup.is_open_for(h) {
                a.popup.close();
            }
            CallWindowProcW(old, h, msg, w, l)
        }
        WM_CHAR => {
            let r = CallWindowProcW(old, h, msg, w, l);
            let ch = w as u16;
            let a = app();
            if ch == '/' as u16 {
                let (c, c2) = get_sel(h);
                if c == c2 && c >= 1 {
                    let prev = if c >= 2 {
                        range(h, c - 2, c - 1).first().copied()
                    } else {
                        None
                    };
                    if range(h, c - 1, c).first() == Some(&('/' as u16))
                        && editor::slash_trigger_ok(prev)
                    {
                        a.popup.open((*np).id, h, c - 1);
                        return r;
                    }
                }
            }
            if a.popup.is_open_for(h) {
                a.popup.after_typing();
            } else if ch == editor::SP {
                editor::autoformat_after_space(h);
            }
            r
        }
        _ => CallWindowProcW(old, h, msg, w, l),
    }
}
