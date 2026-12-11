//! Minimal bindings for the RichEdit control (msftedit.dll) plus helpers.
//! windows-sys does not ship the RichEdit module, so structs and constants
//! are defined here (64-bit layout: x86_64 / aarch64).
#![allow(
    non_snake_case,
    non_camel_case_types,
    dead_code,
    clippy::upper_case_acronyms
)]

use std::ffi::c_void;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows_sys::Win32::UI::Controls::NMHDR;
use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;

// ---------- Messages ----------
pub const EM_GETSEL: u32 = 0x00B0;
pub const EM_SETSEL: u32 = 0x00B1;
pub const EM_SCROLLCARET: u32 = 0x00B7;
pub const EM_REPLACESEL: u32 = 0x00C2;
pub const EM_UNDO: u32 = 0x00C7;
pub const EM_POSFROMCHAR: u32 = 0x00D6;
pub const EM_CHARFROMPOS: u32 = 0x00D7;
pub const EM_EXGETSEL: u32 = 1076;
pub const EM_EXLIMITTEXT: u32 = 1077;
pub const EM_EXLINEFROMCHAR: u32 = 1078;
pub const EM_EXSETSEL: u32 = 1079;
pub const EM_GETCHARFORMAT: u32 = 1082;
pub const EM_GETPARAFORMAT: u32 = 1085;
pub const EM_HIDESELECTION: u32 = 1087;
pub const EM_SETBKGNDCOLOR: u32 = 1091;
pub const EM_SETCHARFORMAT: u32 = 1092;
pub const EM_SETEVENTMASK: u32 = 1093;
pub const EM_SETPARAFORMAT: u32 = 1095;
pub const EM_STREAMIN: u32 = 1097;
pub const EM_STREAMOUT: u32 = 1098;
pub const EM_GETTEXTRANGE: u32 = 1099;
pub const EM_SETUNDOLIMIT: u32 = 1106;
pub const EM_STOPGROUPTYPING: u32 = 1112;
pub const EM_SETTEXTMODE: u32 = 1113;
pub const EM_GETTEXTMODE: u32 = 1114;
pub const EM_AUTOURLDETECT: u32 = 1115;
pub const EM_GETTEXTEX: u32 = 1118;
pub const EM_GETTEXTLENGTHEX: u32 = 1119;
pub const EM_SETTEXTEX: u32 = 1121;
pub const EM_SETTYPOGRAPHYOPTIONS: u32 = 1226;
pub const EM_SETEDITSTYLE: u32 = 1228;
pub const EM_SETEDITSTYLEEX: u32 = 1299;
pub const EM_INSERTIMAGE: u32 = 1338;

// ---------- Notifications ----------
pub const EN_SELCHANGE: u32 = 0x0702;
pub const EN_LINK: u32 = 0x070B;
pub const ENM_CHANGE: u32 = 0x0000_0001;
pub const ENM_SELCHANGE: u32 = 0x0008_0000;
pub const ENM_LINK: u32 = 0x0400_0000;

pub const AURL_ENABLEURL: usize = 1;
pub const AURL_ENABLEEMAILADDR: usize = 2;
pub const SES_EX_HANDLEFRIENDLYURL: usize = 0x100;
pub const TO_ADVANCEDTYPOGRAPHY: usize = 1;
pub const TM_RICHTEXT: isize = 2;

// ---------- Character formatting ----------
pub const CFM_BOLD: u32 = 0x1;
pub const CFM_ITALIC: u32 = 0x2;
pub const CFM_UNDERLINE: u32 = 0x4;
pub const CFM_STRIKEOUT: u32 = 0x8;
pub const CFM_LINK: u32 = 0x20;
pub const CFM_HIDDEN: u32 = 0x100;
pub const CFM_CHARSET: u32 = 0x0800_0000;
pub const CFM_FACE: u32 = 0x2000_0000;
pub const CFM_COLOR: u32 = 0x4000_0000;
pub const CFM_SIZE: u32 = 0x8000_0000;
pub const CFE_AUTOCOLOR: u32 = 0x4000_0000;

pub const SCF_DEFAULT: usize = 0;
pub const SCF_SELECTION: usize = 1;
pub const SCF_ALL: usize = 4;

