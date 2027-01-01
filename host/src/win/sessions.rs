use super::api::*;
use super::window::Ask;
use crate::session;
use std::sync::Once;

const BG: u32 = 0x1c0f0a;
const CARD: u32 = 0x2b1b13;
const CARD_HOVER: u32 = 0x452c1c;
const CARD_SEL: u32 = 0x5c3a24;
const EDIT_BG: u32 = 0x2e1f16;
const BORDER: u32 = 0x523c2d;
const LIGHT: u32 = 0xffe7db;
const DIM: u32 = 0xb5a494;
const ACCENT: u32 = 0x50d860;
const PRIMARY: u32 = 0xd87828;
const PRIMARY_H: u32 = 0xea8e42;
const GREEN_BTN: u32 = 0x42882e;
const GREEN_H: u32 = 0x56a440;
const DANGER: u32 = 0x3a32b8;
const DANGER_H: u32 = 0x4d44d4;
const ERR_TXT: u32 = 0x6b6bff;

const VISIBLE_ROWS: usize = 5;
const BTN_COUNT: usize = 9;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub header: Rect,
    pub list: Rect,
    pub rows: [Rect; VISIBLE_ROWS],
    pub label: Rect,
    pub edit_frame: Rect,
    pub edit_inner: Rect,
    pub status: Rect,
    pub btns: [Rect; BTN_COUNT],
}

fn sc(v: i32, dpi: i32) -> i32 { (v * dpi + 48) / 96 }

pub fn layout(cw: i32, ch: i32, dpi: i32) -> Layout {
    let s = |v: i32| sc(v, dpi);
    let pad = s(14);
    let w = (cw - pad * 2).max(s(120));
    let header = Rect { l: pad, t: s(10), r: pad + w, b: s(34) };
    let list_t = s(40);
    let row_h = s(32);
    let row_gap = s(4);
    let mut rows = [Rect::default(); VISIBLE_ROWS];
    for i in 0..VISIBLE_ROWS {
        let t = list_t + i as i32 * (row_h + row_gap);
        rows[i] = Rect { l: pad, t, r: pad + w, b: t + row_h };
    }
    let list = Rect { l: pad, t: list_t, r: pad + w, b: rows[VISIBLE_ROWS - 1].b };
    let label_t = list.b + s(10);
    let label = Rect { l: pad, t: label_t, r: pad + w, b: label_t + s(16) };
    let ef_t = label.b + s(4);
    let ef_h = s(30);
    let edit_frame = Rect { l: pad, t: ef_t, r: pad + w, b: ef_t + ef_h };
    let ins = s(6);
    let edit_inner = Rect { l: edit_frame.l + ins, t: edit_frame.t + s(5), r: edit_frame.r - ins, b: edit_frame.b - s(4) };
    let st_t = edit_frame.b + s(4);
    let status = Rect { l: pad, t: st_t, r: pad + w, b: st_t + s(16) };
    let gap = s(8);
    let b1_t = status.b + s(6);
    let bh = s(30);
    let bw3 = (w - gap * 2) / 3;
    let b2_t = b1_t + bh + s(6);
    let b3_t = b2_t + bh + s(10);
    let b3_h = (ch - pad - b3_t).clamp(s(24), s(28));
    let btns = [
        Rect { l: pad, t: b1_t, r: pad + bw3, b: b1_t + bh },
        Rect { l: pad + bw3 + gap, t: b1_t, r: pad + bw3 * 2 + gap, b: b1_t + bh },
        Rect { l: pad + (bw3 + gap) * 2, t: b1_t, r: pad + w, b: b1_t + bh },
        Rect { l: pad, t: b2_t, r: pad + bw3, b: b2_t + bh },
        Rect { l: pad + bw3 + gap, t: b2_t, r: pad + bw3 * 2 + gap, b: b2_t + bh },
        Rect { l: pad + (bw3 + gap) * 2, t: b2_t, r: pad + w, b: b2_t + bh },
        Rect { l: pad, t: b3_t, r: pad + bw3, b: b3_t + b3_h },
        Rect { l: pad + bw3 + gap, t: b3_t, r: pad + bw3 * 2 + gap, b: b3_t + b3_h },
        Rect { l: pad + (bw3 + gap) * 2, t: b3_t, r: pad + w, b: b3_t + b3_h },
    ];
    Layout { header, list, rows, label, edit_frame, edit_inner, status, btns }
}

fn inside(r: Rect, x: i32, y: i32) -> bool { x >= r.l && x < r.r && y >= r.t && y < r.b }

