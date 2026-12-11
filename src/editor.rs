//! Editing commands on top of RichEdit: lists, checkboxes, code-editor style indentation,
//! moving/duplicating lines, images and links. The `para_*`, `marker_at` and
//! `autoformat_rule` functions are pure (no Win32) and unit tested.
use crate::rich::*;
use std::ffi::c_void;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Shell::SHCreateMemStream;

pub const CR: u16 = 0x0D;
pub const VT: u16 = 0x0B;
pub const TAB: u16 = 0x09;
pub const SP: u16 = 0x20;
pub const BOX_EMPTY: u16 = 0x2610; // ☐
pub const BOX_DONE: u16 = 0x2611; // ☑
pub const BULLET: u16 = 0x2022; // •
pub const INDENT_TWIPS: i32 = 360;

// ---------------- Pure functions ----------------

pub fn is_ws(c: u16) -> bool {
    c == SP || c == TAB
}

pub fn para_start(t: &[u16], cp: usize) -> usize {
    let cp = cp.min(t.len());
    t[..cp]
        .iter()
        .rposition(|&c| c == CR)
        .map(|i| i + 1)
        .unwrap_or(0)
}

/// Index of the '\r' that ends the paragraph (or the text length).
pub fn para_end(t: &[u16], cp: usize) -> usize {
    let cp = cp.min(t.len());
    t[cp..]
        .iter()
        .position(|&c| c == CR)
        .map(|i| cp + i)
        .unwrap_or(t.len())
}

pub fn ws_end(t: &[u16], ps: usize) -> usize {
    let mut i = ps;
    while i < t.len() && is_ws(t[i]) {
        i += 1;
    }
    i
}

/// If the paragraph starts (after whitespace) with "☐ " or "☑ ", returns (position, checked).
pub fn marker_at(t: &[u16], ps: usize) -> Option<(usize, bool)> {
    let i = ws_end(t, ps);
    if i + 1 < t.len() + 1
        && i < t.len()
        && (t[i] == BOX_EMPTY || t[i] == BOX_DONE)
        && t.get(i + 1) == Some(&SP)
    {
        Some((i, t[i] == BOX_DONE))
    } else {
        None
    }
}

/// Text list marker at the start of a paragraph (after the indentation).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    Box,
    Bullet,
}

/// "• " at the start of the paragraph (after whitespace): returns the position of the "•".
pub fn bullet_at(t: &[u16], ps: usize) -> Option<usize> {
    let i = ws_end(t, ps);
    (t.get(i) == Some(&BULLET) && t.get(i + 1) == Some(&SP)).then_some(i)
}

/// Checkbox or bullet at the start of the paragraph.
pub fn any_marker_at(t: &[u16], ps: usize) -> Option<(usize, Mark)> {
    marker_at(t, ps)
        .map(|(i, _)| (i, Mark::Box))
        .or_else(|| bullet_at(t, ps).map(|i| (i, Mark::Bullet)))
}

fn mark_chars(m: Mark) -> [u16; 2] {
    match m {
        Mark::Box => [BOX_EMPTY, SP],
        Mark::Bullet => [BULLET, SP],
    }
}

/// Block of paragraphs covered by the range [lo, hi): (start, end), where end is the
/// index of the final '\r' (or the text length).
pub fn block(t: &[u16], lo: usize, hi: usize) -> (usize, usize) {
    let s = para_start(t, lo);
    let last = if hi > lo && hi <= t.len() && t[hi - 1] == CR {
        hi - 1
    } else {
        hi
    };
    (s, para_end(t, last.max(s)))
}

/// Paragraphs (start, end) inside [lo, hi).
pub fn paras(t: &[u16], lo: usize, hi: usize) -> Vec<(usize, usize)> {
    let (s0, e_last) = block(t, lo, hi);
    let mut out = Vec::new();
    let mut s = s0;
    loop {
        let e = para_end(t, s);
        out.push((s, e));
        if e >= e_last || e >= t.len() {
            break;
        }
        s = e + 1;
    }
    out
}

#[derive(Debug, PartialEq)]
pub enum AutoRule {
    Bullets,
    Numbers,
    Checkbox(bool),
}

/// Markdown-style autoformat, applied when a space is typed at the start of a line.
/// `before` is the paragraph text before the space just typed, without the indentation.
pub fn autoformat_rule(before: &[u16]) -> Option<AutoRule> {
    let s = String::from_utf16_lossy(before);
    match s.as_str() {
        "-" | "*" => Some(AutoRule::Bullets),
        "1." => Some(AutoRule::Numbers),
        "[]" | "[ ]" => Some(AutoRule::Checkbox(false)),
        "[x]" | "[X]" => Some(AutoRule::Checkbox(true)),
        _ => None,
    }
}

/// Should the link popup open? Only if the '/' is at the start or after whitespace.
pub fn slash_trigger_ok(prev: Option<u16>) -> bool {
    match prev {
        None => true,
        Some(c) => c == SP || c == TAB || c == CR || c == VT || c == '(' as u16 || c == 0xA0,
    }
}

