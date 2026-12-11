//! Autocomplete popup for links between notes, opened by typing "/".
//! It never takes focus from the editor: Up, Down, Enter, Tab and Esc are forwarded from
//! the message loop and all other typing keeps going to the RichEdit.
use crate::app::app;
use crate::editor;
use crate::rich;
use crate::store::slugify;
use crate::util::*;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASS: &str = "StickyFrog.Popup";
const ROW: i32 = 26;
const MAX_ROWS: usize = 7;

#[derive(Clone)]
pub enum Item {
    Note(u64, String),
    Create(String),
}

pub struct Popup {
    pub hwnd: HWND,
    pub edit: HWND,
    pub note_id: u64,
    pub slash_cp: i32,
    pub active: bool,
    items: Vec<Item>,
    sel: usize,
    top: usize,
}

impl Default for Popup {
    fn default() -> Self {
        Popup {
            hwnd: null_mut(),
            edit: null_mut(),
            note_id: 0,
            slash_cp: 0,
            active: false,
            items: Vec::new(),
            sel: 0,
            top: 0,
        }
    }
}

pub fn register_class(hinst: HINSTANCE) {
    let cls = wide(CLASS);
    unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(proc_),
            hInstance: hinst,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: cls.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wc);
    }
}

impl Popup {
    pub fn is_open_for(&self, edit: HWND) -> bool {
        self.active && self.edit == edit
    }

    pub fn open(&mut self, note_id: u64, edit: HWND, slash_cp: i32) {
        self.close();
        self.active = true;
        self.edit = edit;
        self.note_id = note_id;
        self.slash_cp = slash_cp;
        self.refilter("");
    }

    pub fn close(&mut self) {
        self.active = false;
        self.items.clear();
        if !self.hwnd.is_null() {
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        }
    }

    /// Called after every character typed in the editor while the popup is active.
    pub fn after_typing(&mut self) {
        if !self.active {
            return;
        }
        let (a, b) = rich::get_sel(self.edit);
        if a != b || a <= self.slash_cp {
            self.close();
            return;
        }
        let t = rich::range(self.edit, self.slash_cp, a);
        if t.first() != Some(&('/' as u16))
            || t[1..]
                .iter()
                .any(|&c| c == editor::CR || c == editor::SP || c == editor::TAB)
            || t.len() > 61
        {
            self.close();
            return;
        }
        let q = String::from_utf16_lossy(&t[1..]);
        self.refilter(&q);
    }

    fn refilter(&mut self, q: &str) {
        let a = app();
        let ql = q.to_lowercase();
        let qs = slugify(q);
        let mut list: Vec<(u64, String)> = a
            .store
            .index
            .notes
            .iter()
            .filter(|n| {
                n.id != self.note_id
                    && (ql.is_empty()
                        || n.slug.contains(&ql)
                        || (!qs.is_empty() && n.slug.contains(&qs)))
            })
            .map(|n| (n.id, n.slug.clone()))
            .collect();
        list.sort_by(|x, y| {
            let px = !x.1.starts_with(&qs);
            let py = !y.1.starts_with(&qs);
            px.cmp(&py).then_with(|| x.1.cmp(&y.1))
        });
        list.truncate(50);
        self.items = list.into_iter().map(|(id, s)| Item::Note(id, s)).collect();
        if !qs.is_empty() && a.store.find_by_slug(&qs).is_none() {
            self.items.push(Item::Create(qs));
        }
        self.sel = 0;
        self.top = 0;
        self.show();
    }