pub fn hit_test(l: &Layout, x: i32, y: i32, count: usize, scroll: usize) -> (Option<usize>, Option<usize>) {
    for i in 0..VISIBLE_ROWS {
        let idx = scroll + i;
        if idx < count && inside(l.rows[i], x, y) { return (Some(idx), None); }
    }
    for i in 0..BTN_COUNT {
        if inside(l.btns[i], x, y) { return (None, Some(i)); }
    }
    (None, None)
}

struct Dlg {
    wnd: H,
    edit: H,
    dpi: i32,
    cw: i32,
    ch: i32,
    lay: Layout,
    home: std::path::PathBuf,
    cur: String,
    entries: Vec<session::Entry>,
    sel: usize,
    scroll: usize,
    hover_row: Option<usize>,
    hover_btn: Option<usize>,
    status: String,
    status_err: bool,
    font: H,
    font_bold: H,
    font_sm: H,
    edit_brush: H,
    done: bool,
    result: Option<Ask>,
}

static mut D: *mut Dlg = std::ptr::null_mut();
static REG: Once = Once::new();

unsafe fn dlg() -> Option<&'static mut Dlg> { if D.is_null() { None } else { Some(&mut *D) } }

unsafe fn set_edit_text(d: &Dlg, s: &str) {
    if d.edit != 0 {
        let w = wide(s);
        SetWindowTextW(d.edit, w.as_ptr());
    }
}

unsafe fn get_edit_text(d: &Dlg) -> String {
    if d.edit == 0 { return String::new(); }
    let mut b = [0u16; 128];
    let n = GetWindowTextW(d.edit, b.as_mut_ptr(), b.len() as i32);
    String::from_utf16_lossy(&b[..n.max(0) as usize]).trim().to_string()
}

unsafe fn select_row(d: &mut Dlg, idx: usize) {
    if idx >= d.entries.len() { return; }
    d.sel = idx;
    if d.sel < d.scroll { d.scroll = d.sel; }
    if d.sel >= d.scroll + VISIBLE_ROWS { d.scroll = d.sel + 1 - VISIBLE_ROWS; }
    let name = d.entries[d.sel].name.clone();
    set_edit_text(d, &name);
    d.status.clear();
    d.status_err = false;
    InvalidateRect(d.wnd, std::ptr::null(), 0);
}

unsafe fn trigger_btn(d: &mut Dlg, b: usize) {
    let sel = d.entries.get(d.sel).map(|e| e.name.clone());
    let typed = get_edit_text(d);
    let err = |d: &mut Dlg, msg: &str| {
        d.status = msg.into();
        d.status_err = true;
        InvalidateRect(d.wnd, std::ptr::null(), 0);
    };
    match b {
        0 => {
            if let Some(name) = sel {
                d.result = Some(Ask::SwitchSession(name, false));
                d.done = true;
            }
        }
        1 => {
            if let Some(name) = sel {
                d.result = Some(Ask::SwitchSession(name, true));
                d.done = true;
            }
        }
        2 => {
            let existing = session::names_in(&d.home);
            let name = if typed.is_empty() || existing.iter().any(|n| n.eq_ignore_ascii_case(&typed)) {
                session::next_free_name_in(&d.home, "session")
            } else if !session::valid_name(&typed) {
                err(d, "Invalid name: use letters, digits, - or _");
                return;
            } else {
                typed
            };
            d.result = Some(Ask::NewSession(Some(name)));
            d.done = true;
        }
        3 => {
            let Some(from) = sel else { return };
            let target = if typed.is_empty() || typed.eq_ignore_ascii_case(&from) {
                session::next_free_name_in(&d.home, &from)
            } else if !session::valid_name(&typed) {
                err(d, "Invalid name: use letters, digits, - or _");
                return;
            } else if session::names_in(&d.home).iter().any(|n| n.eq_ignore_ascii_case(&typed)) {
                err(d, &format!("\"{typed}\" already exists"));
                return;
            } else {
                typed
            };
            d.result = Some(Ask::DuplicateSession(from, target));
            d.done = true;
        }
        4 => {
            let Some(from) = sel else { return };
            if typed.is_empty() || typed == from {
                d.status = "Type a new name above, then click Rename".into();
                d.status_err = false;
                if d.edit != 0 {
                    SetFocus(d.edit);
                    SendMessageW(d.edit, 0x00b1, 0, -1);
                }
                InvalidateRect(d.wnd, std::ptr::null(), 0);
                return;
            }
            if !session::valid_name(&typed) {
                err(d, "Invalid name: use letters, digits, - or _");
                return;
            }
            let same_ci = from.eq_ignore_ascii_case(&typed);
            if !same_ci && session::names_in(&d.home).iter().any(|n| n.eq_ignore_ascii_case(&typed)) {
                err(d, &format!("\"{typed}\" already exists"));
                return;
            }
            if from != d.cur && d.entries.get(d.sel).is_some_and(|e| e.running.is_some()) {
                err(d, "Stop running session before renaming");
                return;
            }
            d.result = Some(Ask::RenameSession(from, typed));
            d.done = true;
        }
        5 => {
            let Some(name) = sel else { return };
            let msg = if name == d.cur && d.entries.len() == 1 {
                format!("Delete session \"{name}\" and reset to a fresh default session?\nAll apps and data in \"{name}\" will be removed.")
            } else {
                format!("Delete session \"{name}\" and all its apps and data?\nThis cannot be undone.")
            };
            if MessageBoxW(d.wnd, wide(&msg).as_ptr(), wide("Delete Session").as_ptr(), 0x134) == 6 {
                d.result = Some(Ask::DeleteSession(name));
                d.done = true;
            }
        }
        6 => {
            if let Some(name) = sel {
                d.result = Some(Ask::SessionShortcut(name));
                d.done = true;
            }
        }
        7 => { d.result = Some(Ask::OpenManager); d.done = true; }
        8 => { d.result = Some(Ask::ChangeHome); d.done = true; }
        _ => {}
    }
    if d.done { DestroyWindow(d.wnd); }
}