/// Extracts the id of an internal "note://<id>" link from a piece of text (last match),
/// optionally requiring it to sit at the very end (only separators after it).
pub fn parse_note_url(t: &[u16], require_at_end: bool) -> Option<u64> {
    let s = String::from_utf16_lossy(t);
    let idx = s.rfind("note://")?;
    let rest = &s[idx + 7..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    if require_at_end {
        let tail = &rest[digits.len()..];
        if tail.chars().count() > 6 || tail.chars().any(|c| c.is_alphanumeric()) {
            return None;
        }
    }
    digits.parse().ok()
}

// ---------------- Operations on the control ----------------

fn ins_at(h: HWND, pos: usize, s: &[u16]) {
    set_sel(h, pos as i32, pos as i32);
    replace_sel(h, s);
}

fn del(h: HWND, a: usize, b: usize) {
    if b > a {
        set_sel(h, a as i32, b as i32);
        replace_sel(h, &[]);
    }
}

fn sel_lo_hi(h: HWND) -> (usize, usize) {
    let (a, b) = get_sel(h);
    (a.min(b).max(0) as usize, a.max(b).max(0) as usize)
}

pub fn toggle_list(h: HWND, kind: u16) {
    send(h, EM_STOPGROUPTYPING, 0, 0);
    let cur = get_pf(h);
    let mut pf = PARAFORMAT2::new();
    if cur.wNumbering == kind {
        pf.dwMask = PFM_NUMBERING | PFM_OFFSET;
        pf.wNumbering = 0;
        pf.dxOffset = 0;
    } else {
        pf.dwMask =
            PFM_NUMBERING | PFM_OFFSET | PFM_NUMBERINGSTYLE | PFM_NUMBERINGSTART | PFM_NUMBERINGTAB;
        pf.wNumbering = kind;
        pf.dxOffset = INDENT_TWIPS;
        pf.wNumberingStyle = if kind == PFN_ARABIC { PFNS_PERIOD } else { 0 };
        pf.wNumberingStart = 1;
        pf.wNumberingTab = 240;
    }
    set_pf(h, &pf);
}

fn list_off(h: HWND) {
    let mut pf = PARAFORMAT2::new();
    pf.dwMask = PFM_NUMBERING | PFM_OFFSET | PFM_STARTINDENT;
    set_pf(h, &pf);
}

/// Indents (or outdents) the selected paragraphs through paragraph formatting.
fn list_indent(h: HWND, out: bool) {
    let cur = get_pf(h);
    if out && cur.dxStartIndent < INDENT_TWIPS {
        return;
    }
    let mut pf = PARAFORMAT2::new();
    pf.dwMask = PFM_STARTINDENT | PFM_OFFSETINDENT;
    pf.dxStartIndent = if out { -INDENT_TWIPS } else { INDENT_TWIPS };
    set_pf(h, &pf);
}

/// Removes one indentation unit ('\t' or up to 4 spaces) from the start of the paragraph.
fn outdent_text(h: HWND, t: &[u16], ps: usize) -> usize {
    let n = if t.get(ps) == Some(&TAB) {
        1
    } else {
        t[ps..].iter().take(4).take_while(|&&c| c == SP).count()
    };
    del(h, ps, ps + n);
    n
}

fn numbering_at(h: HWND, pos: usize) -> u16 {
    set_sel(h, pos as i32, pos as i32);
    get_pf(h).wNumbering
}

/// Tab / Shift+Tab with code-editor behaviour.
pub fn tab(h: HWND, shift: bool) {
    tab_inner(h, shift);
    // The indentation changed: re-measure the hanging indent of list items.
    let (lo, hi) = sel_lo_hi(h);
    let t = text(h);
    for (ps, _) in paras(&t, lo.min(t.len()), hi.min(t.len())) {
        if let Some((mi, _)) = any_marker_at(&t, ps) {
            set_hanging(h, ps, mi);
        }
    }
}

fn tab_inner(h: HWND, shift: bool) {
    send(h, EM_STOPGROUPTYPING, 0, 0);
    let (a, b) = get_sel(h);
    let (lo, hi) = sel_lo_hi(h);
    let t = text(h);
    let hi = hi.min(t.len());
    let multi = t[lo.min(hi)..hi].contains(&CR);

    if !multi {
        let ps = para_start(&t, lo);
        let pf = get_pf(h);
        if pf.wNumbering != 0 {
            list_indent(h, shift);
            return;
        }
        if shift {
            let n = outdent_text(h, &t, ps);
            let fix = |p: i32| {
                if p as usize >= ps + n {
                    p - n as i32
                } else {
                    (ps as i32).max(p - n as i32)
                }
            };
            set_sel(h, fix(a), fix(b));
        } else if a != b || any_marker_at(&t, ps).is_some() {
            // With text selected on one line, or on a list item: indent the whole line.
            ins_at(h, ps, &[TAB]);
            set_sel(h, a + 1, b + 1);
        } else {
            replace_sel(h, &[TAB]);
        }
        return;
    }

    let ps_list = paras(&t, lo, hi);
    let mut delta: i64 = 0;
    for &(ps, _) in ps_list.iter().rev() {
        if numbering_at(h, ps) != 0 {
            list_indent(h, shift);
        } else if shift {
            delta -= outdent_text(h, &t, ps) as i64;
        } else {
            ins_at(h, ps, &[TAB]);
            delta += 1;
        }
    }
    let start = ps_list[0].0 as i64;
    let end = (hi as i64 + delta).max(start);
    set_sel(h, start as i32, end as i32);
}

/// Enter: continues lists and checkboxes, ends empty lists and keeps the indentation.
/// Returns true if it handled the key.
pub fn enter(h: HWND) -> bool {
    let (a, b) = get_sel(h);
    if a != b {
        return false;
    }
    let t = text(h);
    let c = a.max(0) as usize;
    let ps = para_start(&t, c);
    let pe = para_end(&t, c);
    let we = ws_end(&t, ps);
    let pf = get_pf(h);

    if pf.wNumbering != 0 {
        if t[ps..pe].iter().all(|&x| is_ws(x)) {
            send(h, EM_STOPGROUPTYPING, 0, 0);
            list_off(h);
            return true;
        }
        return false; // RichEdit continues numbered lists by itself
    }

    if let Some((mi, kind)) = any_marker_at(&t, ps) {
        if c < mi + 2 {
            return false;
        }
        send(h, EM_STOPGROUPTYPING, 0, 0);
        if t[mi + 2..pe].iter().all(|&x| is_ws(x)) {
            // Empty item + Enter: leave the list.
            del(h, mi, pe);
            clear_hanging(h, ps);
            return true;
        }
        let mut ins = vec![CR];
        ins.extend_from_slice(&t[ps..mi]);
        ins.extend_from_slice(&mark_chars(kind));
        replace_sel(h, &ins);
        let (p, _) = get_sel(h);
        let new_mi = (p - 2).max(0) as usize;
        if kind == Mark::Box {
            style_marker(h, new_mi);
            set_sel(h, p - 2, p);
            set_effect(h, CFM_STRIKEOUT, false);
            set_sel(h, p, p);
            set_effect(h, CFM_STRIKEOUT, false);
        }
        return true;
    }

    if we > ps && c >= we {
        send(h, EM_STOPGROUPTYPING, 0, 0);
        let mut ins = vec![CR];
        ins.extend_from_slice(&t[ps..we]);
        replace_sel(h, &ins);
        return true;
    }
    false
}

/// Backspace right after "☐ " or "• " removes the marker. Returns true if it handled the key.
pub fn backspace(h: HWND) -> bool {
    let (a, b) = get_sel(h);
    if a != b {
        return false;
    }
    let t = text(h);
    let c = a.max(0) as usize;
    let ps = para_start(&t, c);
    if let Some((mi, _)) = any_marker_at(&t, ps) {
        if c == mi + 2 {
            del(h, mi, mi + 2);
            clear_hanging(h, ps);
            return true;
        }
    }
    false
}

/// Toggles checkboxes on the selected paragraphs.
pub fn toggle_checkbox(h: HWND) {
    toggle_marker(h, Mark::Box);
}

/// Toggles the bulleted list ("• ") on the selected paragraphs.
pub fn toggle_bullets(h: HWND) {
    toggle_marker(h, Mark::Bullet);
}

fn toggle_marker(h: HWND, kind: Mark) {
    send(h, EM_STOPGROUPTYPING, 0, 0);
    let (a, b) = get_sel(h);
    let (lo, hi) = sel_lo_hi(h);
    let t = text(h);
    let list = paras(&t, lo, hi.min(t.len()));
    let all_have = list
        .iter()
        .all(|&(ps, _)| any_marker_at(&t, ps).map(|(_, k)| k) == Some(kind));
    let mut delta: i32 = 0;
    for &(ps, pe) in list.iter().rev() {
        match any_marker_at(&t, ps) {
            Some((mi, k)) if all_have => {
                if k == Mark::Box {
                    set_sel(h, (mi + 2) as i32, pe as i32);
                    set_effect(h, CFM_STRIKEOUT, false);
                }
                del(h, mi, mi + 2);
                clear_hanging(h, ps);
                delta -= 2;
            }
            Some((mi, k)) if k != kind => {
                // Swap checkbox <-> bullet, keeping the rest of the line.
                if k == Mark::Box {
                    set_sel(h, (mi + 2) as i32, pe as i32);
                    set_effect(h, CFM_STRIKEOUT, false);
                }
                set_sel(h, mi as i32, (mi + 1) as i32);
                replace_sel(h, &mark_chars(kind)[..1]);
                set_face_range(h, mi, mi + 1, mark_face(kind));
                set_hanging(h, ps, mi);
            }
            Some(_) => {}
            None => {
                if numbering_at(h, ps) != 0 {
                    list_off(h);
                }
                let we = ws_end(&t, ps);
                ins_at(h, we, &mark_chars(kind));
                set_face_range(h, we, we + 1, mark_face(kind));
                set_sel(h, we as i32, (we + 2) as i32);
                set_effect(h, CFM_STRIKEOUT, false);
                set_hanging(h, ps, we);
                delta += 2;
            }
        }
    }
    if a == b {
        let p = (a + delta).max(0);
        set_sel(h, p, p);
    } else {
        set_sel(h, list[0].0 as i32, (hi as i32 + delta).max(0));
    }
}

/// Numbered list (native RichEdit). Removes text bullets/checkboxes first.
pub fn toggle_numbers(h: HWND) {
    send(h, EM_STOPGROUPTYPING, 0, 0);
    let (lo, hi) = sel_lo_hi(h);
    let t = text(h);
    let list = paras(&t, lo, hi.min(t.len()));
    let mut removed: i32 = 0;
    for &(ps, pe) in list.iter().rev() {
        if let Some((mi, k)) = any_marker_at(&t, ps) {
            if k == Mark::Box {
                set_sel(h, (mi + 2) as i32, pe as i32);
                set_effect(h, CFM_STRIKEOUT, false);
            }
            del(h, mi, mi + 2);
            clear_hanging(h, ps);
            removed += 2;
        }
    }
    let start = list[0].0 as i32;
    let end = (list.last().unwrap().1 as i32 - removed).max(start);
    set_sel(h, start, end);
    toggle_list(h, PFN_ARABIC);
}

/// Checks/unchecks the checkbox at position `mi` (strikes the text through when checked).
pub fn set_check(h: HWND, t: &[u16], mi: usize, checked: bool) {
    send(h, EM_STOPGROUPTYPING, 0, 0);
    let (a, b) = get_sel(h);
    set_sel(h, mi as i32, (mi + 1) as i32);
    replace_sel(h, &[if checked { BOX_DONE } else { BOX_EMPTY }]);
    let pe = para_end(t, mi);
    if pe > mi + 2 {
        set_sel(h, (mi + 2) as i32, pe as i32);
        set_effect(h, CFM_STRIKEOUT, checked);
    }
    set_sel(h, a, b);
}

/// If the point (client coordinates) is on a checkbox, toggles it.
pub fn click_checkbox(h: HWND, x: i32, y: i32) -> bool {
    let cp = char_from_pos(h, x, y);
    if cp < 0 {
        return false;
    }
    let t = text(h);
    let cp = cp as usize;
    let ps = para_start(&t, cp);
    let Some((mi, checked)) = marker_at(&t, ps) else {
        return false;
    };
    if cp != mi && cp != mi + 1 {
        return false;
    }
    let p0 = pos_from_char(h, mi as i32);
    let p1 = pos_from_char(h, (mi + 1) as i32);
    let right = if p1.x > p0.x { p1.x } else { p0.x + 16 };
    if x < p0.x - 2 || x > right + 2 || y < p0.y - 2 {
        return false;
    }
    set_check(h, &t, mi, !checked);
    true
}

/// Makes sure the block ends with '\r' (adds a temporary one at the end of the document).
fn ensure_tail(h: HWND, t: &[u16], needed: bool) -> bool {
    if needed {
        ins_at(h, t.len(), &[CR]);
        true
    } else {
        false
    }
}

fn drop_tail(h: HWND) {
    let t = text(h);
    if t.last() == Some(&CR) {
        del(h, t.len() - 1, t.len());
    }
}

fn move_rtf(h: HWND, from: (usize, usize), to: usize) {
    set_sel(h, from.0 as i32, from.1 as i32);
    let rtf = stream_out(h, SF_RTF | SFF_SELECTION);
    replace_sel(h, &[]);
    set_sel(h, to as i32, to as i32);
    stream_in(h, &rtf, SF_RTF | SFF_SELECTION);
}

/// Alt+Up / Alt+Down: moves the selected lines (paragraphs), keeping their formatting.
pub fn move_lines(h: HWND, up: bool) {
    send(h, EM_STOPGROUPTYPING, 0, 0);
    let (a, b) = get_sel(h);
    let (lo, hi) = sel_lo_hi(h);
    let t = text(h);
    let (s, e) = block(&t, lo, hi.min(t.len()));
    if (up && s == 0) || (!up && e >= t.len()) {
        return;
    }
    let need = if up {
        e >= t.len()
    } else {
        para_end(&t, e + 1) >= t.len()
    };
    send(h, EM_HIDESELECTION, 1, 0);
    let tail = ensure_tail(h, &t, need);
    let t = text(h);
    let shift: i32 = if up {
        let ps = para_start(&t, s - 1);
        move_rtf(h, (s, e + 1), ps);
        -((s - ps) as i32)
    } else {
        let ne = para_end(&t, e + 1);
        move_rtf(h, (e + 1, ne + 1), s);
        (ne - e) as i32
    };
    if tail {
        drop_tail(h);
    }
    send(h, EM_HIDESELECTION, 0, 0);
    set_sel(h, a + shift, b + shift);
}

/// Shift+Alt+Up / Shift+Alt+Down: duplicates the selected lines.
pub fn duplicate_lines(h: HWND, down: bool) {
    send(h, EM_STOPGROUPTYPING, 0, 0);
    let (a, b) = get_sel(h);
    let (lo, hi) = sel_lo_hi(h);
    let t = text(h);
    let (s, e) = block(&t, lo, hi.min(t.len()));
    send(h, EM_HIDESELECTION, 1, 0);
    let tail = ensure_tail(h, &t, e >= t.len());
    set_sel(h, s as i32, (e + 1) as i32);
    let rtf = stream_out(h, SF_RTF | SFF_SELECTION);
    let at = if down { e + 1 } else { s };
    set_sel(h, at as i32, at as i32);
    stream_in(h, &rtf, SF_RTF | SFF_SELECTION);
    if tail {
        drop_tail(h);
    }
    send(h, EM_HIDESELECTION, 0, 0);
    let n = if down { (e + 1 - s) as i32 } else { 0 };
    set_sel(h, a + n, b + n);
}

/// Ctrl+Shift+K: deletes the selected lines.
pub fn delete_lines(h: HWND) {
    send(h, EM_STOPGROUPTYPING, 0, 0);
    let (lo, hi) = sel_lo_hi(h);
    let t = text(h);
    let (s, e) = block(&t, lo, hi.min(t.len()));
    if e < t.len() {
        del(h, s, e + 1);
    } else if s > 0 {
        del(h, s - 1, e);
    } else {
        del(h, s, e);
    }
}

/// Ctrl+L: selects the whole line(s).
pub fn select_lines(h: HWND) {
    let (lo, hi) = sel_lo_hi(h);
    let t = text(h);
    let (s, e) = block(&t, lo, hi.min(t.len()));
    set_sel(h, s as i32, (e + 1).min(t.len()) as i32);
}

/// Ctrl+Enter (below) / Ctrl+Shift+Enter (above): new line with the same indentation.
pub fn new_line(h: HWND, above: bool) {
    send(h, EM_STOPGROUPTYPING, 0, 0);
    let (lo, _) = sel_lo_hi(h);
    let t = text(h);
    let ps = para_start(&t, lo);
    let pe = para_end(&t, lo);
    let ws_len = ws_end(&t, ps) - ps;
    let mut prefix: Vec<u16> = t[ps..ps + ws_len].to_vec();
    let kind = any_marker_at(&t, ps).map(|(_, k)| k);
    if let Some(k) = kind {
        prefix.extend_from_slice(&mark_chars(k));
    }
    let new_mi = if above {
        let mut ins = prefix.clone();
        ins.push(CR);
        ins_at(h, ps, &ins);
        let p = (ps + prefix.len()) as i32;
        set_sel(h, p, p);
        ps + ws_len
    } else {
        let mut ins = vec![CR];
        ins.extend_from_slice(&prefix);
        ins_at(h, pe, &ins);
        pe + 1 + ws_len
    };
    if kind == Some(Mark::Box) {
        style_marker(h, new_mi);
    }
    let (p, _) = get_sel(h);
    set_effect(h, CFM_STRIKEOUT, false);
    set_sel(h, p, p);
}

/// Autoformat when a space is typed: "- ", "* ", "1. ", "[] ", "[x] ".
pub fn autoformat_after_space(h: HWND) {
    let (a, b) = get_sel(h);
    if a != b || a < 2 {
        return;
    }
    let c = a as usize;
    let t = text(h);
    let ps = para_start(&t, c - 1);
    let we = ws_end(&t, ps);
    if we > c - 1 || c - 1 - we > 4 {
        return;
    }
    let Some(rule) = autoformat_rule(&t[we..c - 1]) else {
        return;
    };
    if get_pf(h).wNumbering != 0 || any_marker_at(&t, ps).is_some() {
        return;
    }
    send(h, EM_STOPGROUPTYPING, 0, 0);
    match rule {
        AutoRule::Numbers => {
            del(h, we, c);
            toggle_list(h, PFN_ARABIC);
        }
        AutoRule::Bullets => {
            set_sel(h, we as i32, c as i32);
            replace_sel(h, &[BULLET, SP]);
            set_hanging(h, ps, we);
        }
        AutoRule::Checkbox(done) => {
            set_sel(h, we as i32, c as i32);
            replace_sel(h, &[if done { BOX_DONE } else { BOX_EMPTY }, SP]);
            style_marker(h, we);
            set_hanging(h, ps, we);
            if done {
                let p = (we + 2) as i32;
                set_sel(h, p, p);
                set_effect(h, CFM_STRIKEOUT, true);
            }
        }
    }
}

// ---------------- Images ----------------

#[repr(C)]
struct IUnknownVtbl {
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

/// Inserts an image (PNG/JPEG/GIF/BMP) at the caret, scaled down to fit the width.
/// Uses EM_INSERTIMAGE (Windows 8+). Returns false on failure.
pub fn insert_image(h: HWND, data: &[u8], w_px: u32, h_px: u32, max_w_px: u32) -> bool {
    if w_px == 0 || h_px == 0 || data.is_empty() {
        return false;
    }
    let (mut w, mut hh) = (w_px as f64, h_px as f64);
    let maxw = max_w_px.max(40) as f64;
    if w > maxw {
        hh *= maxw / w;
        w = maxw;
    }
    unsafe {
        let stream = SHCreateMemStream(data.as_ptr(), data.len() as u32);
        if stream.is_null() {
            return false;
        }
        let himetric = |v: f64| (v * 2540.0 / 96.0).round() as i32;
        let alt = crate::util::wide("imagem");
        let params = RICHEDIT_IMAGE_PARAMETERS {
            xWidth: himetric(w),
            yHeight: himetric(hh),
            Ascent: himetric(hh),
            Type: TA_BASELINE,
            pwszAlternateText: alt.as_ptr(),
            pIStream: stream,
        };
        let hr = send(h, EM_INSERTIMAGE, 0, &params as *const _ as isize);
        let vtbl = *(stream as *mut *const IUnknownVtbl);
        ((*vtbl).release)(stream);
        hr == 0
    }
}

/// Converts a clipboard CF_DIB into an in-memory BMP file.
pub fn dib_to_bmp(dib: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    if dib.len() < 40 {
        return None;
    }
    let rd32 = |o: usize| u32::from_le_bytes([dib[o], dib[o + 1], dib[o + 2], dib[o + 3]]);
    let bi_size = rd32(0) as usize;
    let width = rd32(4) as i32;
    let height = rd32(8) as i32;
    let bit_count = u16::from_le_bytes([dib[14], dib[15]]) as u32;
    let compression = rd32(16);
    let clr_used = rd32(32) as usize;
    let palette = if clr_used > 0 {
        clr_used * 4
    } else if bit_count <= 8 {
        (1usize << bit_count) * 4
    } else {
        0
    };
    let masks = if compression == 3 && bi_size == 40 {
        12
    } else {
        0
    };
    let offset = 14 + bi_size + masks + palette;
    let mut out = Vec::with_capacity(14 + dib.len());
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((14 + dib.len()) as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(offset as u32).to_le_bytes());
    out.extend_from_slice(dib);
    Some((out, width.unsigned_abs(), height.unsigned_abs()))
}

// ---------------- Links ----------------
//
// A link to another note is stored as regular RichEdit text (so it persists in the RTF):
//   [hidden] "\u{2060}note://<id>\u{2060}"  +  [visible, underlined] "<slug>"  +  " "
// Clicks are handled by the app itself (it does not rely on RichEdit's EN_LINK notifications),
// and the visible name is updated whenever the target note is renamed.

pub const LINK_DELIM: u16 = 0x2060; // WORD JOINER

pub fn link_marker(id: u64) -> Vec<u16> {
    format!("\u{2060}note://{id}\u{2060}")
        .encode_utf16()
        .collect()
}

pub fn is_slug_char(c: u16) -> bool {
    c == '-' as u16
        || c == '_' as u16
        || char::from_u32(c as u32)
            .map(|ch| ch.is_alphanumeric())
            .unwrap_or(false)
}

/// Word (slug characters only) containing position `cp`.
pub fn slug_span(t: &[u16], cp: usize) -> Option<(usize, usize)> {
    if cp >= t.len() || !is_slug_char(t[cp]) {
        return None;
    }
    let mut s = cp;
    while s > 0 && is_slug_char(t[s - 1]) {
        s -= 1;
    }
    let mut e = cp;
    while e < t.len() && is_slug_char(t[e]) {
        e += 1;
    }
    Some((s, e))
}

/// Note id if the word starting at `s` is a link (marker right before it).
pub fn link_id_before(t: &[u16], s: usize) -> Option<u64> {
    let a = s.saturating_sub(48);
    parse_note_url(&t[a..s], true)
}

/// Every link: (marker start, visible text start, end, id).
pub fn find_links(t: &[u16]) -> Vec<(usize, usize, usize, u64)> {
    let pat: Vec<u16> = "\u{2060}note://".encode_utf16().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + pat.len() <= t.len() {
        if t[i..i + pat.len()] == pat[..] {
            let mut j = i + pat.len();
            let d0 = j;
            while j < t.len() && (b'0' as u16..=b'9' as u16).contains(&t[j]) {
                j += 1;
            }
            if j > d0 && j < t.len() && t[j] == LINK_DELIM {
                let id: u64 = String::from_utf16_lossy(&t[d0..j]).parse().unwrap_or(0);
                let vs = j + 1;
                let mut ve = vs;
                while ve < t.len() && is_slug_char(t[ve]) {
                    ve += 1;
                }
                out.push((i, vs, ve, id));
                i = ve.max(i + 1);
                continue;
            }
        }
        i += 1;
    }
    out
}

fn link_style(color: u32) -> CHARFORMAT2W {
    let mut cf = CHARFORMAT2W::new();
    cf.dwMask = CFM_UNDERLINE | CFM_COLOR | CFM_HIDDEN;
    cf.dwEffects = CFM_UNDERLINE;
    cf.crTextColor = color;
    cf
}

fn hidden_style() -> CHARFORMAT2W {
    let mut cf = CHARFORMAT2W::new();
    cf.dwMask = CFM_HIDDEN;
    cf.dwEffects = CFM_HIDDEN;
    cf
}

/// Replaces the selection ("/text") with a link to note `id`, followed by a plain space.
pub fn insert_note_link(h: HWND, id: u64, slug: &str, link_color: u32, text_color: u32) {
    send(h, EM_STOPGROUPTYPING, 0, 0);
    let (start, _) = get_sel(h);
    let start = start.max(0);
    replace_sel(h, &[]);
    let marker = link_marker(id);
    replace_sel(h, &marker);
    let vs = start + marker.len() as i32;
    set_sel(h, start, vs);
    set_cf(h, SCF_SELECTION, &hidden_style());

    let slug16: Vec<u16> = slug.encode_utf16().collect();
    set_sel(h, vs, vs);
    set_cf(h, SCF_SELECTION, &link_style(link_color));
    replace_sel(h, &slug16);
    let ve = vs + slug16.len() as i32;
    set_sel(h, vs, ve);
    set_cf(h, SCF_SELECTION, &link_style(link_color));

    set_sel(h, ve, ve);
    let mut plain = CHARFORMAT2W::new();
    plain.dwMask = CFM_UNDERLINE | CFM_COLOR | CFM_HIDDEN;
    plain.crTextColor = text_color;
    set_cf(h, SCF_SELECTION, &plain);
    replace_sel(h, &[SP]);
    set_sel(h, ve + 1, ve + 1);
    set_cf(h, SCF_SELECTION, &plain);
}

/// Re-applies the link style, updates the visible name when the target note was renamed
/// and removes orphan markers. Returns true if it changed the text.
pub fn refresh_links(h: HWND, link_color: u32, slug_of: &dyn Fn(u64) -> Option<String>) -> bool {
    let t = text(h);
    let links = find_links(&t);
    if links.is_empty() {
        return false;
    }
    let (a, b) = get_sel(h);
    send(h, EM_HIDESELECTION, 1, 0);
    let mut changed = false;
    let mut shift_before_caret: i32 = 0;
    for &(ms, vs, ve, id) in links.iter().rev() {
        if vs == ve {
            // The visible text was deleted: remove the hidden marker too.
            del(h, ms, vs);
            if (ms as i32) < a {
                shift_before_caret -= (vs - ms) as i32;
            }
            changed = true;
            continue;
        }
        let mut len = ve - vs;
        if let Some(want) = slug_of(id) {
            let cur = String::from_utf16_lossy(&t[vs..ve]);
            if want != cur {
                let w: Vec<u16> = want.encode_utf16().collect();
                set_sel(h, vs as i32, ve as i32);
                replace_sel(h, &w);
                if (ve as i32) <= a {
                    shift_before_caret += w.len() as i32 - len as i32;
                }
                len = w.len();
                changed = true;
            }
        }
        set_sel(h, ms as i32, vs as i32);
        set_cf(h, SCF_SELECTION, &hidden_style());
        set_sel(h, vs as i32, (vs + len) as i32);
        set_cf(h, SCF_SELECTION, &link_style(link_color));
    }
    send(h, EM_HIDESELECTION, 0, 0);
    set_sel(
        h,
        (a + shift_before_caret).max(0),
        (b + shift_before_caret).max(0),
    );
    changed
}

/// Link under the point (editor client coordinates), if any.
pub fn link_at(h: HWND, t: &[u16], x: i32, y: i32, max_line_h: i32) -> Option<u64> {
    let cp = char_from_pos(h, x, y);
    if cp < 0 || cp as usize >= t.len() {
        return None;
    }
    let p0 = pos_from_char(h, cp);
    let p1 = pos_from_char(h, cp + 1);
    if x < p0.x - 1 || y < p0.y - 2 || y > p0.y + max_line_h || (p1.y == p0.y && x > p1.x + 1) {
        return None;
    }
    let (s, _) = slug_span(t, cp as usize)?;
    link_id_before(t, s)
}

// ---------------- Fonts / size ----------------

const EM_SETFONTSIZE: u32 = 1247;

/// Ctrl+'+' / Ctrl+'-': grows or shrinks the font size of the selection
/// (RichEdit steps: 1 pt up to 12, 2 pt up to 28, then 36, 48, 72, 80...).
pub fn change_font_size(h: HWND, delta: i32) {
    send(h, EM_STOPGROUPTYPING, 0, 0);
    send(h, EM_SETFONTSIZE, delta as isize as usize, 0);
}

pub fn face_cf(face: &str) -> CHARFORMAT2W {
    let mut cf = CHARFORMAT2W::new();
    cf.dwMask = CFM_FACE | CFM_CHARSET;
    cf.bCharSet = 1; // DEFAULT_CHARSET
    let f: Vec<u16> = face.encode_utf16().take(31).collect();
    cf.szFaceName[..f.len()].copy_from_slice(&f);
    cf
}

/// Applies a font to a range, keeping the current selection.
pub fn set_face_range(h: HWND, a: usize, b: usize, face: &str) {
    if b <= a {
        return;
    }
    let (sa, sb) = get_sel(h);
    set_sel(h, a as i32, b as i32);
    set_cf(h, SCF_SELECTION, &face_cf(face));
    set_sel(h, sa, sb);
}

/// The ☐/☑ symbols use a symbol font (Montserrat does not have them).
pub fn style_marker(h: HWND, mi: usize) {
    set_face_range(h, mi, mi + 1, crate::fonts::SYMBOL_FONT);
}

/// When a note is opened: converts old native RichEdit bullets (which could render as an
/// odd icon) into "• ", and re-applies font and hanging indent to every marker.
pub fn style_all_markers(h: HWND) {
    let t = text(h);
    let all = paras(&t, 0, t.len());
    for &(ps, _) in all.iter().rev() {
        if numbering_at(h, ps) == PFN_BULLET {
            list_off(h);
            if any_marker_at(&t, ps).is_none() {
                ins_at(h, ws_end(&t, ps), &[BULLET, SP]);
            }
        }
    }
    let t = text(h);
    for (ps, _) in paras(&t, 0, t.len()) {
        if let Some((mi, k)) = any_marker_at(&t, ps) {
            set_face_range(h, mi, mi + 1, mark_face(k));
            set_hanging(h, ps, mi);
        }
    }
}

fn mark_face(k: Mark) -> &'static str {
    match k {
        Mark::Box => crate::fonts::SYMBOL_FONT,
        Mark::Bullet => crate::fonts::TEXT_FONT,
    }
}

/// Hanging indent: wrapped lines align with the item's text instead of its marker.
/// Measures the real width of "indentation + marker + space".
pub fn set_hanging(h: HWND, ps: usize, mi: usize) {
    let p0 = pos_from_char(h, ps as i32);
    let p1 = pos_from_char(h, (mi + 2) as i32);
    if p1.y != p0.y || p1.x <= p0.x {
        return;
    }
    let dpi = crate::util::dpi_of(h) as i32;
    let twips = (p1.x - p0.x) * 1440 / dpi.max(1);
    let (a, b) = get_sel(h);
    set_sel(h, ps as i32, ps as i32);
    let mut pf = PARAFORMAT2::new();
    pf.dwMask = PFM_OFFSET;
    pf.dxOffset = twips;
    set_pf(h, &pf);
    set_sel(h, a, b);
}

fn clear_hanging(h: HWND, ps: usize) {
    let (a, b) = get_sel(h);
    set_sel(h, ps as i32, ps as i32);
    let mut pf = PARAFORMAT2::new();
    pf.dwMask = PFM_OFFSET;
    set_pf(h, &pf);
    set_sel(h, a, b);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn paragraphs() {
        let t = w("ab\rcd\r\ref");
        assert_eq!(para_start(&t, 0), 0);
        assert_eq!(para_start(&t, 4), 3);
        assert_eq!(para_end(&t, 4), 5);
        assert_eq!(para_start(&t, 6), 6);
        assert_eq!(para_end(&t, 6), 6);
        assert_eq!(para_end(&t, 8), 9);
        assert_eq!(block(&t, 1, 4), (0, 5));
        assert_eq!(block(&t, 1, 3), (0, 2)); // selection ends right after the '\r'
        assert_eq!(paras(&t, 1, 8), vec![(0, 2), (3, 5), (6, 6), (7, 9)]);
    }

    #[test]
    fn markers() {
        let t = w("\t☐ comprar pão\r☑ feito\r☐");
        assert_eq!(marker_at(&t, 0), Some((1, false)));
        assert_eq!(marker_at(&t, 15), Some((15, true)));
        assert_eq!(marker_at(&t, 23), None);
    }

    #[test]
    fn bullets() {
        let t = w("• um\r\t• dois\r☐ três\r•sem espaço");
        assert_eq!(bullet_at(&t, 0), Some(0));
        assert_eq!(any_marker_at(&t, 5), Some((6, Mark::Bullet)));
        assert_eq!(any_marker_at(&t, 13), Some((13, Mark::Box)));
        assert_eq!(any_marker_at(&t, 20), None);
    }

    #[test]
    fn auto_rules() {
        assert_eq!(autoformat_rule(&w("-")), Some(AutoRule::Bullets));
        assert_eq!(autoformat_rule(&w("1.")), Some(AutoRule::Numbers));
        assert_eq!(autoformat_rule(&w("[ ]")), Some(AutoRule::Checkbox(false)));
        assert_eq!(autoformat_rule(&w("[x]")), Some(AutoRule::Checkbox(true)));
        assert_eq!(autoformat_rule(&w("ola")), None);
    }

    #[test]
    fn note_urls() {
        assert_eq!(
            parse_note_url(&w("HYPERLINK \"note://42\""), true),
            Some(42)
        );
        assert_eq!(parse_note_url(&w("note://7\"\u{fffa}"), true), Some(7));
        assert_eq!(
            parse_note_url(&w("note://7\" and some more text"), true),
            None
        );
        assert_eq!(parse_note_url(&w("nada"), false), None);
    }

    #[test]
    fn links() {
        let mut t = w("ver ");
        t.extend(link_marker(12));
        t.extend(w("lista-compras e mais"));
        let l = find_links(&t);
        assert_eq!(l.len(), 1);
        let (ms, vs, ve, id) = l[0];
        assert_eq!((ms, id), (4, 12));
        assert_eq!(String::from_utf16_lossy(&t[vs..ve]), "lista-compras");
        // click in the middle of the name
        let (s, _) = slug_span(&t, vs + 3).unwrap();
        assert_eq!(link_id_before(&t, s), Some(12));
        // the next word is not a link
        let (s2, _) = slug_span(&t, ve + 1).unwrap();
        assert_eq!(link_id_before(&t, s2), None);
        // a plain word without a marker
        assert_eq!(link_id_before(&t, 0), None);
    }

    #[test]
    fn bmp_header() {
        let mut dib = vec![0u8; 40 + 16];
        dib[0] = 40;
        dib[4] = 2;
        dib[8] = 2;
        dib[14] = 32;
        let (bmp, w, h) = dib_to_bmp(&dib).unwrap();
        assert_eq!((w, h), (2, 2));
        assert_eq!(&bmp[0..2], b"BM");
        assert_eq!(u32::from_le_bytes([bmp[10], bmp[11], bmp[12], bmp[13]]), 54);
        assert_eq!(
            imagesize::blob_size(&bmp).map(|s| (s.width, s.height)).ok(),
            Some((2, 2))
        );
    }
}