// ---------- Paragraph formatting ----------
pub const PFM_STARTINDENT: u32 = 0x1;
pub const PFM_OFFSET: u32 = 0x4;
pub const PFM_NUMBERING: u32 = 0x20;
pub const PFM_NUMBERINGSTYLE: u32 = 0x2000;
pub const PFM_NUMBERINGTAB: u32 = 0x4000;
pub const PFM_NUMBERINGSTART: u32 = 0x8000;
pub const PFM_OFFSETINDENT: u32 = 0x8000_0000;
pub const PFN_BULLET: u16 = 1;
pub const PFN_ARABIC: u16 = 2;
pub const PFNS_PERIOD: u16 = 0x200;

// ---------- Text / streams ----------
pub const GT_DEFAULT: u32 = 0;
pub const GTL_PRECISE: u32 = 2;
pub const GTL_NUMCHARS: u32 = 8;
pub const ST_KEEPUNDO: u32 = 1;
pub const ST_SELECTION: u32 = 2;
pub const SF_TEXT: usize = 1;
pub const SF_RTF: usize = 2;
pub const SF_UNICODE: usize = 0x10;
pub const SFF_SELECTION: usize = 0x8000;
pub const CP_UNICODE: u32 = 1200;
pub const TA_BASELINE: i32 = 24;