unsafe fn draw_rounded(dc: H, r: Rect, rad: i32, fill: u32, stroke: Option<u32>) {
    let br = CreateSolidBrush(fill);
    let pen = match stroke { Some(c) => CreatePen(0, 1, c), None => GetStockObject(8) };
    let old_b = SelectObject(dc, br);
    let old_p = SelectObject(dc, pen);
    RoundRect(dc, r.l, r.t, r.r, r.b, rad, rad);
    SelectObject(dc, old_b);
    SelectObject(dc, old_p);
    DeleteObject(br);
    if stroke.is_some() { DeleteObject(pen); }
}

unsafe fn paint(d: &Dlg, dc: H) {
    let full = Rect { l: 0, t: 0, r: d.cw, b: d.ch };
    let bg = CreateSolidBrush(BG);
    FillRect(dc, &full, bg);
    DeleteObject(bg);
    SetBkMode(dc, 1);

    let rad = sc(8, d.dpi);
    let old_f = SelectObject(dc, d.font_bold);
    SetTextColor(dc, LIGHT);
    let mut hr = d.lay.header;
    let title = wide("Sessions");
    DrawTextW(dc, title.as_ptr(), title.len() as i32 - 1, &mut hr, 0x24);
    SelectObject(dc, d.font_sm);
    SetTextColor(dc, ACCENT);
    let cur_lbl = wide(&format!("Active: {}", d.cur));
    DrawTextW(dc, cur_lbl.as_ptr(), cur_lbl.len() as i32 - 1, &mut hr, 0x26);

    for i in 0..VISIBLE_ROWS {
        let idx = d.scroll + i;
        let r = d.lay.rows[i];
        if idx >= d.entries.len() { break; }
        let e = &d.entries[idx];
        let is_sel = idx == d.sel;
        let is_hov = d.hover_row == Some(idx);
        let fill = if is_sel { CARD_SEL } else if is_hov { CARD_HOVER } else { CARD };
        let stroke = if is_sel { Some(PRIMARY) } else { Some(BORDER) };
        draw_rounded(dc, r, rad, fill, stroke);

        let is_active = e.name == d.cur;
        let is_run = is_active || e.running.is_some();
        let dot_sz = sc(7, d.dpi);
        let dot_x = r.l + sc(10, d.dpi);
        let dot_y = (r.t + r.b - dot_sz) / 2;
        draw_rounded(dc, Rect { l: dot_x, t: dot_y, r: dot_x + dot_sz, b: dot_y + dot_sz }, dot_sz, if is_run { ACCENT } else { DIM }, None);

        SelectObject(dc, if is_sel { d.font_bold } else { d.font });
        SetTextColor(dc, LIGHT);
        let mut nr = Rect { l: dot_x + dot_sz + sc(8, d.dpi), t: r.t, r: r.r - sc(74, d.dpi), b: r.b };
        let nw = wide(&e.name);
        DrawTextW(dc, nw.as_ptr(), nw.len() as i32 - 1, &mut nr, 0x8024);

        SelectObject(dc, d.font_sm);
        let (tag, col) = if is_active {
            ("ACTIVE", ACCENT)
        } else if let Some(ri) = &e.running {
            (if ri.mode == "native" { "NATIVE" } else { "WEB" }, PRIMARY_H)
        } else {
            ("OFF", DIM)
        };
        SetTextColor(dc, col);
        let mut tr = Rect { l: r.r - sc(72, d.dpi), t: r.t, r: r.r - sc(10, d.dpi), b: r.b };
        let tw = wide(tag);
        DrawTextW(dc, tw.as_ptr(), tw.len() as i32 - 1, &mut tr, 0x26);
    }

    if d.entries.len() > VISIBLE_ROWS {
        let total = d.entries.len();
        let bar_h = ((d.lay.list.b - d.lay.list.t) * VISIBLE_ROWS as i32 / total as i32).max(sc(18, d.dpi));
        let max_s = (total - VISIBLE_ROWS).max(1);
        let bar_t = d.lay.list.t + (d.lay.list.b - d.lay.list.t - bar_h) * d.scroll as i32 / max_s as i32;
        let sb = Rect { l: d.lay.list.r + sc(3, d.dpi), t: bar_t, r: d.lay.list.r + sc(6, d.dpi), b: bar_t + bar_h };
        draw_rounded(dc, sb, sc(3, d.dpi), DIM, None);
    }

    SelectObject(dc, d.font_sm);
    SetTextColor(dc, DIM);
    let mut lr = d.lay.label;
    let lbl = wide("Session name (for Rename, Duplicate, or New)");
    DrawTextW(dc, lbl.as_ptr(), lbl.len() as i32 - 1, &mut lr, 0x24);

    draw_rounded(dc, d.lay.edit_frame, sc(6, d.dpi), EDIT_BG, Some(BORDER));

    let mut sr = d.lay.status;
    let hint = if d.status.is_empty() { "Double-click a session to switch" } else { &d.status };
    SetTextColor(dc, if d.status_err { ERR_TXT } else { DIM });
    let sw = wide(hint);
    DrawTextW(dc, sw.as_ptr(), sw.len() as i32 - 1, &mut sr, 0x8024);

    let names = ["Switch", "New Window", "+ New", "Duplicate", "Rename", "Delete", "Shortcut", "Manager", "Data Folder..."];
    for (i, label) in names.iter().enumerate() {
        let r = d.lay.btns[i];
        let hov = d.hover_btn == Some(i);
        let (fill, stroke) = match i {
            0 => (if hov { PRIMARY_H } else { PRIMARY }, None),
            2 => (if hov { GREEN_H } else { GREEN_BTN }, None),
            5 => (if hov { DANGER_H } else { DANGER }, None),
            6..=8 => (if hov { CARD_HOVER } else { BG }, Some(BORDER)),
            _ => (if hov { CARD_SEL } else { CARD }, Some(BORDER)),
        };
        draw_rounded(dc, r, sc(7, d.dpi), fill, stroke);
        SelectObject(dc, if i < 6 { d.font_bold } else { d.font_sm });
        SetTextColor(dc, if i >= 6 && !hov { DIM } else { LIGHT });
        let mut br = r;
        let bw = wide(label);
        DrawTextW(dc, bw.as_ptr(), bw.len() as i32 - 1, &mut br, 0x25);
    }

    SelectObject(dc, old_f);
}