    fn show(&mut self) {
        if self.items.is_empty() {
            if !self.hwnd.is_null() {
                unsafe { ShowWindow(self.hwnd, SW_HIDE) };
            }
            return;
        }
        unsafe {
            let dpi = dpi_of(self.edit);
            if self.hwnd.is_null() {
                let cls = wide(CLASS);
                self.hwnd = CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                    cls.as_ptr(),
                    null(),
                    WS_POPUP | WS_BORDER,
                    0,
                    0,
                    10,
                    10,
                    null_mut(),
                    null_mut(),
                    app().hinst,
                    null(),
                );
            }
            let rows = self.items.len().min(MAX_ROWS) as i32;
            let w = px(240, dpi);
            let h = rows * px(ROW, dpi) + 2;
            let mut p = rich::pos_from_char(self.edit, self.slash_cp);
            ClientToScreen(self.edit, &mut p);
            let line_h = px(22, dpi);
            let mut x = p.x;
            let mut y = p.y + line_h;
            let mon = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(mon, &mut mi) != 0 {
                let wa = mi.rcWork;
                if y + h > wa.bottom {
                    y = p.y - h - 2;
                }
                if x + w > wa.right {
                    x = wa.right - w;
                }
                x = x.max(wa.left);
            }
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            InvalidateRect(self.hwnd, null(), 0);
        }
    }

    /// Navigation keys while the popup is open. Returns true if it consumed the key.
    pub fn handle_key(&mut self, vk: u16) -> bool {
        if self.items.is_empty() {
            if vk == VK_ESCAPE {
                self.close();
                return true;
            }
            return false;
        }
        match vk {
            VK_DOWN => {
                self.sel = (self.sel + 1) % self.items.len();
                self.scroll_into_view();
                true
            }
            VK_UP => {
                self.sel = (self.sel + self.items.len() - 1) % self.items.len();
                self.scroll_into_view();
                true
            }
            VK_RETURN | VK_TAB => {
                self.accept(self.sel);
                true
            }
            VK_ESCAPE => {
                self.close();
                true
            }
            VK_LEFT | VK_RIGHT | VK_HOME | VK_END | VK_PRIOR | VK_NEXT => {
                self.close();
                false
            }
            _ => false,
        }
    }

    fn scroll_into_view(&mut self) {
        if self.sel < self.top {
            self.top = self.sel;
        } else if self.sel >= self.top + MAX_ROWS {
            self.top = self.sel + 1 - MAX_ROWS;
        }
        unsafe { InvalidateRect(self.hwnd, null(), 0) };
    }

    fn accept(&mut self, i: usize) {
        let Some(item) = self.items.get(i).cloned() else {
            return;
        };
        let edit = self.edit;
        let slash = self.slash_cp;
        self.close();
        let a = app();
        let (id, slug) = match item {
            Item::Note(id, s) => (id, s),
            Item::Create(s) => {
                let (x, y, w, h) = a
                    .note(self.note_id)
                    .map(|n| {
                        let mut r = rect(0, 0, 0, 0);
                        unsafe { GetWindowRect(n.hwnd, &mut r) };
                        (r.left + 30, r.top + 30, r.right - r.left, r.bottom - r.top)
                    })
                    .unwrap_or((100, 100, 300, 320));
                let id = a.store.create(Some(&s), x, y, w, h);
                let slug = a.store.meta(id).map(|m| m.slug.clone()).unwrap_or(s);
                (id, slug)
            }
        };
        let (caret, _) = rich::get_sel(edit);
        rich::set_sel(edit, slash, caret.max(slash + 1));
        let (link, text) = crate::note::link_colors(self.note_id);
        editor::insert_note_link(edit, id, &slug, link, text);
        unsafe { SetFocus(edit) };
    }

    fn paint(&self, h: HWND) {
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(h, &mut ps);
            let mut rc = rect(0, 0, 0, 0);
            GetClientRect(h, &mut rc);
            let dpi = dpi_of(h);
            let row = px(ROW, dpi);
            let bg = CreateSolidBrush(rgb(255, 255, 255));
            FillRect(hdc, &rc, bg);
            DeleteObject(bg);
            let font = app().fonts(dpi).ui;
            let old = SelectObject(hdc, font);
            SetBkMode(hdc, TRANSPARENT as i32);
            for (k, item) in self.items.iter().enumerate().skip(self.top).take(MAX_ROWS) {
                let y = (k - self.top) as i32 * row;
                let r = rect(0, y, rc.right, y + row);
                if k == self.sel {
                    let b = CreateSolidBrush(rgb(0xDD, 0xEB, 0xFA));
                    FillRect(hdc, &r, b);
                    DeleteObject(b);
                }
                let (label, color) = match item {
                    Item::Note(_, s) => (s.clone(), rgb(0x20, 0x20, 0x20)),
                    Item::Create(s) => (format!("+ Create note \"{s}\""), rgb(0x1A, 0x5F, 0xB4)),
                };
                SetTextColor(hdc, color);
                let mut tr = rect(px(10, dpi), y, rc.right - px(8, dpi), y + row);
                let mut t = u16s(&label);
                DrawTextW(
                    hdc,
                    t.as_mut_ptr(),
                    t.len() as i32,
                    &mut tr,
                    DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
                );
            }
            SelectObject(hdc, old);
            EndPaint(h, &ps);
        }
    }
}

unsafe extern "system" fn proc_(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_PAINT => {
            app().popup.paint(h);
            0
        }
        WM_LBUTTONDOWN => {
            let p = &mut app().popup;
            let row = px(ROW, dpi_of(h)).max(1);
            let i = p.top + (y_lparam(l) / row).max(0) as usize;
            if i < p.items.len() {
                p.accept(i);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let p = &mut app().popup;
            let delta = hiword(w) as u16 as i16;
            if delta < 0 && p.top + MAX_ROWS < p.items.len() {
                p.top += 1;
            } else if delta > 0 && p.top > 0 {
                p.top -= 1;
            }
            InvalidateRect(h, null(), 0);
            0
        }
        _ => DefWindowProcW(h, msg, w, l),
    }
}