// ---------- Structs ----------
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct CHARRANGE {
    pub cpMin: i32,
    pub cpMax: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CHARFORMAT2W {
    pub cbSize: u32,
    pub dwMask: u32,
    pub dwEffects: u32,
    pub yHeight: i32,
    pub yOffset: i32,
    pub crTextColor: u32,
    pub bCharSet: u8,
    pub bPitchAndFamily: u8,
    pub szFaceName: [u16; 32],
    pub wWeight: u16,
    pub sSpacing: i16,
    pub crBackColor: u32,
    pub lcid: u32,
    pub dwReserved: u32,
    pub sStyle: i16,
    pub wKerning: u16,
    pub bUnderlineType: u8,
    pub bAnimation: u8,
    pub bRevAuthor: u8,
    pub bUnderlineColor: u8,
}

impl CHARFORMAT2W {
    pub fn new() -> Self {
        // SAFETY: POD struct; all-zero is a valid value.
        let mut cf: Self = unsafe { std::mem::zeroed() };
        cf.cbSize = std::mem::size_of::<Self>() as u32;
        cf
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PARAFORMAT2 {
    pub cbSize: u32,
    pub dwMask: u32,
    pub wNumbering: u16,
    pub wEffects: u16,
    pub dxStartIndent: i32,
    pub dxRightIndent: i32,
    pub dxOffset: i32,
    pub wAlignment: u16,
    pub cTabCount: i16,
    pub rgxTabs: [i32; 32],
    pub dySpaceBefore: i32,
    pub dySpaceAfter: i32,
    pub dyLineSpacing: i32,
    pub sStyle: i16,
    pub bLineSpacingRule: u8,
    pub bOutlineLevel: u8,
    pub wShadingWeight: u16,
    pub wShadingStyle: u16,
    pub wNumberingStart: u16,
    pub wNumberingStyle: u16,
    pub wNumberingTab: u16,
    pub wBorderSpace: u16,
    pub wBorderWidth: u16,
    pub wBorders: u16,
}

impl PARAFORMAT2 {
    pub fn new() -> Self {
        let mut pf: Self = unsafe { std::mem::zeroed() };
        pf.cbSize = std::mem::size_of::<Self>() as u32;
        pf
    }
}

// richedit.h uses #pragma pack(4), on 64-bit too.
#[repr(C, packed(4))]
pub struct TEXTRANGEW {
    pub chrg: CHARRANGE,
    pub lpstrText: *mut u16,
}

// richedit.h uses #pragma pack(4), on 64-bit too.
#[repr(C, packed(4))]
pub struct GETTEXTEX {
    pub cb: u32,
    pub flags: u32,
    pub codepage: u32,
    pub lpDefaultChar: *const u8,
    pub lpUsedDefChar: *mut i32,
}

#[repr(C)]
pub struct GETTEXTLENGTHEX {
    pub flags: u32,
    pub codepage: u32,
}

#[repr(C)]
pub struct SETTEXTEX {
    pub flags: u32,
    pub codepage: u32,
}

pub type EditStreamCallback = unsafe extern "system" fn(usize, *mut u8, i32, *mut i32) -> u32;

// richedit.h uses #pragma pack(4), on 64-bit too.
#[repr(C, packed(4))]
pub struct EDITSTREAM {
    pub dwCookie: usize,
    pub dwError: u32,
    pub pfnCallback: Option<EditStreamCallback>,
}

// richedit.h uses #pragma pack(4), on 64-bit too.
#[repr(C, packed(4))]
pub struct ENLINK {
    pub nmhdr: NMHDR,
    pub msg: u32,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub chrg: CHARRANGE,
}

// richedit.h uses #pragma pack(4), on 64-bit too.
#[repr(C, packed(4))]
pub struct RICHEDIT_IMAGE_PARAMETERS {
    pub xWidth: i32,
    pub yHeight: i32,
    pub Ascent: i32,
    pub Type: i32,
    pub pwszAlternateText: *const u16,
    pub pIStream: *mut c_void,
}

// Layout checks (must match richedit.h on 64-bit).
const _: () = assert!(std::mem::size_of::<CHARFORMAT2W>() == 116);
const _: () = assert!(std::mem::size_of::<PARAFORMAT2>() == 188);
#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(std::mem::size_of::<EDITSTREAM>() == 20);
    assert!(std::mem::offset_of!(EDITSTREAM, pfnCallback) == 12);
    assert!(std::mem::size_of::<GETTEXTEX>() == 28);
    assert!(std::mem::size_of::<TEXTRANGEW>() == 16);
    assert!(std::mem::size_of::<ENLINK>() == 52);
    assert!(std::mem::offset_of!(ENLINK, chrg) == 44);
    assert!(std::mem::size_of::<RICHEDIT_IMAGE_PARAMETERS>() == 32);
};

// ---------- Helpers ----------

#[inline]
pub fn send(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe { SendMessageW(h, msg, w, l) }
}

pub fn get_sel(h: HWND) -> (i32, i32) {
    let mut cr = CHARRANGE::default();
    send(h, EM_EXGETSEL, 0, &mut cr as *mut _ as isize);
    (cr.cpMin, cr.cpMax)
}

pub fn set_sel(h: HWND, a: i32, b: i32) {
    let cr = CHARRANGE { cpMin: a, cpMax: b };
    send(h, EM_EXSETSEL, 0, &cr as *const _ as isize);
}

pub fn text_len(h: HWND) -> i32 {
    let g = GETTEXTLENGTHEX {
        flags: GTL_PRECISE | GTL_NUMCHARS,
        codepage: CP_UNICODE,
    };
    send(h, EM_GETTEXTLENGTHEX, &g as *const _ as usize, 0) as i32
}

/// Full text as UTF-16. Paragraphs end with '\r' and every index in the vector
/// matches a RichEdit character position (cp).
pub fn text(h: HWND) -> Vec<u16> {
    let len = text_len(h).max(0) as usize;
    let mut buf = vec![0u16; len + 1];
    let g = GETTEXTEX {
        cb: ((len + 1) * 2) as u32,
        flags: GT_DEFAULT,
        codepage: CP_UNICODE,
        lpDefaultChar: std::ptr::null(),
        lpUsedDefChar: null_mut(),
    };
    let n = send(
        h,
        EM_GETTEXTEX,
        &g as *const _ as usize,
        buf.as_mut_ptr() as isize,
    );
    buf.truncate((n.max(0) as usize).min(len));
    buf
}

pub fn range(h: HWND, a: i32, b: i32) -> Vec<u16> {
    if b <= a {
        return Vec::new();
    }
    let mut buf = vec![0u16; (b - a) as usize + 1];
    let mut tr = TEXTRANGEW {
        chrg: CHARRANGE { cpMin: a, cpMax: b },
        lpstrText: buf.as_mut_ptr(),
    };
    let n = send(h, EM_GETTEXTRANGE, 0, &mut tr as *mut _ as isize);
    buf.truncate(n.max(0) as usize);
    buf
}

/// Replaces the selection with plain text (undoable with Ctrl+Z).
pub fn replace_sel(h: HWND, s: &[u16]) {
    let mut v = s.to_vec();
    v.push(0);
    send(h, EM_REPLACESEL, 1, v.as_ptr() as isize);
}

pub fn get_cf(h: HWND, scf: usize) -> CHARFORMAT2W {
    let mut cf = CHARFORMAT2W::new();
    send(h, EM_GETCHARFORMAT, scf, &mut cf as *mut _ as isize);
    cf
}

pub fn set_cf(h: HWND, scf: usize, cf: &CHARFORMAT2W) {
    send(h, EM_SETCHARFORMAT, scf, cf as *const _ as isize);
}

/// Toggles an effect (bold, italic...) on the selection, like a word processor.
pub fn toggle_effect(h: HWND, mask: u32) {
    let cur = get_cf(h, SCF_SELECTION);
    let all_on = (cur.dwMask & mask) != 0 && (cur.dwEffects & mask) != 0;
    let mut cf = CHARFORMAT2W::new();
    cf.dwMask = mask;
    cf.dwEffects = if all_on { 0 } else { mask };
    set_cf(h, SCF_SELECTION, &cf);
}

pub fn set_effect(h: HWND, mask: u32, on: bool) {
    let mut cf = CHARFORMAT2W::new();
    cf.dwMask = mask;
    cf.dwEffects = if on { mask } else { 0 };
    set_cf(h, SCF_SELECTION, &cf);
}

pub fn get_pf(h: HWND) -> PARAFORMAT2 {
    let mut pf = PARAFORMAT2::new();
    send(h, EM_GETPARAFORMAT, 0, &mut pf as *mut _ as isize);
    pf
}

pub fn set_pf(h: HWND, pf: &PARAFORMAT2) {
    send(h, EM_SETPARAFORMAT, 0, pf as *const _ as isize);
}

unsafe extern "system" fn out_cb(cookie: usize, buf: *mut u8, cb: i32, pcb: *mut i32) -> u32 {
    let v = &mut *(cookie as *mut Vec<u8>);
    v.extend_from_slice(std::slice::from_raw_parts(buf, cb.max(0) as usize));
    *pcb = cb;
    0
}

struct InCookie<'a> {
    data: &'a [u8],
    pos: usize,
}

unsafe extern "system" fn in_cb(cookie: usize, buf: *mut u8, cb: i32, pcb: *mut i32) -> u32 {
    let c = &mut *(cookie as *mut InCookie);
    let n = (c.data.len() - c.pos).min(cb.max(0) as usize);
    std::ptr::copy_nonoverlapping(c.data.as_ptr().add(c.pos), buf, n);
    c.pos += n;
    *pcb = n as i32;
    0
}

/// Exports the content (or the selection, with SFF_SELECTION) as RTF.
pub fn stream_out(h: HWND, flags: usize) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut es = EDITSTREAM {
        dwCookie: &mut out as *mut _ as usize,
        dwError: 0,
        pfnCallback: Some(out_cb),
    };
    send(h, EM_STREAMOUT, flags, &mut es as *mut _ as isize);
    out
}