unsafe extern "system" fn proc(w: H, m: u32, a: usize, b: isize) -> isize {
    let Some(d) = dlg() else { return DefWindowProcW(w, m, a, b); };
    match m {
        0x000f => {
            let mut ps: Paint = std::mem::zeroed();
            let dc = BeginPaint(w, &mut ps);
            paint(d, dc);
            EndPaint(w, &ps);
            0
        }
        0x0014 => 1,
        0x0133 => {
            SetTextColor(a as H, LIGHT);
            SetBkColor(a as H, EDIT_BG);
            d.edit_brush
        }
        0x0200 => {
            let (x, y) = ((b & 0xffff) as i16 as i32, (b >> 16 & 0xffff) as i16 as i32);
            let (hr, hb) = hit_test(&d.lay, x, y, d.entries.len(), d.scroll);
            if hr != d.hover_row || hb != d.hover_btn {
                d.hover_row = hr;
                d.hover_btn = hb;
                InvalidateRect(w, std::ptr::null(), 0);
            }
            SetCursor(LoadCursorW(0, if hr.is_some() || hb.is_some() { 32649 } else { 32512 }));
            let mut tr = Track { size: std::mem::size_of::<Track>() as u32, flags: 2, wnd: w, time: 0 };
            TrackMouseEvent(&mut tr);
            0
        }
        0x02a3 => {
            if d.hover_row.is_some() || d.hover_btn.is_some() {
                d.hover_row = None;
                d.hover_btn = None;
                InvalidateRect(w, std::ptr::null(), 0);
            }
            0
        }
        0x0201 => {
            let (x, y) = ((b & 0xffff) as i16 as i32, (b >> 16 & 0xffff) as i16 as i32);
            let (hr, hb) = hit_test(&d.lay, x, y, d.entries.len(), d.scroll);
            if let Some(idx) = hr {
                select_row(d, idx);
            } else if let Some(btn) = hb {
                trigger_btn(d, btn);
            } else if inside(d.lay.edit_frame, x, y) && d.edit != 0 {
                SetFocus(d.edit);
            }
            0
        }
        0x0203 => {
            let (x, y) = ((b & 0xffff) as i16 as i32, (b >> 16 & 0xffff) as i16 as i32);
            let (hr, _) = hit_test(&d.lay, x, y, d.entries.len(), d.scroll);
            if let Some(idx) = hr {
                select_row(d, idx);
                trigger_btn(d, 0);
            }
            0
        }
        0x020a => {
            if d.entries.len() > VISIBLE_ROWS {
                let delta = (a >> 16) as i16;
                let max_s = d.entries.len() - VISIBLE_ROWS;
                if delta < 0 && d.scroll < max_s { d.scroll += 1; InvalidateRect(w, std::ptr::null(), 0); }
                if delta > 0 && d.scroll > 0 { d.scroll -= 1; InvalidateRect(w, std::ptr::null(), 0); }
            }
            0
        }
        0x0100 => {
            match a {
                0x1b => { d.done = true; DestroyWindow(w); return 0; }
                0x26 if d.sel > 0 => { select_row(d, d.sel - 1); return 0; }
                0x28 if d.sel + 1 < d.entries.len() => { select_row(d, d.sel + 1); return 0; }
                _ => {}
            }
            DefWindowProcW(w, m, a, b)
        }
        0x0010 => { d.done = true; DestroyWindow(w); 0 }
        _ => DefWindowProcW(w, m, a, b),
    }
}

pub fn open(owner: H, cur: &str, dpi: i32) -> Option<Ask> {
    let home = session::home_dir();
    let entries = session::list_in(&home);
    let sel = entries.iter().position(|e| e.name == cur).unwrap_or(0);
    let cw = sc(384, dpi);
    let ch = sc(420, dpi);
    let lay = layout(cw, ch, dpi);
    let style: u32 = 0x82c8_0000;
    let ex: u32 = 0x0000_0100;
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let cls = wide("TinydroidSessionsPopout");
        REG.call_once(|| {
            let wc = WndClass {
                size: std::mem::size_of::<WndClass>() as u32,
                style: 0x0008,
                f: proc,
                cx: 0, wx: 0, inst,
                icon: LoadIconW(inst, 1),
                cursor: LoadCursorW(0, 32512),
                back: 0, menu: 0,
                name: cls.as_ptr(),
                small: LoadIconW(inst, 1),
            };
            RegisterClassExW(&wc);
        });
        let mut fr = Rect { l: 0, t: 0, r: cw, b: ch };
        AdjustWindowRectEx(&mut fr, style, 0, ex);
        let (fw, fh) = (fr.r - fr.l, fr.b - fr.t);
        let mut own_r = Rect::default();
        GetWindowRect(owner, &mut own_r);
        let mut x = (own_r.l + own_r.r - fw) / 2;
        let mut y = (own_r.t + own_r.b - fh) / 2;
        let mut mi = [0i32; 10];
        mi[0] = 40;
        let mon = MonitorFromWindow(owner, 2);
        if mon != 0 && GetMonitorInfoW(mon, mi.as_mut_ptr()) != 0 {
            x = x.clamp(mi[5], (mi[7] - fw).max(mi[5]));
            y = y.clamp(mi[6], (mi[8] - fh).max(mi[6]));
        }
        let mk_font = |pt: i32, weight: i32| CreateFontW(-sc(pt, dpi), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr());
        let mut state = Box::new(Dlg {
            wnd: 0,
            edit: 0,
            dpi,
            cw,
            ch,
            lay,
            home,
            cur: cur.into(),
            entries,
            sel,
            scroll: sel.saturating_sub(VISIBLE_ROWS - 1),
            hover_row: None,
            hover_btn: None,
            status: String::new(),
            status_err: false,
            font: mk_font(14, 400),
            font_bold: mk_font(14, 600),
            font_sm: mk_font(12, 400),
            edit_brush: CreateSolidBrush(EDIT_BG),
            done: false,
            result: None,
        });
        D = &mut *state;
        let w = CreateWindowExW(ex, cls.as_ptr(), wide("Sessions").as_ptr(), style, x, y, fw, fh, owner, 0, inst, 0);
        if w == 0 {
            D = std::ptr::null_mut();
            DeleteObject(state.font);
            DeleteObject(state.font_bold);
            DeleteObject(state.font_sm);
            DeleteObject(state.edit_brush);
            return None;
        }
        state.wnd = w;
        let dwm = far("dwmapi.dll", c"DwmSetWindowAttribute");
        if dwm != 0 {
            let f: unsafe extern "system" fn(H, u32, *const i32, u32) -> i32 = std::mem::transmute(dwm);
            f(w, 20, &1, 4);
            f(w, 33, &2, 4);
        }
        let ei = state.lay.edit_inner;
        let edit = CreateWindowExW(0, wide("EDIT").as_ptr(), wide("").as_ptr(), 0x5000_0080, ei.l, ei.t, ei.r - ei.l, ei.b - ei.t, w, 101, inst, 0);
        state.edit = edit;
        if edit != 0 {
            SendMessageW(edit, 0x0030, state.font as usize, 1);
            SendMessageW(edit, 0x00c5, 40, 0);
            if let Some(e) = state.entries.get(state.sel) {
                let n = e.name.clone();
                set_edit_text(&state, &n);
            }
        }
        EnableWindow(owner, 0);
        ShowWindow(w, 5);
        SetForegroundWindow(w);
        if edit != 0 { SetFocus(edit); }
        let mut msg = Msg::default();
        while !state.done && IsWindow(w) != 0 && GetMessageW(&mut msg, 0, 0, 0) > 0 {
            if msg.msg == 0x0100 && msg.w == 0x1b {
                state.done = true;
                DestroyWindow(w);
                break;
            }
            if msg.msg == 0x0100 && msg.w == 0x0d {
                let typed = get_edit_text(&state);
                let changed = !typed.is_empty() && state.entries.get(state.sel).map_or(false, |e| e.name != typed);
                trigger_btn(&mut state, if changed { 4 } else { 0 });
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        EnableWindow(owner, 1);
        SetForegroundWindow(owner);
        D = std::ptr::null_mut();
        DeleteObject(state.font);
        DeleteObject(state.font_bold);
        DeleteObject(state.font_sm);
        DeleteObject(state.edit_brush);
        state.result
    }
}

fn desktop_dir() -> Result<std::path::PathBuf, String> {
    let f = far("shell32.dll", c"SHGetFolderPathW");
    if f != 0 {
        let f: unsafe extern "system" fn(H, i32, H, u32, *mut u16) -> i32 = unsafe { std::mem::transmute(f) };
        let mut buf = [0u16; 32768];
        if unsafe { f(0, 0x0010, 0, 0, buf.as_mut_ptr()) } == 0 {
            let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
            if n > 0 { return Ok(std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n]))); }
        }
    }
    std::env::var("USERPROFILE").map(|p| std::path::PathBuf::from(p).join("Desktop")).map_err(|_| "Desktop folder not found".into())
}