/// Imports RTF into the whole document or into the selection (SFF_SELECTION).
pub fn stream_in(h: HWND, data: &[u8], flags: usize) {
    let mut c = InCookie { data, pos: 0 };
    let mut es = EDITSTREAM {
        dwCookie: &mut c as *mut _ as usize,
        dwError: 0,
        pfnCallback: Some(in_cb),
    };
    send(h, EM_STREAMIN, flags, &mut es as *mut _ as isize);
}

/// Inserts an (ASCII) RTF fragment in place of the selection, keeping the undo history.
pub fn insert_rtf(h: HWND, rtf: &str) {
    let mut bytes = rtf.as_bytes().to_vec();
    bytes.push(0);
    let st = SETTEXTEX {
        flags: ST_SELECTION | ST_KEEPUNDO,
        codepage: 0,
    };
    send(
        h,
        EM_SETTEXTEX,
        &st as *const _ as usize,
        bytes.as_ptr() as isize,
    );
}

/// Client coordinates of the top-left corner of a character.
pub fn pos_from_char(h: HWND, cp: i32) -> POINT {
    let mut p = POINT { x: 0, y: 0 };
    send(h, EM_POSFROMCHAR, &mut p as *mut _ as usize, cp as isize);
    p
}

pub fn char_from_pos(h: HWND, x: i32, y: i32) -> i32 {
    let p = POINT { x, y };
    send(h, EM_CHARFROMPOS, 0, &p as *const _ as isize) as i32
}

/// Escapes text for use inside an RTF group (ASCII-only output).
pub fn rtf_escape(s: &str) -> String {
    let mut out = String::new();
    for u in s.encode_utf16() {
        match u {
            0x5C => out.push_str("\\\\"),
            0x7B => out.push_str("\\{"),
            0x7D => out.push_str("\\}"),
            0x20..=0x7E => out.push(u as u8 as char),
            _ => out.push_str(&format!("\\u{}?", u as i16)),
        }
    }
    out
}