fn ps_quote(s: &str) -> String { s.replace('\'', "''") }

fn format_args(args: &[String]) -> String {
    args.iter().map(|a| if a.contains([' ', '\t', '"']) { format!("\"{}\"", a.replace('"', "\\\"")) } else { a.clone() }).collect::<Vec<_>>().join(" ")
}

pub fn create_desktop_shortcut_in(desktop: &std::path::Path, exe: &std::path::Path, session: &str, args: &[String]) -> Result<String, String> {
    let safe_name: String = session.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' ') { c } else { '_' }).collect();
    let lnk = desktop.join(format!("Tinydroid ({safe_name}).lnk"));
    let target = exe.to_string_lossy();
    let workdir = exe.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let arg_str = format_args(args);
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; $s = $ws.CreateShortcut('{}'); $s.TargetPath = '{}'; $s.Arguments = '{}'; $s.WorkingDirectory = '{}'; $s.Description = 'Tinydroid session {}'; $s.Save()",
        ps_quote(&lnk.to_string_lossy()),
        ps_quote(&target),
        ps_quote(&arg_str),
        ps_quote(&workdir),
        ps_quote(session),
    );
    use std::os::windows::process::CommandExt;
    let st = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(0x0800_0000)
        .status()
        .map_err(|e| e.to_string())?;
    if !st.success() || !lnk.is_file() { return Err("failed to write .lnk shortcut".into()); }
    Ok(lnk.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| lnk.to_string_lossy().into_owned()))
}

pub fn create_desktop_shortcut(session: &str, args: &[String]) -> Result<String, String> {
    let desktop = desktop_dir()?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    create_desktop_shortcut_in(&desktop, &exe, session, args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popout_layout_invariants_across_dpi() {
        for dpi in [96, 120, 144, 192] {
            let (cw, ch) = (sc(384, dpi), sc(420, dpi));
            let l = layout(cw, ch, dpi);
            assert!(l.header.b <= l.list.t);
            for i in 0..VISIBLE_ROWS {
                let r = l.rows[i];
                assert!(r.l >= 0 && r.r <= cw && r.b > r.t);
                if i + 1 < VISIBLE_ROWS { assert!(r.b <= l.rows[i + 1].t); }
                assert_eq!(hit_test(&l, (r.l + r.r) / 2, (r.t + r.b) / 2, 10, 2), (Some(2 + i), None));
            }
            assert!(l.list.b < l.label.t && l.label.b <= l.edit_frame.t);
            assert!(l.edit_inner.l > l.edit_frame.l && l.edit_inner.r < l.edit_frame.r && l.edit_inner.b > l.edit_inner.t);
            assert!(l.edit_frame.b <= l.status.t && l.status.b <= l.btns[0].t);
            for i in 0..BTN_COUNT {
                let a = l.btns[i];
                assert!(a.l >= 0 && a.r <= cw && a.t >= 0 && a.b <= ch && a.r > a.l && a.b > a.t, "dpi={dpi} btn={i} {a:?}");
                assert_eq!(hit_test(&l, (a.l + a.r) / 2, (a.t + a.b) / 2, 10, 0), (None, Some(i)));
                for j in (i + 1)..BTN_COUNT {
                    let b = l.btns[j];
                    let overlap = a.l < b.r && b.l < a.r && a.t < b.b && b.t < a.b;
                    assert!(!overlap, "dpi={dpi} btn {i} overlaps btn {j}");
                }
            }
        }
    }

    #[test]
    fn popout_offscreen_render_and_actions() {
        let root = std::env::temp_dir().join(format!("tinydroid-popout-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("devices")).unwrap();
        session::create_in(&root, "battle-cats").unwrap();
        session::create_in(&root, "default").unwrap();
        session::create_in(&root, "dislyte-acc").unwrap();
        let dpi = 120;
        let (cw, ch) = (sc(384, dpi), sc(420, dpi));
        let lay = layout(cw, ch, dpi);
        let mk_font = |pt: i32, w: i32| unsafe { CreateFontW(-sc(pt, dpi), 0, 0, 0, w, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr()) };
        let entries = vec![
            session::Entry { name: "battle-cats".into(), running: None },
            session::Entry { name: "default".into(), running: None },
            session::Entry { name: "dislyte-acc".into(), running: Some(session::RunInfo { pid: 99999, mode: "native".into(), screen: 0, adb: 5705 }) },
        ];
        let mut d = Dlg {
            wnd: 0, edit: 0, dpi, cw, ch, lay, home: root.clone(), cur: "default".into(),
            entries, sel: 1, scroll: 0, hover_row: Some(0), hover_btn: Some(3),
            status: String::new(), status_err: false,
            font: mk_font(14, 400), font_bold: mk_font(14, 600), font_sm: mk_font(12, 400),
            edit_brush: unsafe { CreateSolidBrush(EDIT_BG) }, done: false, result: None,
        };
        unsafe {
            let sdc = GetDC(0);
            let dc = CreateCompatibleDC(sdc);
            ReleaseDC(0, sdc);
            let bmi = Bmi { size: 40, w: cw, h: -ch, planes: 1, bits: 32, comp: 0, image: 0, xp: 0, yp: 0, used: 0, imp: 0, mask: [0; 3] };
            let mut px = 0usize;
            let bmp = CreateDIBSection(dc, &bmi, 0, &mut px, 0, 0);
            assert!(bmp != 0 && px != 0);
            let old = SelectObject(dc, bmp);
            paint(&d, dc);
            GdiFlush();
            let buf = std::slice::from_raw_parts(px as *const u32, (cw * ch) as usize);
            let unique_in = |r: Rect| -> usize {
                let mut s = std::collections::HashSet::new();
                for y in r.t.max(0)..r.b.min(ch) {
                    for x in r.l.max(0)..r.r.min(cw) { s.insert(buf[(y * cw + x) as usize] & 0x00ff_ffff); }
                }
                s.len()
            };
            assert!(unique_in(lay.header) >= 3);
            for i in 0..3 { assert!(unique_in(lay.rows[i]) >= 3, "row {i} blank"); }
            assert!(unique_in(lay.edit_frame) >= 2);
            for i in 0..BTN_COUNT { assert!(unique_in(lay.btns[i]) >= 2, "btn {i} blank"); }
            if let Ok(path) = std::env::var("TINYDROID_POPOUT_BMP") {
                let mut out = Vec::with_capacity(54 + (cw * ch * 4) as usize);
                let sz = (54 + cw * ch * 4) as u32;
                out.extend_from_slice(b"BM");
                out.extend_from_slice(&sz.to_le_bytes());
                out.extend_from_slice(&0u32.to_le_bytes());
                out.extend_from_slice(&54u32.to_le_bytes());
                out.extend_from_slice(&40u32.to_le_bytes());
                out.extend_from_slice(&cw.to_le_bytes());
                out.extend_from_slice(&(-ch).to_le_bytes());
                out.extend_from_slice(&1u16.to_le_bytes());
                out.extend_from_slice(&32u16.to_le_bytes());
                out.extend_from_slice(&[0u8; 24]);
                out.extend_from_slice(std::slice::from_raw_parts(px as *const u8, (cw * ch * 4) as usize));
                let _ = std::fs::write(path, out);
            }
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
            trigger_btn(&mut d, 3);
            assert_eq!(d.result, Some(Ask::DuplicateSession("default".into(), "default-1".into())));
            d.done = false; d.result = None;
            trigger_btn(&mut d, 2);
            assert_eq!(d.result, Some(Ask::NewSession(Some("session-1".into()))));
            d.done = false; d.result = None;
            trigger_btn(&mut d, 0);
            assert_eq!(d.result, Some(Ask::SwitchSession("default".into(), false)));
            d.done = false; d.result = None;
            trigger_btn(&mut d, 1);
            assert_eq!(d.result, Some(Ask::SwitchSession("default".into(), true)));
            let inst = GetModuleHandleW(std::ptr::null());
            let edit = CreateWindowExW(0, wide("EDIT").as_ptr(), wide("").as_ptr(), 0x0080, 0, 0, 200, 24, 0, 0, inst, 0);
            assert!(edit != 0);
            d.edit = edit;
            set_edit_text(&d, "default");
            d.done = false; d.result = None;
            trigger_btn(&mut d, 4);
            assert!(d.result.is_none() && !d.done && !d.status_err);
            set_edit_text(&d, "bad name!");
            trigger_btn(&mut d, 4);
            assert!(d.result.is_none() && d.status_err);
            set_edit_text(&d, "battle-cats");
            trigger_btn(&mut d, 4);
            assert!(d.result.is_none() && d.status_err);
            set_edit_text(&d, "Default");
            trigger_btn(&mut d, 4);
            assert_eq!(d.result, Some(Ask::RenameSession("default".into(), "Default".into())));
            d.done = false; d.result = None;
            set_edit_text(&d, "my-clone");
            trigger_btn(&mut d, 3);
            assert_eq!(d.result, Some(Ask::DuplicateSession("default".into(), "my-clone".into())));
            d.done = false; d.result = None;
            set_edit_text(&d, "fresh-acc");
            trigger_btn(&mut d, 2);
            assert_eq!(d.result, Some(Ask::NewSession(Some("fresh-acc".into()))));
            d.sel = 2;
            d.done = false; d.result = None;
            set_edit_text(&d, "dislyte-2");
            trigger_btn(&mut d, 4);
            assert!(d.result.is_none() && d.status_err);
            d.done = false; d.result = None;
            trigger_btn(&mut d, 6);
            assert_eq!(d.result, Some(Ask::SessionShortcut("dislyte-acc".into())));
            d.done = false; d.result = None;
            trigger_btn(&mut d, 7);
            assert_eq!(d.result, Some(Ask::OpenManager));
            d.done = false; d.result = None;
            trigger_btn(&mut d, 8);
            assert_eq!(d.result, Some(Ask::ChangeHome));
            DestroyWindow(edit);
            DeleteObject(d.font);
            DeleteObject(d.font_bold);
            DeleteObject(d.font_sm);
            DeleteObject(d.edit_brush);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_shortcut_creates_valid_lnk() {
        let base = std::env::temp_dir().join(format!("td-lnk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let exe = std::env::current_exe().unwrap();
        let name = create_desktop_shortcut_in(&base, &exe, "my-game", &["--session".into(), "my-game".into()]).unwrap();
        assert_eq!(name, "Tinydroid (my-game).lnk");
        let meta = std::fs::metadata(base.join(&name)).unwrap();
        assert!(meta.len() > 64, "shortcut file unexpectedly small: {}", meta.len());
        let _ = std::fs::remove_dir_all(&base);
    }
}
