//! The device in a window of its own: picture, mouse, wheel, keys, and files that are dropped on it.
//! There is one window, so its state is static; everything runs on the thread of the device.
use super::api::*;
use super::{carry, one};
use tinydroid_core::gfx::geom::IRect;
use tinydroid_core::machine::Machine;
use tinydroid_core::tr;
use tinydroid_core::vm::Sheets;
use std::time::{Duration, Instant};

/// What the window wants from the program
#[derive(Debug, Clone, PartialEq)]
pub enum Ask { Install(String), Say(String), Link(String), Home, Net, Fps(u32), Turn, Meter, Full(bool), Game(&'static str), Keymap, Volume(u8, bool), Shot, ShotDir, BgPrefs(bool, bool), BgState(bool), Update, SwitchSession(String, bool), NewSession(Option<String>), DuplicateSession(String, String), RenameSession(String, String), DeleteSession(String), SessionShortcut(String), OpenManager, ChangeHome, Close }
enum In { Touch(i32, f32, f32), /* where the mouse is, how far to go, whether that is a notch of a wheel */ Wheel(f32, f32, f32, f32, bool), /* down or up, code, shift and the like */ Key(bool, i32, i32), /* down or up, keymap mouse code (831..835) */ MouseBtn(bool, i32), Text(String), /* what an input method is working on */ Half(String) }
struct State {
    wnd: H, tick: H, dev: (i32, i32), dots: i32, bar: i32, side: i32, client: (i32, i32), at: Rect,
    input: Vec<In>, asks: Vec<Ask>, down: bool, hover: i32, press: i32, high: u16,
    whole: bool, need: Option<Instant>, came: Option<Instant>, alone: Option<Instant>, parts: carry::Parts, again: Rect,
    when: i64, about: bool,
    net: bool, muted: bool, vol: u8, last_vol: u8, vol_wnd: H, vol_drag: bool, vol_hover_mute: bool, vol_closed: Option<Instant>, rot_wnd: H, rot_hover: i32, collapsed: bool, anim: bool, side_anim: f32, update_sha: Option<String>, session: String, fps: u32, shown: bool, old: H, font: H, leaving: bool, closing: bool, modal: bool, busy: bool,
    btn_at: [Option<Instant>; (BOTTOM + SIDE_BTNS) as usize],
    turn: Option<*mut dyn FnMut() -> u64>, helper: H, first: Option<Instant>, drawn: bool, next: H,
    place: Rect,
    big: bool, wish: bool, up: bool, back: Rect,
    later: Option<(i32, i32)>, phys_rot: u8, topmost: bool, bg_mute: bool, bg_throttle: bool, bg_away: bool, zoom: f32, wide: bool, askew: bool,
    held: Vec<(usize, i32)>, half: bool, caret: [i32; 4], typing: bool, mute: bool,
    game: bool, how: u8, mouse: (i32, i32), moved: Option<Instant>, gone: bool,
}
static mut S: State = State {
    wnd: 0, tick: 0, dev: (0, 0), dots: 320, bar: 30, side: 36, client: (0, 0), at: Rect { l: 0, t: 0, r: 0, b: 0 }, input: Vec::new(), asks: Vec::new(), down: false, hover: -1, press: -1, high: 0,
    whole: false, need: None, came: None, alone: None, parts: carry::Parts::NONE, again: Rect { l: 0, t: 0, r: 0, b: 0 }, when: 0, about: true,
    net: true, muted: false, vol: 100, last_vol: 100, vol_wnd: 0, vol_drag: false, vol_hover_mute: false, vol_closed: None, rot_wnd: 0, rot_hover: -1, collapsed: false, anim: true, side_anim: 1.0, update_sha: None, session: String::new(), fps: 0, shown: false, old: 0, font: 0, leaving: false, closing: false, modal: false, busy: false, btn_at: [None; (BOTTOM + SIDE_BTNS) as usize], turn: None, helper: 0, first: None, drawn: false, next: 0, place: Rect { l: 0, t: 0, r: 0, b: 0 },
    big: false, wish: false, up: false, back: Rect { l: 0, t: 0, r: 0, b: 0 }, later: None, phys_rot: 0, topmost: false, bg_mute: false, bg_throttle: false, bg_away: false, zoom: 1., wide: false, askew: false, held: Vec::new(), half: false, caret: [0; 4], typing: false, mute: false, game: false, how: 0, mouse: (0, 0), moved: None, gone: false,
};
#[allow(static_mut_refs)]
fn s() -> &'static mut State { unsafe { &mut S } }
/// Its windows are told from those of other devices by the folder
pub fn class() -> String { format!("Manydroid-{:016x}", super::one::mark()) }
const STYLE: u32 = 0x02cf_0000; // a normal window; what lies in it is left alone (gl.rs)
const DARK: u32 = 0x1c0f0a;
const LIGHT: u32 = 0xffe7db;
const DIM: u32 = 0x8f7d6b;
const LIT: u32 = 0x5c3a24;
const PRESS: u32 = 0x7a4d30;
const SEP: u32 = 0x453226;
const ACCENT: u32 = 0x50d860;
const ANIM_TIMER: usize = 9;
const ROT_CLOSE_TIMER: usize = 10;
/// The successor shows itself: this process is not needed any more.
const GONE: u32 = 0x8001;

/// Before anything asks for sizes: pixels are pixels.
pub fn aware() { unsafe { let f = far("user32.dll", c"SetProcessDpiAwarenessContext"); if f != 0 { let f: unsafe extern "system" fn(isize) -> i32 = std::mem::transmute(f); f(-4); } } }
fn dpi() -> i32 { unsafe { let d = GetDC(0); let v = GetDeviceCaps(d, 88); ReleaseDC(0, d); v.max(96) } }
fn frame(w: i32, h: i32) -> (i32, i32) { let mut r = Rect { l: 0, t: 0, r: w, b: h }; unsafe { AdjustWindowRectEx(&mut r, STYLE, 0, 0x10); } (r.r - r.l, r.b - r.t) }
/// The biggest usual screen that fits on this one without scaling: width, height, dots per inch
pub fn fit() -> (i32, i32, i32) {
    let mut a = Rect::default();
    unsafe { SystemParametersInfoW(0x30, 0, &mut a, 0); }
    let bar = 30 * dpi() / 96;
    let side = 36 * dpi() / 96;
    let l = [(720, 1280, 320), (600, 1066, 266), (540, 960, 240), (480, 854, 213), (432, 768, 192)];
    l.into_iter().find(|s| { let (w, h) = frame(s.0 + side, s.1 + bar); w <= a.r - a.l && h <= a.b - a.t }).unwrap_or((360, 640, 160))
}
/// Does a picture of this size have to grow a lot to fill the monitor?
pub fn grows(w: i32, h: i32) -> bool { unsafe { GetSystemMetrics(0) * 5 >= w * 6 && GetSystemMetrics(1) * 5 >= h * 6 } }
/// The biggest usual screen that this monitor can show pixel by pixel, lying on its side, if that is more than what fits into a window
pub fn most() -> Option<(i32, i32, i32)> {
    let (w, h) = unsafe { (GetSystemMetrics(0), GetSystemMetrics(1)) };
    [(1080, 1920, 480), (900, 1600, 400), (720, 1280, 320)].into_iter().find(|s| s.1 <= w.max(h) && s.0 <= w.min(h)).filter(|s| s.0 > fit().0)
}
/// Usual screens, held upright: pixels, and how many of them there are in an inch
const USUAL: [(i32, i32, i32); 7] = [(432, 768, 192), (480, 854, 213), (540, 960, 240), (600, 1066, 266), (720, 1280, 320), (900, 1600, 400), (1080, 1920, 480)];
/// The smallest of them that hardly has to grow to be n pixels wide
fn enough(n: i32) -> (i32, i32, i32) { USUAL.into_iter().find(|s| s.0 * 20 >= n * 19).unwrap_or(USUAL[USUAL.len() - 1]) }
/// The one below this one, if it still has more pixels than what `fit` says
pub fn less(n: i32) -> Option<(i32, i32, i32)> { USUAL.into_iter().rev().find(|s| s.0 < n).filter(|s| s.0 > fit().0) }
/// The same for the window that this one follows, if it was maximized or somebody has made it bigger: more than what `fit` says. `lies`: the device will lie on its side. A
/// maximized window stays as it is then, any other one turns with it.
pub fn shows(lies: bool) -> Option<(i32, i32, i32)> {
    let o = s().old;
    unsafe {
        // (one without a title fills the monitor, which this one will not do)
        if o == 0 || IsIconic(o) != 0 || GetWindowLongPtrW(o, -16) & 0xc0_0000 == 0 { return None; }
        let mut r = Rect::default();
        GetClientRect(o, &mut r);
        let (w, h) = (r.r - 36 * dpi() / 96, r.b - 30 * dpi() / 96);
        let n = if IsZoomed(o) == 0 { w.min(h) } else if lies { h.min(w * 9 / 16) } else { w.min(h * 9 / 16) };
        Some(enough(n)).filter(|x| x.0 > fit().0)
    }
}
/// Does the window show a picture that has grown so much that one sees it, and would another number of pixels help?
pub fn coarse() -> bool { let t = s(); let (n, d) = ((t.at.r - t.at.l).min(t.at.b - t.at.t), t.dev.0.min(t.dev.1)); t.shown && !t.big && n * 5 >= d * 6 && enough(n).0 > d }
/// Where the data is if nobody can write beside the program
pub fn elsewhere(local: &str) -> String { format!("{local}\\Tinydroid") }
pub fn inherit(old: H) { if unsafe { IsWindow(old) } != 0 { s().old = old; } }
/// Make the window. It shows up with the first picture.
pub fn open(w: i32, h: i32, net: bool) {
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let name = wide(&class());
        let icon = LoadIconW(inst, 1);
        let c = WndClass { size: std::mem::size_of::<WndClass>() as u32, style: 0, f: message, cx: 0, wx: 0, inst, icon, cursor: LoadCursorW(0, 32512), back: 0, menu: 0, name: name.as_ptr(), small: icon };
        RegisterClassExW(&c);
        let t = s();
        t.dev = (w, h);
        t.net = net;
        t.bar = 30 * dpi() / 96;
        t.side = 36 * dpi() / 96;
        t.tick = CreateWaitableTimerExW(0, 0, 2, 0x1f_0003);
        if t.tick == 0 { t.tick = CreateWaitableTimerExW(0, 0, 0, 0x1f_0003); }
        let edge = frame(0, 0);
        let (fw, fh) = frame(w + t.side, h + t.bar);
        let mut a = Rect::default();
        SystemParametersInfoW(0x30, 0, &mut a, 0);
        let k = ((a.b - a.t - edge.1 - t.bar) as f32 / h as f32).min((a.r - a.l - edge.0 - t.side) as f32 / w as f32).min(1.).max(0.1);
        let (fw, fh) = if k < 1. { frame((w as f32 * k).round() as i32 + t.side, (h as f32 * k).round() as i32 + t.bar) } else { (fw, fh) };
        t.zoom = k;
        t.wnd = CreateWindowExW(0x10, name.as_ptr(), name.as_ptr(), STYLE, (a.l + a.r - fw) / 2, (a.t + a.b - fh) / 2, fw, fh, 0, 0, inst, 0);
        ime(false);
        let f = far("dwmapi.dll", c"DwmSetWindowAttribute");
        if f != 0 { let f: unsafe extern "system" fn(H, u32, *const i32, u32) -> i32 = std::mem::transmute(f); f(t.wnd, 20, &1, 4); f(t.wnd, 3, &1, 4); }
    }
}
/// Where the bar begins. When the window fills the monitor there is none, unless the mouse asks for it at the lower edge.
fn bar_top() -> i32 { let t = s(); t.client.1 - if t.big && !t.up { 0 } else { t.bar } }
fn side_w_for(side: i32, anim_pos: f32, big: bool, up: bool) -> i32 {
    if big && !up { return 0; }
    let min_w = (side / 2).max(18);
    (min_w as f32 + (side - min_w) as f32 * anim_pos.clamp(0.0, 1.0)).round() as i32
}
fn side_w() -> i32 { let t = s(); side_w_for(t.side, t.side_anim, t.big, t.up) }
fn side_left() -> i32 { let t = s(); t.client.0 - side_w() }
/// The monitor that shows this window: all of it, or without the bar of tasks.
unsafe fn monitor_of(w: H, all: bool) -> Rect { let mut i = [0i32; 10]; i[0] = 40; if GetMonitorInfoW(MonitorFromWindow(w, 2), i.as_mut_ptr()) == 0 { let mut a = Rect::default(); SystemParametersInfoW(0x30, 0, &mut a, 0); return a; } let k = if all { 1 } else { 5 }; Rect { l: i[k], t: i[k + 1], r: i[k + 2], b: i[k + 3] } }
fn phys_size(dev: (i32, i32), rot: u8) -> (i32, i32) {
    if rot & 1 != 0 { (dev.1, dev.0) } else { dev }
}
/// Give the window the shape of the device, around the middle of `r` and as far as there is room on the monitor.
unsafe fn shape(r: Rect) {
    let t = s();
    let a = monitor_of(t.wnd, false);
    let d = phys_size(t.dev, t.phys_rot);
    let (w, h) = (d.0 as f32, d.1 as f32);
    let edge = frame(0, 0);
    let sw = side_w();
    let k = t.zoom.min((a.r - a.l - edge.0 - sw) as f32 / w).min((a.b - a.t - edge.1 - t.bar) as f32 / h).max(0.1);
    let (fw, fh) = frame((w * k).round() as i32 + sw, (h * k).round() as i32 + t.bar);
    let x = ((r.l + r.r - fw) / 2).min(a.r - fw).max(a.l);
    let y = ((r.t + r.b - fh) / 2).min(a.b - fh).max(a.t);
    SetWindowPos(t.wnd, 0, x, y, fw, fh, 0x14);
    layout();
}
/// The device was turned.
pub fn turned(w: i32, h: i32) { s().later = Some((w, h)); }
/// Here is the first picture since then: what there was before has another shape.
unsafe fn follow() {
    let t = s();
    let Some(d) = t.later.take() else { return };
    if d == t.dev { return; }
    t.dev = d;
    super::gl::hide();
    super::vk::hide();
    carry::free();
    t.whole = false;
    t.again = Rect::default();
    if !t.shown { return; }
    if !t.big && IsZoomed(t.wnd) == 0 && IsIconic(t.wnd) == 0 { let mut r = Rect::default(); GetWindowRect(t.wnd, &mut r); shape(r); }
    layout();
    InvalidateRect(t.wnd, std::ptr::null(), 0);
}
unsafe fn reset_cursor() {
    let t = s();
    t.gone = false;
    t.moved = Some(Instant::now());
    SetCursor(LoadCursorW(0, 32512));
}
/// The whole monitor for the picture, or a window again. The device stays as it is.
unsafe fn fill(on: bool) {
    let t = s();
    if t.big == on { return; }
    if on {
        GetWindowRect(t.wnd, &mut t.back);
        (t.big, t.up) = (true, false);
        let m = monitor_of(t.wnd, true);
        SetWindowLongPtrW(t.wnd, -16, 0x8200_0000 | if t.shown { 0x1000_0000 } else { 0 });
        SetWindowPos(t.wnd, 0, m.l, m.t, m.r - m.l, m.b - m.t, 0x20);
    } else {
        t.big = false;
        SetWindowLongPtrW(t.wnd, -16, STYLE as isize | 0x1000_0000);
        let b = t.back;
        SetWindowPos(t.wnd, 0, b.l, b.t, b.r - b.l, b.b - b.t, 0x24);
        // it may have been turned meanwhile
        let d = phys_size(t.dev, t.phys_rot);
        if (b.r - b.l > b.b - b.t) != (d.0 > d.1) { shape(b); }
        reset_cursor();
    }
    layout();
    InvalidateRect(t.wnd, std::ptr::null(), 0);
}
/// As it was left the last time this app ran
pub fn full(on: bool) { let t = s(); if t.shown { unsafe { fill(on); } } else { t.wish = on; } }
pub fn typing(on: bool) { let t = s(); t.typing = on; if on { release(); } unsafe { settle(false); ime(on) } }
// ---- input methods: Windows shows their lists of words, what they work on stands in the app ----
macro_rules! imm { ($n:expr, $($t:ty),*) => {{ let f = far("imm32.dll", $n); if f == 0 { None } else { Some(std::mem::transmute::<usize, unsafe extern "system" fn($($t),*) -> isize>(f)) } }} }
/// Without a field for text the keys belong to the app: an input method would keep them.
unsafe fn ime(on: bool) {
    let w = s().wnd;
    if w == 0 { return; }
    if let Some(f) = imm!(c"ImmAssociateContextEx", H, H, u32) { f(w, 0, if on { 0x10 } else { 0 }); }
}
/// Something with the context of the window
unsafe fn with(f: impl FnOnce(H)) {
    let w = s().wnd;
    let (Some(get), Some(back)) = (imm!(c"ImmGetContext", H), imm!(c"ImmReleaseContext", H, H)) else { return };
    let c = get(w) as H;
    if c != 0 { f(c); back(w, c); }
}
/// It is to end what it works on: that stays as it is, or goes.
unsafe fn settle(keep: bool) { if !s().half { return; } with(|c| if let Some(f) = imm!(c"ImmNotifyIME", H, u32, u32, u32) { f(c, 0x15, if keep { 1 } else { 4 }, 0); }); }
/// 8: what it works on, 0x800: what has come out of it
unsafe fn worded(what: u32) -> String {
    let mut v = vec![];
    with(|c| if let Some(f) = imm!(c"ImmGetCompositionStringW", H, u32, *mut u16, u32) {
        let n = f(c, what, std::ptr::null_mut(), 0) as i32;
        if n > 0 { v.resize(n as usize / 2, 0u16); f(c, what, v.as_mut_ptr(), n as u32); }
    });
    String::from_utf16_lossy(&v)
}
/// Where the caret is, in points of the device: the list of words opens below it.
pub fn caret(l: i32, t: i32, r: i32, b: i32) { s().caret = [l, t, r, b]; unsafe { beside() } }
unsafe fn beside() {
    let t = s();
    let x = |v: i32| t.at.l + (v as i64 * (t.at.r - t.at.l) as i64 / t.dev.0.max(1) as i64) as i32;
    let y = |v: i32| t.at.t + (v as i64 * (t.at.b - t.at.t) as i64 / t.dev.1.max(1) as i64) as i32;
    let [l, u, r, b] = t.caret;
    // a view that is not a field for text (a web page) does not say where in it one writes: that is where somebody has tapped
    let q = if (b - u) * 160 > 96 * t.dots { Rect { l: t.mouse.0, t: t.mouse.1 - 12, r: t.mouse.0 + 1, b: t.mouse.1 + 12 } } else { Rect { l: x(l), t: y(u), r: x(r).max(x(l) + 1), b: y(b).max(y(u) + 1) } };
    with(|c| {
        // CANDIDATEFORM: the list, CFS_EXCLUDE (it leaves this rectangle free), a point, the rectangle; COMPOSITIONFORM: CFS_FORCE_POSITION and the same
        if let Some(f) = imm!(c"ImmSetCandidateWindow", H, *const [i32; 8]) { f(c, &[0, 0x80, q.l, q.b, q.l, q.t, q.r, q.b]); }
        if let Some(f) = imm!(c"ImmSetCompositionWindow", H, *const [i32; 7]) { f(c, &[0x20, q.l, q.t, q.l, q.t, q.r, q.b]); }
    });
}
/// Mode for games: is it on, and what was chosen
pub fn game(on: bool) { s().game = on; }
pub fn playing() -> bool { s().game }
fn layout() {
    let t = s();
    let mut r = Rect::default();
    unsafe { GetClientRect(t.wnd, &mut r); }
    t.client = (r.r, r.b);
    t.at = inside((if t.big { t.client.0 } else { side_left() }, if t.big { t.client.1 } else { bar_top() }), phys_size(t.dev, t.phys_rot));
    super::gl::sync_rect(t.at);
}
/// Where a device of this size is seen in so much room
fn inside((cw, ch): (i32, i32), (w, h): (i32, i32)) -> Rect {
    let ch = ch.max(1);
    // a few pixels more than needed are no reason to scale
    let k = (cw as f32 / w as f32).min(ch as f32 / h as f32);
    let (aw, ah) = if k >= 1. && k < 1.02 { (w, h) } else { ((w as f32 * k).round() as i32, (h as f32 * k).round() as i32) };
    let (l, y) = ((cw - aw) / 2, (ch - ah) / 2);
    Rect { l, t: y, r: l + aw, b: y + ah }
}
/// The same for the window of another process, which does not fill the monitor (check.rs presses there)
pub fn seen(w: H, dev: (i32, i32)) -> Rect { let mut r = Rect::default(); unsafe { GetClientRect(w, &mut r); } inside((r.r - 36 * dpi() / 96, r.b - 30 * dpi() / 96), dev) }
/// Does the picture fit as it is? Otherwise it is scaled, and that needs all of it.
fn fits() -> bool { let t = s(); t.phys_rot == 0 && (t.at.r - t.at.l, t.at.b - t.at.t) == t.dev }
/// The way from the sheet into the window, for this part of the picture or all of it
fn fullscreen_cut(client: (i32, i32), bt: i32, sl: i32, big: bool, up: bool) -> [Rect; 2] {
    if big && up { [Rect { l: 0, t: bt, r: client.0, b: client.1 }, Rect { l: sl, t: 0, r: client.0, b: bt }] } else { [Rect::default(); 2] }
}
fn job(parts: Option<carry::Parts>) -> carry::Job {
    let t = s();
    let cut = fullscreen_cut(t.client, bar_top(), side_left(), t.big, t.up);
    carry::Job { wnd: t.wnd, parts: parts.unwrap_or(carry::Parts::of(IRect::new(0, 0, t.dev.0, t.dev.1))), at: t.at, cut, whole: t.game, rot: t.phys_rot }
}
/// How the last `n` pictures came into the window, for the log; 0: from now on
pub fn way(n: u32) -> String {
    let (c, ms, work, most, early) = carry::cost();
    if n == 0 || c == 0 { return String::new(); }
    let a = s().at;
    format!(" in a window of {}x{}, copied {c}x in {ms:.1} ms (processor {work:.1}, {most:.0} at most), waited {early:.1} ms for its time{}", a.r - a.l, a.b - a.t, monitor().map_or(String::new(), |m| format!(", monitor {:.0} Hz", 1e9 / m.1 as f64)))
}
/// Where the picture is, for whoever draws it alone. A game that turns the device goes on like that, and its picture is the first one of the new shape: nothing comes through
/// `kept` or `show` then
pub fn place() -> Option<(H, Rect)> { let t = s(); if t.later.is_some() { unsafe { follow(); } } if t.shown && !t.leaving && t.at.r > t.at.l && t.at.b > t.at.t { Some((t.wnd, t.at)) } else { None } }
/// The graphics card has drawn a picture there by itself: something moves, only that no sheet is needed for it
pub fn drew() { s().alone = Some(Instant::now()); super::quick(true); }
/// The window itself, 0 without one
pub fn handle() -> H { s().wnd }
/// Width and height of the device, and dots per inch
pub fn device() -> (i32, i32, i32) { let t = s(); (t.dev.0, t.dev.1, t.dots) }
pub fn dots(n: i32) { s().dots = n; }
/// Can the window take a picture? One that nobody sees need not be drawn.
pub fn ready() -> bool { let t = s(); !t.leaving && (!t.shown || unsafe { IsIconic(t.wnd) } == 0) }
/// Memory for the next picture. The window keeps what is in it. So a sheet is needed only as long as something moves, or if the window has another size than the device,
/// or until it is there. Without one parts come through `show`.
pub fn kept(w: i32, h: i32, moving: bool) -> Option<Sheets> {
    super::gl::hide();
    super::vk::hide();
    let t = s();
    if t.later.is_some() { unsafe { follow(); } }
    if (w, h) != t.dev { return None; }
    // small things that change all the time move, too, and have their time (`hold`)
    let moving = t.came.replace(Instant::now()).is_some_and(|c| c.elapsed() < Duration::from_millis(100)) || moving;
    if !carry::there() { t.whole = false; if !moving && t.shown && fits() { return None; } }
    if moving || !carry::there() { t.need = Some(Instant::now()); }
    if moving { super::quick(true); }
    let (to, last) = carry::begin(t.dev)?;
    Some(Sheets { to: to as *mut u8, last: if t.whole && last != 0 { Some(last as *const u8) } else { None }, stride: w as usize * 4, turned: true })
}
/// All of it is there, and this has changed.
pub fn there(changed: &[IRect]) {
    let t = s();
    t.whole = true;
    let mut p = carry::Parts::NONE;
    for r in changed { p.add(*r); }
    if t.shown { carry::go(job(Some(p)), t.when); }
}
/// New lines of the picture, where there is no sheet. (With 16 bits for each pixel there may be one: it gets them, and what has changed is copied from there when
/// all of it is done.)
pub fn show(all: &IRect, part: &IRect, px: &[u8], stride: usize, more: bool) {
    super::gl::hide();
    super::vk::hide();
    let t = s();
    if t.later.is_some() { unsafe { follow(); } }
    let (w, h) = t.dev;
    let last = part.b == all.b && !more;
    if !carry::there() {
        if stride >= part.w() as usize * 4 && t.shown && fits() { carry::small(&job(None), t.dev, part, px, stride); return; }
        t.whole = false;
        // the rest of it, too
        if !t.shown || !fits() { t.again = Rect { l: 0, t: 0, r: w, b: h }; }
    }
    if !carry::lines((w, h), part, px, stride) || part.b < all.b { return; }
    t.parts.add(*all);
    if !last { return; }
    let parts = std::mem::replace(&mut t.parts, carry::Parts::NONE);
    t.need = Some(Instant::now());
    super::quick(true);
    if parts.all().contains(&IRect::new(0, 0, w, h)) { t.whole = true; }
    if t.shown && (t.whole || fits()) { carry::go(job(Some(parts)), t.when); }
}
const BOTTOM: i32 = 2;
const SIDE_BTNS: i32 = 8;
const BTN_BACK: i32 = 0;
const BTN_HOME: i32 = 1;
const BTN_TOGGLE: i32 = 2;
const BTN_SESSIONS: i32 = 3;
const BTN_KEYMAP: i32 = 4;
const BTN_ROTATE: i32 = 5;
const BTN_VOL: i32 = 6;
const BTN_SHOT: i32 = 7;
const BTN_SETTINGS: i32 = 8;
const BTN_FULL: i32 = 9;
const BTN_COOLDOWN_MS: [u64; (BOTTOM + SIDE_BTNS) as usize] = [120, 250, 120, 250, 250, 250, 0, 500, 250, 250];
const RATES: [u32; 5] = [0, 30, 60, 90, 120];
fn cooldown_ok(last: Option<Instant>, now: Instant, min_ms: u64) -> bool {
    min_ms == 0 || last.map_or(true, |t| now.saturating_duration_since(t) >= Duration::from_millis(min_ms))
}
fn btn_ready(i: i32) -> bool {
    let idx = i as usize;
    if idx >= BTN_COOLDOWN_MS.len() { return true; }
    let t = s();
    let now = Instant::now();
    if !cooldown_ok(t.btn_at[idx], now, BTN_COOLDOWN_MS[idx]) { return false; }
    t.btn_at[idx] = Some(now);
    true
}
fn push_ask(asks: &mut Vec<Ask>, ask: Ask) {
    match &ask {
        Ask::Home => asks.retain(|a| !matches!(a, Ask::Home)),
        Ask::Net => asks.retain(|a| !matches!(a, Ask::Net)),
        Ask::Turn => asks.retain(|a| !matches!(a, Ask::Turn)),
        Ask::Meter => asks.retain(|a| !matches!(a, Ask::Meter)),
        Ask::Keymap => asks.retain(|a| !matches!(a, Ask::Keymap)),
        Ask::Shot => asks.retain(|a| !matches!(a, Ask::Shot)),
        Ask::ShotDir => asks.retain(|a| !matches!(a, Ask::ShotDir)),
        Ask::BgPrefs(_, _) => asks.retain(|a| !matches!(a, Ask::BgPrefs(_, _))),
        Ask::BgState(_) => asks.retain(|a| !matches!(a, Ask::BgState(_))),
        Ask::SessionShortcut(_) => asks.retain(|a| !matches!(a, Ask::SessionShortcut(_))),
        Ask::Update => asks.retain(|a| !matches!(a, Ask::Update)),
        Ask::Full(_) => asks.retain(|a| !matches!(a, Ask::Full(_))),
        Ask::Fps(_) => asks.retain(|a| !matches!(a, Ask::Fps(_))),
        Ask::Game(_) => asks.retain(|a| !matches!(a, Ask::Game(_))),
        Ask::Volume(_, _) => asks.retain(|a| !matches!(a, Ask::Volume(_, _))),
        Ask::OpenManager => asks.retain(|a| !matches!(a, Ask::OpenManager)),
        Ask::ChangeHome => asks.retain(|a| !matches!(a, Ask::ChangeHome)),
        Ask::SwitchSession(_, _) => asks.retain(|a| !matches!(a, Ask::SwitchSession(_, _))),
        Ask::NewSession(_) => asks.retain(|a| !matches!(a, Ask::NewSession(_))),
        Ask::Close => {
            if asks.iter().filter(|a| matches!(a, Ask::Close)).count() >= 2 { return; }
        }
        _ => {}
    }
    asks.push(ask);
}
fn should_reveal(whole: bool, drawn: bool, has_old: bool, elapsed_ms: u128) -> bool {
    if whole && (drawn || elapsed_ms > if has_old { 1500 } else { 300 }) { return true; }
    if drawn && elapsed_ms > 600 { return true; }
    elapsed_ms > 2500
}
pub fn button_center(c: Rect, i: i32) -> (i32, i32) {
    let d = dpi();
    let r = btn_rect_for((c.r, c.b), 30 * d / 96, 36 * d / 96, 1.0, false, false, false, i);
    ((r.l + r.r) / 2, (r.t + r.b) / 2)
}
fn btn_rect_for(client: (i32, i32), bar: i32, side: i32, anim: f32, collapsed: bool, big: bool, up: bool, i: i32) -> Rect {
    let bt = client.1 - if big && !up { 0 } else { bar };
    let sw = side_w_for(side, anim, big, up);
    let sl = client.0 - sw;
    if i < BOTTOM {
        if bt >= client.1 { return Rect::default(); }
        let bw = (sl / 3).min(bar * 2).max(28);
        let x0 = (sl - bw * BOTTOM) / 2;
        return Rect { l: x0 + i * bw, t: bt + 1, r: x0 + (i + 1) * bw, b: client.1 };
    }
    if sw <= 0 { return Rect::default(); }
    let si = i - BOTTOM;
    if collapsed || anim <= 0.5 {
        return if si == 0 { Rect { l: sl + 1, t: 4, r: client.0, b: bt.min(bar * 2) } } else { Rect::default() };
    }
    let bh = (side.min((bt - 8).max(SIDE_BTNS) / SIDE_BTNS.max(1))).max(24);
    let gap = if si >= 6 { 8 } else if si >= 1 { 4 } else { 0 };
    let top = si * bh + gap;
    Rect { l: sl + 1, t: top, r: client.0, b: (top + bh).min(bt) }
}
fn btn_rect(i: i32) -> Rect { let t = s(); btn_rect_for(t.client, t.bar, t.side, t.side_anim, t.collapsed, t.big, t.up, i) }
fn hit_button(client: (i32, i32), bar: i32, side: i32, anim: f32, collapsed: bool, big: bool, up: bool, x: i32, y: i32) -> i32 {
    for i in 0..(BOTTOM + SIDE_BTNS) {
        let r = btn_rect_for(client, bar, side, anim, collapsed, big, up, i);
        if r.r > r.l && r.b > r.t && x >= r.l && x < r.r && y >= r.t && y < r.b { return i; }
    }
    -1
}
fn button(x: i32, y: i32) -> i32 { let t = s(); hit_button(t.client, t.bar, t.side, t.side_anim, t.collapsed, t.big, t.up, x, y) }
fn tip_text(i: i32, t: &State) -> String {
    match i {
        BTN_BACK => tr!("Back").into(),
        BTN_HOME => tr!("Home").into(),
        BTN_TOGGLE => if t.collapsed { "Show tools" } else { "Hide tools" }.into(),
        BTN_SESSIONS => if t.session.is_empty() { "Sessions".into() } else { format!("Session: {}", t.session) },
        BTN_KEYMAP => "Keymap".into(),
        BTN_ROTATE => if t.phys_rot != 0 { format!("Rotate · {}°", t.phys_rot as i32 * 90) } else { tr!("Rotate screen").into() },
        BTN_VOL => if t.muted || t.vol == 0 { "Volume: Muted".into() } else { format!("Volume: {}%", t.vol) },
        BTN_SHOT => "Screenshot".into(),
        BTN_SETTINGS => match &t.update_sha { Some(s) => format!("Settings · Update ({s})"), None => if t.fps == 0 { format!("Settings · {}", tr!("Dynamic FPS")) } else { format!("Settings · {} FPS", t.fps) } },
        BTN_FULL => if t.big { tr!("Window") } else { tr!("Full screen") }.into(),
        _ => String::new(),
    }
}
unsafe fn draw_icon(dc: H, id: i32, r: Rect, col: u32, bg: u32, t: &State) {
    let cx = (r.l + r.r) / 2;
    let cy = (r.t + r.b) / 2;
    let sz = ((r.r - r.l).min(r.b - r.t) * 56 / 100).clamp(14, 24);
    let idx = match id {
        BTN_BACK => 0,
        BTN_HOME => 1,
        BTN_TOGGLE => if t.collapsed { 11 } else { 2 },
        BTN_SESSIONS => 15,
        BTN_KEYMAP => 4,
        BTN_ROTATE => 5,
        BTN_VOL => if t.muted || t.vol == 0 { 12 } else { 6 },
        BTN_SHOT => 7,
        BTN_SETTINGS => 9,
        BTN_FULL => if t.big { 14 } else { 10 },
        _ => return,
    };
    super::svg::draw(dc, idx, cx, cy, sz, col, bg);
}
unsafe fn set_phys_rotate(rot: u8) {
    let t = s();
    let rot = rot & 3;
    if t.phys_rot == rot { return; }
    t.phys_rot = rot;
    tinydroid_core::gl::host::set_rotation(t.phys_rot);
    if !t.big && IsZoomed(t.wnd) == 0 && IsIconic(t.wnd) == 0 {
        let mut r = Rect::default();
        GetWindowRect(t.wnd, &mut r);
        shape(r);
    } else {
        layout();
    }
    if t.shown {
        if t.whole { carry::go(job(None), 0); }
        InvalidateRect(t.wnd, std::ptr::null(), 0);
    }
}
unsafe fn phys_rotate() { set_phys_rotate((s().phys_rot + 1) & 3); }
unsafe fn draw_bar(dc: H) {
    let t = s();
    let (bt, sl) = (bar_top(), side_left());
    if t.font == 0 { t.font = CreateFontW(-(12 * t.bar / 30).max(10), 0, 0, 0, 500, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr()); }
    let (dark, lit, press, sep) = (CreateSolidBrush(DARK), CreateSolidBrush(LIT), CreateSolidBrush(PRESS), CreateSolidBrush(SEP));
    let npen = GetStockObject(8);
    if bt < t.client.1 {
        FillRect(dc, &Rect { l: 0, t: bt, r: t.client.0, b: t.client.1 }, dark);
        FillRect(dc, &Rect { l: 0, t: bt, r: t.client.0, b: bt + 1 }, sep);
    }
    if sl < t.client.0 {
        FillRect(dc, &Rect { l: sl, t: 0, r: t.client.0, b: bt }, dark);
        FillRect(dc, &Rect { l: sl, t: 0, r: sl + 1, b: bt }, sep);
        if !t.collapsed && t.side_anim > 0.5 {
            let r1 = btn_rect(BTN_TOGGLE);
            let r_set = btn_rect(BTN_SETTINGS);
            if r1.b > 0 { FillRect(dc, &Rect { l: sl + 6, t: r1.b + 1, r: t.client.0 - 6, b: r1.b + 2 }, sep); }
            if r_set.t > 4 { FillRect(dc, &Rect { l: sl + 6, t: r_set.t - 3, r: t.client.0 - 6, b: r_set.t - 2 }, sep); }
        }
    }
    for i in 0..(BOTTOM + SIDE_BTNS) {
        let r = btn_rect(i);
        if r.r <= r.l || r.b <= r.t { continue; }
        let bg = if t.press == i { PRESS } else if t.hover == i { LIT } else { DARK };
        if t.hover == i || t.press == i {
            let old_p = SelectObject(dc, npen);
            let old_b = SelectObject(dc, if t.press == i { press } else { lit });
            let pad = if i >= BOTTOM && t.collapsed { 2 } else { 4 };
            RoundRect(dc, r.l + pad, r.t + pad, r.r - pad, r.b - pad, 8, 8);
            SelectObject(dc, old_b);
            SelectObject(dc, old_p);
        }
        let col = if (i == BTN_SETTINGS && t.update_sha.is_some()) || (i == BTN_ROTATE && t.phys_rot != 0) { ACCENT } else if i == BTN_VOL && (t.muted || t.vol == 0) { DIM } else { LIGHT };
        draw_icon(dc, i, r, col, bg, t);
        if i == BTN_SETTINGS && t.update_sha.is_some() {
            let dot = CreateSolidBrush(ACCENT);
            let old_p = SelectObject(dc, npen);
            let old_b = SelectObject(dc, dot);
            RoundRect(dc, r.r - 10, r.t + 5, r.r - 4, r.t + 11, 6, 6);
            SelectObject(dc, old_b);
            SelectObject(dc, old_p);
            DeleteObject(dot);
        }
    }
    if bt < t.client.1 && t.hover >= 0 {
        let tip = tip_text(t.hover, t);
        if !tip.is_empty() {
            let max_r = btn_rect(0).l - 6;
            if max_r > 48 {
                let old = SelectObject(dc, t.font);
                let wt = wide(&tip);
                let mut m = Rect { l: 0, t: 0, r: max_r - 18, b: t.client.1 - bt };
                DrawTextW(dc, wt.as_ptr(), -1, &mut m, 0x8420);
                let pill_r = (18 + m.r).min(max_r);
                let old_p = SelectObject(dc, npen);
                let old_b = SelectObject(dc, lit);
                RoundRect(dc, 6, bt + 4, pill_r, t.client.1 - 4, 8, 8);
                SelectObject(dc, old_b);
                SelectObject(dc, old_p);
                SetBkMode(dc, 1);
                SetTextColor(dc, LIGHT);
                let mut tr = Rect { l: 12, t: bt + 2, r: pill_r - 6, b: t.client.1 - 2 };
                DrawTextW(dc, wt.as_ptr(), -1, &mut tr, 0x8024);
                SelectObject(dc, old);
            }
        }
    }
    DeleteObject(dark);
    DeleteObject(lit);
    DeleteObject(press);
    DeleteObject(sep);
}
unsafe fn choose() {
    let t = s();
    if t.modal || t.leaving || t.closing { return; }
    close_vol_flyout();
    let m = CreatePopupMenu();
    if m == 0 { return; }
    let more = |f: u32, id: usize, x: &str| { AppendMenuW(m, f, id, wide(x).as_ptr()); };
    let upd_lbl = match &t.update_sha { Some(s) => format!("Install update ({s})"), None => "Check for updates".into() };
    more(0, 16, &upd_lbl);
    more(0x800, 0, "");
    more(0, 17, tr!("Open APK"));
    more(if t.net { 8 } else { 0 }, 18, if t.net { tr!("Network on") } else { tr!("Network off") });
    more(0x800, 0, "");
    for (i, r) in RATES.iter().enumerate() { AppendMenuW(m, if *r == t.fps { 8 } else { 0 }, i + 1, wide(&if *r == 0 { tr!("Dynamic (follows the monitor, as needed)").to_string() } else { format!("{r} FPS") }).as_ptr()); }
    more(0x800, 0, "");
    for (i, x) in [tr!("Game mode: automatic"), tr!("Game mode: on"), tr!("Game mode: off")].iter().enumerate() { more(if t.how == i as u8 { 8 } else { 0 }, 20 + i, x); }
    more(0x800, 0, "");
    more(if t.anim { 8 } else { 0 }, 15, "UI animations");
    more(0, 23, "Screenshot folder...");
    more(if t.topmost { 8 } else { 0 }, 24, "Always on top\tCtrl+Shift+T");
    more(if t.bg_mute { 8 } else { 0 }, 25, "Mute in background");
    more(if t.bg_throttle { 8 } else { 0 }, 26, "Throttle FPS in background");
    more(0x800, 0, "");
    let phys_lbl = format!("Physical rotate ({}°)\tCtrl+Shift+R", t.phys_rot as i32 * 90);
    for (id, x, key) in [(10, tr!("Rotate screen"), "Ctrl+R"), (11, tr!("Show FPS"), "F10"), (12, if t.big { tr!("Exit full screen") } else { tr!("Full screen") }, "F11")] { let lbl = format!("{x}\t{key}"); more(0, id, &lbl); }
    more(if t.phys_rot != 0 { 8 } else { 0 }, 19, &phys_lbl);
    let r = btn_rect(BTN_SETTINGS);
    let mut p = Point { x: r.l - 4, y: r.t.max(8) };
    ClientToScreen(t.wnd, &mut p);
    t.modal = true;
    let i = super::resting(|| TrackPopupMenu(m, 0x10a, p.x, p.y, 0, t.wnd, 0));
    t.modal = false;
    DestroyMenu(m);
    match i {
        1..=5 => push_ask(&mut t.asks, Ask::Fps(RATES[i as usize - 1])),
        10 => push_ask(&mut t.asks, Ask::Turn),
        11 => push_ask(&mut t.asks, Ask::Meter),
        12 => toggle(),
        15 => { t.anim = !t.anim; t.side_anim = if t.collapsed { 0.0 } else { 1.0 }; layout(); InvalidateRect(t.wnd, std::ptr::null(), 0); }
        16 => push_ask(&mut t.asks, Ask::Update),
        17 => pick(None),
        18 => push_ask(&mut t.asks, Ask::Net),
        19 => phys_rotate(),
        20..=22 => push_ask(&mut t.asks, Ask::Game(["auto", "on", "off"][i as usize - 20])),
        23 => push_ask(&mut t.asks, Ask::ShotDir),
        24 => set_topmost(!t.topmost),
        25 => { t.bg_mute = !t.bg_mute; super::sound::set_volume(effective_vol(t.vol, t.muted, t.bg_mute, t.bg_away)); push_ask(&mut t.asks, Ask::BgPrefs(t.bg_mute, t.bg_throttle)); }
        26 => { t.bg_throttle = !t.bg_throttle; push_ask(&mut t.asks, Ask::BgPrefs(t.bg_mute, t.bg_throttle)); }
        _ => {}
    }
}
unsafe fn sessions_menu() {
    let t = s();
    if t.modal || t.leaving || t.closing { return; }
    close_vol_flyout();
    let cur = t.session.clone();
    t.modal = true;
    let ask = super::resting(|| super::sessions::open(t.wnd, &cur, dpi()));
    t.modal = false;
    if let Some(ask) = ask {
        push_ask(&mut t.asks, ask);
    }
}
pub fn session_name(name: &str) { s().session = name.into(); }
pub fn focus_folder(data: &str) -> bool {
    let d = std::path::absolute(data).map_or_else(|_| data.to_string(), |p| p.to_string_lossy().into_owned());
    let mark = d.trim_end_matches(['\\', '/']).to_lowercase().replace('/', "\\").bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    let cls = wide(&format!("Manydroid-{mark:016x}"));
    unsafe {
        let w = FindWindowExW(0, 0, cls.as_ptr(), std::ptr::null());
        if w == 0 { return false; }
        if IsIconic(w) != 0 { ShowWindow(w, 9); }
        SetForegroundWindow(w);
        true
    }
}
#[repr(C)]
struct BrowseInfo { owner: H, root: usize, display: *mut u16, title: *const u16, flags: u32, cb: usize, lparam: isize, img: i32 }
pub fn pick_folder(title: &str) -> Option<String> {
    let browse = far("shell32.dll", c"SHBrowseForFolderW");
    let path_fn = far("shell32.dll", c"SHGetPathFromIDListW");
    if browse == 0 || path_fn == 0 { return None; }
    let browse: unsafe extern "system" fn(*mut BrowseInfo) -> usize = unsafe { std::mem::transmute(browse) };
    let path_fn: unsafe extern "system" fn(usize, *mut u16) -> i32 = unsafe { std::mem::transmute(path_fn) };
    let free = far("ole32.dll", c"CoTaskMemFree");
    let co_init = far("ole32.dll", c"CoInitializeEx");
    super::resting(|| unsafe {
        if co_init != 0 { let f: unsafe extern "system" fn(usize, u32) -> i32 = std::mem::transmute(co_init); f(0, 2); }
        let mut disp = [0u16; 260];
        let wt = wide(title);
        let mut bi = BrowseInfo { owner: s().wnd, root: 0, display: disp.as_mut_ptr(), title: wt.as_ptr(), flags: 0x41, cb: 0, lparam: 0, img: 0 };
        let pidl = browse(&mut bi);
        if pidl == 0 { return None; }
        let mut out = [0u16; 32768];
        let ok = path_fn(pidl, out.as_mut_ptr()) != 0;
        if free != 0 { let f: unsafe extern "system" fn(usize) = std::mem::transmute(free); f(pidl); }
        ok.then(|| String::from_utf16_lossy(&out[..out.iter().position(|c| *c == 0).unwrap_or(0)]))
    })
}
pub fn effective_vol(vol: u8, muted: bool, bg_mute: bool, bg_away: bool) -> u8 {
    if muted || (bg_mute && bg_away) { 0 } else { vol.min(100) }
}
pub fn set_bg_prefs(bg_mute: bool, bg_throttle: bool) {
    let t = s();
    t.bg_mute = bg_mute;
    t.bg_throttle = bg_throttle;
    super::sound::set_volume(effective_vol(t.vol, t.muted, t.bg_mute, t.bg_away));
}
fn set_bg_away(away: bool) {
    let t = s();
    if t.bg_away == away { return; }
    t.bg_away = away;
    super::sound::set_volume(effective_vol(t.vol, t.muted, t.bg_mute, t.bg_away));
    push_ask(&mut t.asks, Ask::BgState(away));
}
unsafe fn set_topmost(on: bool) {
    let t = s();
    t.topmost = on;
    if t.wnd != 0 { SetWindowPos(t.wnd, if on { -1 } else { -2 }, 0, 0, 0, 0, 0x0013); }
}
pub fn rgba_to_dib(w: usize, h: usize, px: &[u32]) -> Vec<u8> {
    let img_bytes = w * h * 4;
    let mut out = Vec::with_capacity(40 + img_bytes);
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(img_bytes as u32).to_le_bytes());
    out.extend_from_slice(&[0u8; 16]);
    for y in (0..h).rev() {
        let row = &px[y * w..(y + 1) * w];
        for &p in row {
            let bgra = (p & 0xff00_ff00) | ((p & 0xff) << 16) | ((p >> 16) & 0xff);
            out.extend_from_slice(&bgra.to_le_bytes());
        }
    }
    out
}
pub fn copy_image_clipboard(w: usize, h: usize, px: &[u32]) -> bool {
    if w == 0 || h == 0 || px.len() < w * h { return false; }
    let dib = rgba_to_dib(w, h, &px[..w * h]);
    unsafe {
        let hmem = GlobalAlloc(0x0002, dib.len());
        if hmem == 0 { return false; }
        let dst = GlobalLock(hmem) as *mut u8;
        if dst.is_null() { GlobalFree(hmem); return false; }
        std::ptr::copy_nonoverlapping(dib.as_ptr(), dst, dib.len());
        GlobalUnlock(hmem);
        if OpenClipboard(0) == 0 { GlobalFree(hmem); return false; }
        EmptyClipboard();
        let ok = SetClipboardData(8, hmem) != 0;
        CloseClipboard();
        if !ok { GlobalFree(hmem); }
        ok
    }
}
pub fn update_ready(sha: Option<String>) { let t = s(); t.update_sha = sha; if t.shown { bar_changed(); } }
pub fn set_volume(vol: u8, muted: bool) {
    let t = s();
    let v = vol.min(100);
    t.vol = v;
    t.muted = muted;
    if v > 0 { t.last_vol = v; }
    super::sound::set_volume(effective_vol(v, muted, t.bg_mute, t.bg_away));
    if t.shown { bar_changed(); }
    if t.vol_wnd != 0 { unsafe { InvalidateRect(t.vol_wnd, std::ptr::null(), 0); } }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct VolLayout { w: i32, h: i32, label: Rect, track: Rect, mute: Rect }

fn vol_sc(v: i32, dpi: i32) -> i32 { (v * dpi + 48) / 96 }
fn vol_layout(dpi: i32) -> VolLayout {
    let s = |v: i32| vol_sc(v, dpi);
    let (w, h) = (s(44), s(192));
    let label = Rect { l: s(2), t: s(6), r: w - s(2), b: s(24) };
    let tw = s(6).max(4);
    let tx = (w - tw) / 2;
    let track = Rect { l: tx, t: s(32), r: tx + tw, b: h - s(46) };
    let mute = Rect { l: s(6), t: h - s(36), r: w - s(6), b: h - s(6) };
    VolLayout { w, h, label, track, mute }
}
fn vol_from_y(track: Rect, y: i32) -> u8 {
    let span = (track.b - track.t).max(1);
    let clamped = y.clamp(track.t, track.b);
    (((track.b - clamped) * 100 + span / 2) / span).clamp(0, 100) as u8
}
fn vol_thumb_y(track: Rect, vol: u8) -> i32 {
    let span = (track.b - track.t).max(1);
    track.b - (vol.min(100) as i32 * span + 50) / 100
}
fn vol_step(vol: u8, delta: i32) -> u8 { (vol as i32 + delta).clamp(0, 100) as u8 }
fn vol_toggle_mute(vol: u8, muted: bool, last: u8) -> (u8, bool, u8) {
    if muted || vol == 0 {
        let restored = if vol > 0 { vol } else if last > 0 { last } else { 50 };
        (restored, false, restored)
    } else {
        (vol, true, vol)
    }
}
fn apply_volume(vol: u8, muted: bool, last: u8) {
    let t = s();
    let v = vol.min(100);
    t.vol = v;
    t.muted = muted;
    if last > 0 { t.last_vol = last.min(100); }
    super::sound::set_volume(effective_vol(v, muted, t.bg_mute, t.bg_away));
    t.asks.retain(|a| !matches!(a, Ask::Volume(_, _)));
    t.asks.push(Ask::Volume(v, muted));
    if t.shown { bar_changed(); }
    if t.vol_wnd != 0 { unsafe { InvalidateRect(t.vol_wnd, std::ptr::null(), 0); } }
}
unsafe fn render_vol_flyout(dc: H, lay: &VolLayout, vol: u8, muted: bool, hover_mute: bool, font: H) {
    let eff = if muted { 0 } else { vol.min(100) };
    let (bg_b, trk_b, acc_b, lit_b, thumb_b) = (CreateSolidBrush(DARK), CreateSolidBrush(SEP), CreateSolidBrush(ACCENT), CreateSolidBrush(LIT), CreateSolidBrush(LIGHT));
    let border_p = CreatePen(0, 1, SEP);
    let npen = GetStockObject(8);
    FillRect(dc, &Rect { l: 0, t: 0, r: lay.w, b: lay.h }, bg_b);
    let old_p = SelectObject(dc, border_p);
    let old_b = SelectObject(dc, bg_b);
    RoundRect(dc, 0, 0, lay.w, lay.h, 10, 10);
    SelectObject(dc, npen);
    let r = (lay.track.r - lay.track.l).max(4);
    SelectObject(dc, trk_b);
    RoundRect(dc, lay.track.l, lay.track.t, lay.track.r, lay.track.b, r, r);
    let ty = vol_thumb_y(lay.track, eff);
    if eff > 0 && ty < lay.track.b {
        SelectObject(dc, acc_b);
        RoundRect(dc, lay.track.l, ty, lay.track.r, lay.track.b, r, r);
    }
    let rad = ((lay.track.r - lay.track.l) + 3).max(6);
    let cx = (lay.track.l + lay.track.r) / 2;
    SelectObject(dc, thumb_b);
    RoundRect(dc, cx - rad, ty - rad, cx + rad, ty + rad, rad * 2, rad * 2);
    let mbg = if hover_mute { LIT } else { DARK };
    if hover_mute {
        SelectObject(dc, lit_b);
        RoundRect(dc, lay.mute.l, lay.mute.t, lay.mute.r, lay.mute.b, 8, 8);
    }
    let mcx = (lay.mute.l + lay.mute.r) / 2;
    let mcy = (lay.mute.t + lay.mute.b) / 2;
    let sz = ((lay.mute.r - lay.mute.l).min(lay.mute.b - lay.mute.t) * 62 / 100).clamp(14, 22);
    super::svg::draw(dc, if eff == 0 { 12 } else { 6 }, mcx, mcy, sz, if eff == 0 { DIM } else { LIGHT }, mbg);
    if font != 0 {
        let old_f = SelectObject(dc, font);
        SetBkMode(dc, 1);
        SetTextColor(dc, if eff == 0 { DIM } else { LIGHT });
        let txt = wide(&format!("{eff}%"));
        let mut lr = lay.label;
        DrawTextW(dc, txt.as_ptr(), -1, &mut lr, 0x25);
        SelectObject(dc, old_f);
    }
    SelectObject(dc, old_b);
    SelectObject(dc, old_p);
    DeleteObject(border_p);
    DeleteObject(bg_b);
    DeleteObject(trk_b);
    DeleteObject(acc_b);
    DeleteObject(lit_b);
    DeleteObject(thumb_b);
}
unsafe fn close_vol_flyout() {
    let t = s();
    let w = std::mem::replace(&mut t.vol_wnd, 0);
    t.vol_drag = false;
    t.vol_hover_mute = false;
    if w != 0 {
        t.vol_closed = Some(Instant::now());
        DestroyWindow(w);
    }
    close_rot_flyout();
}
#[derive(Clone, Copy)]
struct RotLayout { w: i32, h: i32, sep_y: i32, rows: [Rect; 5] }
fn rot_layout(dpi: i32) -> RotLayout {
    let sc = |v: i32| (v * dpi + 48) / 96;
    let pad = sc(6);
    let row_h = sc(30);
    let sep_gap = sc(9);
    let w = sc(152);
    let mut rows = [Rect::default(); 5];
    rows[0] = Rect { l: pad, t: pad, r: w - pad, b: pad + row_h };
    let sep_y = pad + row_h + sep_gap / 2;
    let y0 = pad + row_h + sep_gap;
    for k in 0..4 {
        let t = y0 + k as i32 * row_h;
        rows[k + 1] = Rect { l: pad, t, r: w - pad, b: t + row_h };
    }
    RotLayout { w, h: y0 + 4 * row_h + pad, sep_y, rows }
}
fn rot_hit(lay: &RotLayout, x: i32, y: i32) -> i32 {
    for (i, r) in lay.rows.iter().enumerate() {
        if x >= r.l && x < r.r && y >= r.t && y < r.b { return i as i32; }
    }
    -1
}
unsafe fn close_rot_flyout() {
    let t = s();
    if t.wnd != 0 { KillTimer(t.wnd, ROT_CLOSE_TIMER); }
    let w = std::mem::replace(&mut t.rot_wnd, 0);
    t.rot_hover = -1;
    if w != 0 { DestroyWindow(w); }
}
unsafe fn schedule_rot_close() {
    let t = s();
    if t.rot_wnd != 0 && t.wnd != 0 { SetTimer(t.wnd, ROT_CLOSE_TIMER, 220, 0); }
}
unsafe fn cursor_in_rot_zone() -> bool {
    let t = s();
    let mut pt = Point { x: 0, y: 0 };
    if GetCursorPos(&mut pt) == 0 { return false; }
    if t.rot_wnd != 0 {
        let mut r = Rect::default();
        if GetWindowRect(t.rot_wnd, &mut r) != 0 && pt.x >= r.l - 2 && pt.x <= r.r + 2 && pt.y >= r.t - 2 && pt.y <= r.b + 2 { return true; }
    }
    if t.wnd != 0 {
        let br = btn_rect(BTN_ROTATE);
        if br.r > br.l && br.b > br.t {
            let mut tl = Point { x: br.l, y: br.t };
            ClientToScreen(t.wnd, &mut tl);
            let (bw, bh) = (br.r - br.l, br.b - br.t);
            if pt.x >= tl.x - 2 && pt.x <= tl.x + bw + 2 && pt.y >= tl.y - 2 && pt.y <= tl.y + bh + 2 { return true; }
        }
    }
    false
}
unsafe fn render_rot_flyout(dc: H, lay: &RotLayout, phys_rot: u8, hover: i32, font: H) {
    let (bg_b, sep_b, lit_b, acc_b) = (CreateSolidBrush(DARK), CreateSolidBrush(SEP), CreateSolidBrush(LIT), CreateSolidBrush(ACCENT));
    let border_p = CreatePen(0, 1, SEP);
    let npen = GetStockObject(8);
    FillRect(dc, &Rect { l: 0, t: 0, r: lay.w, b: lay.h }, bg_b);
    let old_p = SelectObject(dc, border_p);
    let old_b = SelectObject(dc, bg_b);
    RoundRect(dc, 0, 0, lay.w, lay.h, 10, 10);
    SelectObject(dc, npen);
    FillRect(dc, &Rect { l: lay.rows[0].l + 4, t: lay.sep_y, r: lay.rows[0].r - 4, b: lay.sep_y + 1 }, sep_b);
    let labels = ["Rotate app", "0° Normal", "90° CW", "180°", "270° CCW"];
    let old_f = if font != 0 { SelectObject(dc, font) } else { 0 };
    SetBkMode(dc, 1);
    for (i, r) in lay.rows.iter().enumerate() {
        let hovered = hover == i as i32;
        let active = i > 0 && phys_rot as usize == i - 1;
        let row_bg = if hovered { LIT } else { DARK };
        if hovered {
            SelectObject(dc, lit_b);
            RoundRect(dc, r.l, r.t, r.r, r.b, 7, 7);
        }
        let rh = r.b - r.t;
        let icx = r.l + rh / 2 + 2;
        let icy = (r.t + r.b) / 2;
        if i == 0 {
            let sz = (rh * 56 / 100).clamp(13, 18);
            super::svg::draw(dc, 5, icx, icy, sz, LIGHT, row_bg);
        } else if active {
            let rad = (rh / 7).max(3);
            SelectObject(dc, acc_b);
            RoundRect(dc, icx - rad, icy - rad, icx + rad, icy + rad, rad * 2, rad * 2);
        } else {
            let sz = (rh * 52 / 100).clamp(12, 16);
            super::svg::draw(dc, 17, icx, icy, sz, DIM, row_bg);
        }
        SetTextColor(dc, if active { ACCENT } else { LIGHT });
        let txt = wide(labels[i]);
        let mut tr = Rect { l: r.l + rh + 4, t: r.t, r: r.r - 6, b: r.b };
        DrawTextW(dc, txt.as_ptr(), -1, &mut tr, 0x8024);
    }
    if old_f != 0 { SelectObject(dc, old_f); }
    SelectObject(dc, old_b);
    SelectObject(dc, old_p);
    DeleteObject(border_p);
    DeleteObject(bg_b);
    DeleteObject(sep_b);
    DeleteObject(lit_b);
    DeleteObject(acc_b);
}
unsafe extern "system" fn rot_wnd_proc(w: H, m: u32, a: usize, b: isize) -> isize {
    let t = s();
    let at = (b as i16 as i32, (b >> 16) as i16 as i32);
    let lay = rot_layout(dpi());
    match m {
        0x21 => return 3,
        0x0f => {
            let mut p: Paint = std::mem::zeroed();
            let dc = BeginPaint(w, &mut p);
            let mdc = CreateCompatibleDC(dc);
            let mut px = 0usize;
            let bmi = Bmi { size: 40, w: lay.w, h: -lay.h, planes: 1, bits: 32, comp: 0, image: 0, xp: 0, yp: 0, used: 0, imp: 0, mask: [0; 3] };
            let bmp = CreateDIBSection(mdc, &bmi, 0, &mut px, 0, 0);
            if bmp != 0 {
                let old = SelectObject(mdc, bmp);
                render_rot_flyout(mdc, &lay, t.phys_rot, t.rot_hover, t.font);
                BitBlt(dc, 0, 0, lay.w, lay.h, mdc, 0, 0, 0x00cc_0020);
                SelectObject(mdc, old);
                DeleteObject(bmp);
            } else {
                render_rot_flyout(mdc, &lay, t.phys_rot, t.rot_hover, t.font);
            }
            DeleteDC(mdc);
            EndPaint(w, &p);
            return 0;
        }
        0x14 => return 1,
        0x200 => {
            if t.wnd != 0 { KillTimer(t.wnd, ROT_CLOSE_TIMER); }
            let hr = rot_hit(&lay, at.0, at.1);
            if hr != t.rot_hover {
                if t.rot_hover < 0 { TrackMouseEvent(&mut Track { size: 24, flags: 2, wnd: w, time: 0 }); }
                t.rot_hover = hr;
                InvalidateRect(w, std::ptr::null(), 0);
            }
            return 0;
        }
        0x2a3 => {
            if t.rot_hover >= 0 { t.rot_hover = -1; InvalidateRect(w, std::ptr::null(), 0); }
            schedule_rot_close();
            return 0;
        }
        0x201 => {
            let hr = rot_hit(&lay, at.0, at.1);
            if hr == 0 {
                push_ask(&mut t.asks, Ask::Turn);
                close_rot_flyout();
            } else if (1..=4).contains(&hr) {
                set_phys_rotate((hr - 1) as u8);
                close_rot_flyout();
            }
            return 0;
        }
        0x100 if a == 0x1b => { close_rot_flyout(); return 0; }
        0x02 => { t.rot_wnd = 0; t.rot_hover = -1; return 0; }
        _ => {}
    }
    DefWindowProcW(w, m, a, b)
}
unsafe fn open_rot_flyout() {
    let t = s();
    if t.modal || t.leaving || t.closing || t.collapsed || t.side_anim <= 0.5 || t.wnd == 0 { return; }
    if t.vol_wnd != 0 { close_vol_flyout(); }
    if t.rot_wnd != 0 {
        KillTimer(t.wnd, ROT_CLOSE_TIMER);
        InvalidateRect(t.rot_wnd, std::ptr::null(), 0);
        return;
    }
    static REG: std::sync::Once = std::sync::Once::new();
    let cname = wide("TinydroidRotFlyout");
    REG.call_once(|| {
        let wc = WndClass { size: std::mem::size_of::<WndClass>() as u32, style: 0x0002_0000, f: rot_wnd_proc, cx: 0, wx: 0, inst: GetModuleHandleW(std::ptr::null()), icon: 0, cursor: LoadCursorW(0, 32512), back: 0, menu: 0, name: cname.as_ptr(), small: 0 };
        RegisterClassExW(&wc);
    });
    let d = dpi();
    let lay = rot_layout(d);
    let r = btn_rect(BTN_ROTATE);
    if r.r <= r.l || r.b <= r.t { return; }
    let mut p = Point { x: r.l - lay.w, y: r.t - (4 * d + 48) / 96 };
    ClientToScreen(t.wnd, &mut p);
    let mon = MonitorFromWindow(t.wnd, 2);
    let mut mi = [0i32; 10];
    mi[0] = 40;
    if mon != 0 && GetMonitorInfoW(mon, mi.as_mut_ptr()) != 0 {
        let (wl, wt, wr, wb) = (mi[5], mi[6], mi[7], mi[8]);
        p.x = p.x.clamp(wl + 4, (wr - lay.w - 4).max(wl + 4));
        p.y = p.y.clamp(wt + 4, (wb - lay.h - 4).max(wt + 4));
    }
    let w = CreateWindowExW(0x0800_0088, cname.as_ptr(), std::ptr::null(), 0x8000_0000, p.x, p.y, lay.w, lay.h, t.wnd, 0, GetModuleHandleW(std::ptr::null()), 0);
    if w != 0 {
        t.rot_wnd = w;
        t.rot_hover = -1;
        ShowWindow(w, 8);
        InvalidateRect(w, std::ptr::null(), 0);
    }
}
unsafe extern "system" fn vol_wnd_proc(w: H, m: u32, a: usize, b: isize) -> isize {
    let t = s();
    let at = (b as i16 as i32, (b >> 16) as i16 as i32);
    let lay = vol_layout(dpi());
    match m {
        0x0f => {
            let mut p: Paint = std::mem::zeroed();
            let dc = BeginPaint(w, &mut p);
            let mdc = CreateCompatibleDC(dc);
            let mut px = 0usize;
            let bmi = Bmi { size: 40, w: lay.w, h: -lay.h, planes: 1, bits: 32, comp: 0, image: 0, xp: 0, yp: 0, used: 0, imp: 0, mask: [0; 3] };
            let bmp = CreateDIBSection(mdc, &bmi, 0, &mut px, 0, 0);
            if bmp != 0 {
                let old = SelectObject(mdc, bmp);
                render_vol_flyout(mdc, &lay, t.vol, t.muted, t.vol_hover_mute, t.font);
                BitBlt(dc, 0, 0, lay.w, lay.h, mdc, 0, 0, 0x00cc_0020);
                SelectObject(mdc, old);
                DeleteObject(bmp);
            } else {
                render_vol_flyout(mdc, &lay, t.vol, t.muted, t.vol_hover_mute, t.font);
            }
            DeleteDC(mdc);
            EndPaint(w, &p);
            return 0;
        }
        0x14 => return 1,
        0x201 => {
            if at.0 >= lay.mute.l && at.0 < lay.mute.r && at.1 >= lay.mute.t && at.1 < lay.mute.b {
                let (v, mu, l) = vol_toggle_mute(t.vol, t.muted, t.last_vol);
                apply_volume(v, mu, l);
                return 0;
            }
            if at.1 >= lay.track.t - 10 && at.1 <= lay.track.b + 10 {
                t.vol_drag = true;
                SetCapture(w);
                let v = vol_from_y(lay.track, at.1);
                apply_volume(v, v == 0, if v > 0 { v } else { t.last_vol });
            }
            return 0;
        }
        0x200 => {
            if t.vol_drag {
                let v = vol_from_y(lay.track, at.1);
                apply_volume(v, v == 0, if v > 0 { v } else { t.last_vol });
            } else {
                let hm = at.0 >= lay.mute.l && at.0 < lay.mute.r && at.1 >= lay.mute.t && at.1 < lay.mute.b;
                if hm != t.vol_hover_mute {
                    if !t.vol_hover_mute { TrackMouseEvent(&mut Track { size: 24, flags: 2, wnd: w, time: 0 }); }
                    t.vol_hover_mute = hm;
                    InvalidateRect(w, std::ptr::null(), 0);
                }
            }
            return 0;
        }
        0x202 => {
            if t.vol_drag { t.vol_drag = false; ReleaseCapture(); }
            return 0;
        }
        0x215 => { t.vol_drag = false; return 0; }
        0x2a3 => {
            if t.vol_hover_mute { t.vol_hover_mute = false; InvalidateRect(w, std::ptr::null(), 0); }
            return 0;
        }
        0x20a => {
            let n = (a >> 16) as i16;
            let step = if n > 0 { 5 } else { -5 };
            let base = if t.muted { 0 } else { t.vol };
            let v = vol_step(base, step);
            apply_volume(v, v == 0, if v > 0 { v } else { t.last_vol });
            return 0;
        }
        0x100 if a == 0x1b => { close_vol_flyout(); return 0; }
        0x06 if (a & 0xffff) == 0 => { close_vol_flyout(); return 0; }
        0x02 => { t.vol_wnd = 0; t.vol_drag = false; t.vol_hover_mute = false; return 0; }
        _ => {}
    }
    DefWindowProcW(w, m, a, b)
}
unsafe fn toggle_vol_flyout() {
    let t = s();
    close_rot_flyout();
    if t.vol_wnd != 0 { close_vol_flyout(); return; }
    if t.vol_closed.is_some_and(|c| c.elapsed() < Duration::from_millis(200)) { return; }
    static REG: std::sync::Once = std::sync::Once::new();
    let cname = wide("TinydroidVolFlyout");
    REG.call_once(|| {
        let wc = WndClass { size: std::mem::size_of::<WndClass>() as u32, style: 0x0002_0000, f: vol_wnd_proc, cx: 0, wx: 0, inst: GetModuleHandleW(std::ptr::null()), icon: 0, cursor: LoadCursorW(0, 32512), back: 0, menu: 0, name: cname.as_ptr(), small: 0 };
        RegisterClassExW(&wc);
    });
    let lay = vol_layout(dpi());
    let r = btn_rect(BTN_VOL);
    let mut p = Point { x: r.l - lay.w - 4, y: (r.t + r.b - lay.h) / 2 };
    ClientToScreen(t.wnd, &mut p);
    let mon = MonitorFromWindow(t.wnd, 2);
    let mut mi = [0i32; 10];
    mi[0] = 40;
    if mon != 0 && GetMonitorInfoW(mon, mi.as_mut_ptr()) != 0 {
        let (wl, wt, wr, wb) = (mi[5], mi[6], mi[7], mi[8]);
        p.x = p.x.clamp(wl + 4, (wr - lay.w - 4).max(wl + 4));
        p.y = p.y.clamp(wt + 4, (wb - lay.h - 4).max(wt + 4));
    }
    let w = CreateWindowExW(0x0000_0088, cname.as_ptr(), std::ptr::null(), 0x8000_0000, p.x, p.y, lay.w, lay.h, t.wnd, 0, GetModuleHandleW(std::ptr::null()), 0);
    if w != 0 {
        t.vol_wnd = w;
        ShowWindow(w, 5);
        InvalidateRect(w, std::ptr::null(), 0);
    }
}
/// Which of the three was chosen for games: 0 as the app is, 1 always, 2 never
pub fn chosen(n: u8) { s().how = n; }
unsafe fn toggle() { let on = !s().big; fill(on); push_ask(&mut s().asks, Ask::Full(on)); }
/// What the device runs with now
pub fn fps(n: u32) { let t = s(); if t.fps != n { t.fps = n; if t.shown { bar_changed(); } } }
/// Something has happened on another thread.
pub fn wake() { unsafe { PostMessageW(s().wnd, 0, 0, 0); } }
/// The beat of the monitor: how long ago it began with a picture, and the time from one to the next, in ns. Windows puts
/// together what the monitor shows once for each, so whoever begins with a picture just after that has all of the time.
pub fn monitor() -> Option<(u64, u64)> {
    static F: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let f = *F.get_or_init(|| unsafe { far("dwmapi.dll", c"DwmGetCompositionTimingInfo") });
    if f == 0 { return None; }
    let f: unsafe extern "system" fn(H, *mut u32) -> i32 = unsafe { std::mem::transmute(f) };
    // DWM_TIMING_INFO, 292 bytes without gaps: the period at 12, the last beat at 28, in units of the fine clock
    let mut b = [0u32; 73];
    b[0] = 292;
    let (mut now, mut hz) = (0i64, 0i64);
    unsafe {
        if f(0, b.as_mut_ptr()) != 0 || QueryPerformanceFrequency(&mut hz) == 0 || QueryPerformanceCounter(&mut now) == 0 || hz <= 0 { return None; }
        let at = |o: usize| (b.as_ptr() as *const u8).add(o).cast::<i64>().read_unaligned();
        let (every, last) = (at(12), at(28));
        let ns = |v: i64| (v as i128 * 1_000_000_000 / hz as i128) as i64;
        let (e, d) = (ns(every), ns(now - last));
        // 20 to 1000 pictures a second, and a beat that is not long ago
        if !(1_000_000..=50_000_000).contains(&e) || d < -e * 3 || d > 1_000_000_000 { return None; }
        Some((d.rem_euclid(e) as u64, e as u64))
    }
}
/// A grid for about `hz` pictures a second that agrees with the monitor, if there is one: every beat of it, or every second, third..; and the monitor's own
pub fn beat(now: u64, hz: u32, game: bool) -> Option<(u64, u64, u64)> {
    let (ago, e) = monitor()?;
    let n = tinydroid_core::fw::pulse::fit(e, hz, game)?;
    Some((now.saturating_sub(ago) + 300_000, e * n as u64, e))
}
/// The next picture has to wait so long (ns) until somebody may see it.
pub fn hold(ns: u64) { s().when = if ns == 0 { 0 } else { carry::after(ns) }; }
/// The buttons at the bottom say something else now.
pub fn bar_changed() {
    let t = s();
    let rb = Rect { l: 0, t: bar_top(), r: t.client.0, b: t.client.1 };
    let rs = Rect { l: side_left(), t: 0, r: t.client.0, b: t.client.1 };
    unsafe { InvalidateRect(t.wnd, &rb, 0); InvalidateRect(t.wnd, &rs, 0); }
}
fn map_point_rot(a: Rect, dev: (i32, i32), rot: u8, x: i32, y: i32) -> (f32, f32) {
    let u = (x - a.l) as f32 / (a.r - a.l).max(1) as f32;
    let v = (y - a.t) as f32 / (a.b - a.t).max(1) as f32;
    let (dw, dh) = (dev.0 as f32, dev.1 as f32);
    match rot & 3 {
        1 => (v * dw, (1.0 - u) * dh),
        2 => ((1.0 - u) * dw, (1.0 - v) * dh),
        3 => ((1.0 - v) * dw, u * dh),
        _ => (u * dw, v * dh),
    }
}
fn map_point(a: Rect, dev: (i32, i32), x: i32, y: i32) -> (f32, f32) { map_point_rot(a, dev, 0, x, y) }
fn point(x: i32, y: i32) -> (f32, f32) { let t = s(); map_point_rot(t.at, t.dev, t.phys_rot, x, y) }
/// Shift, Ctrl and the left Alt as Android counts them
fn meta() -> i32 { let d = |k| unsafe { GetKeyState(k) < 0 }; (if d(0x10) { 0x41 } else { 0 }) | (if d(0x11) { 0x3000 } else { 0 }) | if unsafe { GetKeyState(0x14) } & 1 != 0 { 0x10_0000 } else { 0 } }
fn key(c: i32) { let m = meta(); let i = &mut s().input; i.push(In::Key(true, c, m)); i.push(In::Key(false, c, m)); }
/// Nothing is held down any more: somebody else gets the keys.
fn release() { let t = s(); for (_, c) in std::mem::take(&mut t.held) { t.input.push(In::Key(false, c, 0)); } }
/// Which key of the keyboard this is. What it stands for may be something else when it comes up: with Shift on the number pad, or when somebody writes text by then. (Programs that press keys do not always say which one)
fn which(a: usize, b: isize) -> usize { let k = b as usize >> 16 & 0x1ff; if k & 0xff != 0 { k } else { 0x200 | a } }
/// The number that a key has in Android. Those with characters on them are keys only when nobody writes text.
fn code(a: usize, b: isize, typing: bool) -> i32 {
    let far = b >> 24 & 1 != 0;
    let k = match a { 8 => 67, 9 => 61, 13 => 66, 27 => 4, 33 => 92, 34 => 93, 35 => 123, 36 => 122, 37 => 21, 38 => 19, 39 => 22, 40 => 20, 46 => 112, 93 => 82, _ => 0 };
    if k != 0 || typing { return k; }
    match a {
        0x20 => 62, 0x30..=0x39 => a as i32 - 0x30 + 7, 0x41..=0x5a => a as i32 - 0x41 + 29, 0x60..=0x69 => a as i32 - 0x60 + 144,
        0x10 => if b >> 16 & 0xff == 0x36 { 60 } else { 59 }, 0x11 => if far { 114 } else { 113 }, 0x70..=0x78 => a as i32 - 0x70 + 131, 0x7b => 142,
        0xbc => 55, 0xbe => 56, 0xbd => 69, 0xbb => 70, 0xba => 74, 0xde => 75, 0xdb => 71, 0xdd => 72, 0xdc => 73, 0xbf => 76, 0xc0 => 68, 0x6a => 155, 0x6b => 157, 0x6d => 156, 0x6e => 158, 0x6f => 154, _ => 0,
    }
}
fn paste() {
    unsafe {
        // only one can have it open at a time, and many look at what was just copied
        if !(0..20).any(|i| { if i > 0 { Sleep(5); } OpenClipboard(s().wnd) != 0 }) { return; }
        let h = GetClipboardData(13);
        if h != 0 { let p = GlobalLock(h); if !p.is_null() { let n = (0..100_000).take_while(|i| *p.add(*i) != 0).count(); let v = String::from_utf16_lossy(std::slice::from_raw_parts(p, n)); GlobalUnlock(h); s().input.push(In::Text(v)); } }
        CloseClipboard();
    }
}
unsafe extern "system" fn message(w: H, m: u32, a: usize, b: isize) -> isize {
    let t = s();
    let at = (b as i16 as i32, (b >> 16) as i16 as i32);
    if t.leaving {
        // the memory of this process is gone already; only what is static may be used
        match m { one::WELL => return one::version() as isize, /* the next one may have another shape: what lies behind this one is seen again */ GONE => { ShowWindow(w, 0); TerminateProcess(GetCurrentProcess(), 0); } 0x0f => { let mut p: Paint = std::mem::zeroed(); BeginPaint(w, &mut p); EndPaint(w, &p); return 0; } 0x14 => return 1, /* closed before the next app is there: it goes, too */ 0x10 => { TerminateProcess(t.next, 0); TerminateProcess(GetCurrentProcess(), 0); } _ => {} }
        return DefWindowProcW(w, m, a, b);
    }
    if t.closing {
        match m { one::WELL => return 0, 0x0f => { let mut p: Paint = std::mem::zeroed(); BeginPaint(w, &mut p); EndPaint(w, &p); return 0; } 0x14 => return 1, 0x10 => { push_ask(&mut t.asks, Ask::Close); return 0; } _ => {} }
        return DefWindowProcW(w, m, a, b);
    }
    match m {
        one::WELL => return one::version() as isize,
        // from another process of this program
        0x4a => {
            let c = &*(b as *const one::Copied);
            if c.n > 1 << 20 || c.p.is_null() { return 0; }
            let s = String::from_utf8_lossy(std::slice::from_raw_parts(c.p, c.n as usize)).into_owned();
            match (c.kind, s.split_once('\n')) {
                (one::LINK, Some((d, u))) if d.eq_ignore_ascii_case(&data()) => t.asks.push(Ask::Link(u.into())),
                // (one helper at a time)
                (one::FILES, _) if t.helper == 0 && !DROP_BUSY.load(std::sync::atomic::Ordering::Relaxed) => take(&s.lines().map(String::from).collect::<Vec<_>>()),
                _ => return 0,
            }
            return 1;
        }
        0x0f => {
            let mut p: Paint = std::mem::zeroed();
            let dc = BeginPaint(w, &mut p);
            let (c, v) = (t.client, t.at);
            let black = CreateSolidBrush(if t.big { 0 } else { DARK });
            // the bar first: the picture leaves it out
            if bar_top() < c.1 || side_left() < c.0 { draw_bar(dc); }
            for r in [Rect { l: 0, t: 0, r: side_left(), b: v.t }, Rect { l: 0, t: v.b, r: side_left(), b: bar_top() }, Rect { l: 0, t: v.t, r: v.l, b: v.b }, Rect { l: v.r, t: v.t, r: side_left(), b: v.b.min(bar_top()) }] { if r.r > r.l && r.b > r.t { FillRect(dc, &r, black); } }
            DeleteObject(black);
            // without the picture the device has to draw that part again
            let q = Rect { l: p.rc.l.max(v.l) - v.l, t: p.rc.t.max(v.t) - v.t, r: p.rc.r.min(v.r) - v.l, b: p.rc.b.min(v.b) - v.t };
            if t.whole { carry::paint(dc, &job(None)); } else if q.r > q.l && q.b > q.t { t.again = if !fits() { Rect { l: 0, t: 0, r: t.dev.0, b: t.dev.1 } } else if t.again.r == 0 { q } else { let o = t.again; Rect { l: o.l.min(q.l), t: o.t.min(q.t), r: o.r.max(q.r), b: o.b.max(q.b) } }; }
            EndPaint(w, &p);
            return 0;
        }
        0x14 => return 1,
        0x03 => { close_vol_flyout(); return 0; }
        0x05 => {
            close_vol_flyout();
            if a == 1 { set_bg_away(true); }
            // the size it had before it was maximized may be that of a device that stood
            if a == 0 && t.wide && !t.big { t.askew = true; }
            if a != 1 { t.wide = a == 2; }
            if a != 1 && t.wnd != 0 { if t.font != 0 { DeleteObject(t.font); t.font = 0; } layout(); InvalidateRect(w, std::ptr::null(), 0); }
            return 0;
        }
        0x06 => {
            let inactive = (a & 0xffff) == 0;
            if !t.modal && t.vol_wnd == 0 { set_bg_away(inactive || IsIconic(w) != 0); }
            return 0;
        }
        0x201 | 0x203 => {
            // who taps somewhere else is done with the word
            settle(true);
            let i = button(at.0, at.1);
            SetCapture(w);
            if i >= 0 { t.press = i; bar_changed(); return 0; }
            t.down = true;
            let p = point(at.0, at.1);
            t.input.push(In::Touch(0, p.0, p.1));
            return 0;
        }
        0x200 => {
            if at != t.mouse || t.moved.is_none() { t.mouse = at; t.moved = Some(Instant::now()); if t.gone { t.gone = false; SetCursor(LoadCursorW(0, 32512)); } }
            if t.big && !t.down {
                let up = at.1 >= t.client.1 - if t.up { t.bar * 3 / 2 } else { 4 } || at.0 >= t.client.0 - if t.up { t.side * 3 / 2 } else { 4 };
                if up != t.up { t.up = true; bar_changed(); t.up = up; }
            }
            if t.down {
                let p = point(at.0, at.1);
                // one is enough for a turn of the device
                if let Some(In::Touch(2, x, y)) = t.input.last_mut() { (*x, *y) = p; } else { t.input.push(In::Touch(2, p.0, p.1)); }
            } else {
                let i = button(at.0, at.1);
                if i != t.hover {
                    if t.hover < 0 { TrackMouseEvent(&mut Track { size: 24, flags: 2, wnd: w, time: 0 }); }
                    t.hover = i;
                    bar_changed();
                    if i == BTN_ROTATE { open_rot_flyout(); } else if t.rot_wnd != 0 { schedule_rot_close(); }
                }
            }
            return 0;
        }
        0x202 => {
            let i = button(at.0, at.1);
            let (d, p) = (std::mem::take(&mut t.down), std::mem::replace(&mut t.press, -1));
            ReleaseCapture();
            if p >= 0 { bar_changed(); }
            if d { let p = point(at.0, at.1); t.input.push(In::Touch(1, p.0, p.1)); }
            if p >= 0 && p == i && btn_ready(i) {
                match i {
                    BTN_BACK => key(4),
                    BTN_HOME => push_ask(&mut t.asks, Ask::Home),
                    BTN_TOGGLE => {
                        t.collapsed = !t.collapsed;
                        if t.anim { SetTimer(w, ANIM_TIMER, 16, 0); }
                        else { t.side_anim = if t.collapsed { 0.0 } else { 1.0 }; layout(); InvalidateRect(w, std::ptr::null(), 0); }
                    }
                    BTN_SESSIONS => sessions_menu(),
                    BTN_KEYMAP => push_ask(&mut t.asks, Ask::Keymap),
                    BTN_ROTATE => { push_ask(&mut t.asks, Ask::Turn); close_rot_flyout(); }
                    BTN_VOL => toggle_vol_flyout(),
                    BTN_SHOT => push_ask(&mut t.asks, Ask::Shot),
                    BTN_SETTINGS => choose(),
                    BTN_FULL => toggle(),
                    _ => {}
                }
            }
            return 0;
        }
        0x113 if a == ANIM_TIMER => {
            let target = if t.collapsed { 0.0 } else { 1.0 };
            let diff = target - t.side_anim;
            if diff.abs() < 0.05 { t.side_anim = target; KillTimer(w, ANIM_TIMER); }
            else { t.side_anim += diff * 0.35; }
            layout();
            InvalidateRect(w, std::ptr::null(), 0);
            return 0;
        }
        0x113 if a == ROT_CLOSE_TIMER => {
            KillTimer(w, ROT_CLOSE_TIMER);
            if !cursor_in_rot_zone() { close_rot_flyout(); }
            return 0;
        }
        0x215 => { if t.down { t.down = false; t.input.push(In::Touch(3, 0., 0.)); } if t.press >= 0 { t.press = -1; bar_changed(); } return 0; }
        0x2a3 => { if t.hover >= 0 { t.hover = -1; bar_changed(); } if t.rot_wnd != 0 { schedule_rot_close(); } if t.up { bar_changed(); t.up = false; } return 0; }
        // a mouse that rests is in the way of a film or a game
        0x20 => { if t.gone && b as u16 == 1 { SetCursor(0); return 1; } }
        0x08 => { release(); return 0; }
        0x204 => {
            if button(at.0, at.1) != BTN_VOL { t.input.push(In::MouseBtn(true, 831)); }
            return 0;
        }
        0x205 => {
            if button(at.0, at.1) == BTN_VOL {
                let (v, mu, l) = vol_toggle_mute(t.vol, t.muted, t.last_vol);
                apply_volume(v, mu, l);
                return 0;
            }
            t.input.push(In::MouseBtn(false, 831));
            return 0;
        }
        0x207 | 0x208 => {
            t.input.push(In::MouseBtn(m == 0x207, 832));
            return 0;
        }
        0x20b | 0x20c => {
            let code = if ((a >> 16) & 0xffff) == 2 { 834 } else { 833 };
            t.input.push(In::MouseBtn(m == 0x20b, code));
            return 1;
        }
        // the wheel is a finger that drags (Wm.wheel); a touchpad sends the same in small steps, and to the side as well
        0x20a | 0x20e => {
            let mut p = Point { x: at.0, y: at.1 };
            ScreenToClient(w, &mut p);
            if m == 0x20a && button(p.x, p.y) == BTN_VOL {
                let n = (a >> 16) as i16;
                let base = if t.muted { 0 } else { t.vol };
                let v = vol_step(base, if n > 0 { 5 } else { -5 });
                apply_volume(v, v == 0, if v > 0 { v } else { t.last_vol });
                return 0;
            }
            let ((x, y), n) = (point(p.x, p.y), (a >> 16) as i16);
            if t.down || x < 0. || y < 0. || x >= t.dev.0 as f32 || y >= t.dev.1 as f32 { return 0; }
            let far = n as f32 / 120. * t.dev.0.min(t.dev.1) as f32 * 0.2;
            let (raw_dx, raw_dy) = if m == 0x20a { (0., far) } else { (-far, 0.) };
            let (dx, dy) = match t.phys_rot & 3 { 1 => (raw_dy, -raw_dx), 2 => (-raw_dx, -raw_dy), 3 => (-raw_dy, raw_dx), _ => (raw_dx, raw_dy) };
            if let Some(In::Wheel(_, _, u, v, _)) = t.input.last_mut() { *u += dx; *v += dy; } else { t.input.push(In::Wheel(x, y, dx, dy, n % 120 == 0)); }
            return 0;
        }
        0x100 | 0x104 => {
            // AltGr is Ctrl and Alt for Windows, and types something on many keyboards
            let (ctrl, alt, again) = (GetKeyState(0x11) < 0, GetKeyState(0x12) < 0, b >> 30 & 1 != 0);
            if a == 0x56 && ctrl && !alt { paste(); return 0; }
            // what is for the window and not for the device
            if a == 0x52 && ctrl && !alt {
                if GetKeyState(0x10) < 0 {
                    if !again && btn_ready(BTN_ROTATE) { phys_rotate(); }
                } else if !again && btn_ready(BTN_ROTATE) {
                    push_ask(&mut t.asks, Ask::Turn);
                }
                t.mute = true;
                return 0;
            }
            if a == 0x53 && ctrl && !alt && GetKeyState(0x10) < 0 { if !again && btn_ready(BTN_SESSIONS) { sessions_menu(); } t.mute = true; return 0; }
            if a == 0x54 && ctrl && !alt && GetKeyState(0x10) < 0 { if !again { set_topmost(!t.topmost); } t.mute = true; return 0; }
            if a == 0x7a || a == 13 && alt { if !again && btn_ready(BTN_FULL) { toggle(); } return 0; }
            if a == 0x79 { if !again { push_ask(&mut t.asks, Ask::Meter); } return 0; }
            // (Ctrl+Shift+F9 is for the keys of a game and never a text: core/src/keymap.rs)
            let k = which(a, b);
            let (c, down) = match t.held.iter().find(|h| h.0 == k) { Some(h) => (h.1, true), None => (code(a, b, t.typing && !(a == 0x78 && ctrl && GetKeyState(0x10) < 0)), false) };
            t.mute = c != 0 && !alt;
            if t.mute { let m = meta(); t.input.push(In::Key(true, c, m)); if !down { t.held.push((k, c)); } return 0; }
        }
        0x101 | 0x105 => {
            // (with both Shift keys down Windows says nothing of the one that comes up first, but it knows: VK_LSHIFT and VK_RSHIFT)
            let (k, m, n, input) = (which(a, b), meta(), t.held.len(), &mut t.input);
            t.held.retain(|h| { let up = h.0 == k || a == 0x10 && matches!(h.1, 59 | 60) && GetKeyState(h.1 - 59 + 0xa0) >= 0; if up { input.push(In::Key(false, h.1, m)); } !up });
            if t.held.len() < n { return 0; }
        }
        0x102 => {
            // it has come as a key already
            if t.mute { return 0; }
            let c = a as u16;
            if (0xd800..0xdc00).contains(&c) { t.high = c; return 0; }
            let u = if (0xdc00..0xe000).contains(&c) { vec![t.high, c] } else { vec![c] };
            if c >= 32 && c != 127 { let x = String::from_utf16_lossy(&u); if let Some(In::Text(y)) = t.input.last_mut() { y.push_str(&x); } else { t.input.push(In::Text(x)); } }
            return 0;
        }
        // from programs that write for somebody: a whole character. The first question is whether that is understood.
        0x109 => { if a == 0xffff { return 1; } if let Some(c) = char::from_u32(a as u32).filter(|c| !c.is_control()) { t.input.push(In::Text(c.into())); } return 0; }
        // an input method (WM_IME_SETCONTEXT, WM_IME_STARTCOMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_COMPOSITION): what it works on is shown by the app, the rest by Windows
        0x281 => return DefWindowProcW(w, m, a, b & !0x8000_0000),
        0x10d => { beside(); t.input.push(In::Half(String::new())); return 0; }
        0x10e => { if std::mem::take(&mut t.half) { t.input.push(In::Half(String::new())); } return 0; }
        0x10f => {
            if b & 0x800 != 0 { let x = worded(0x800); t.half = false; if !x.is_empty() { t.input.push(In::Text(x)); } }
            if b & 8 != 0 || b == 0 { let x = if b == 0 { String::new() } else { worded(8) }; if t.half || !x.is_empty() { t.half = !x.is_empty(); t.input.push(In::Half(x)); } }
            return 0;
        }
        0x10 => { push_ask(&mut t.asks, Ask::Close); return 0; }
        0x16 => { if a != 0 { push_ask(&mut t.asks, Ask::Close); let e = Instant::now() + Duration::from_secs(3); while Instant::now() < e { step(); } } return 0; }
        0x233 => {
            let (q, f) = (far("shell32.dll", c"DragQueryFileW"), far("shell32.dll", c"DragFinish"));
            if q != 0 && f != 0 {
                let q: unsafe extern "system" fn(usize, u32, *mut u16, u32) -> u32 = std::mem::transmute(q);
                let f: unsafe extern "system" fn(usize) = std::mem::transmute(f);
                let mut b = vec![0u16; 32768];
                let l: Vec<String> = (0..q(a, u32::MAX, std::ptr::null_mut(), 0).min(100)).map(|i| { let n = q(a, i, b.as_mut_ptr(), 32768) as usize; String::from_utf16_lossy(&b[..n]) }).collect();
                f(a);
                reset_cursor();
                take(&l);
            }
            return 0;
        }
        // while a window is moved, Windows runs a loop of its own: the device goes on with a timer
        // (and a menu keeps it for itself when a key comes up)
        0x231 | 0x211 => { if m == 0x211 { release(); } t.modal = true; SetTimer(w, 1, 10, 0); }
        0x232 | 0x212 => {
            t.modal = false;
            KillTimer(w, 1);
            // from now on somebody wants it in this size, whichever way the device is held
            if m == 0x232 && !t.big && IsZoomed(w) == 0 { t.zoom = (t.at.r - t.at.l) as f32 / t.dev.0 as f32; }
        }
        0x113 => { if t.modal { step(); } return 0; }
        0x2e0 => { let r = &*(b as *const Rect); let d = (a & 0xffff) as i32; t.bar = 30 * d / 96; t.side = 36 * d / 96; if t.font != 0 { DeleteObject(t.font); t.font = 0; } SetWindowPos(w, 0, r.l, r.t, r.r - r.l, r.b - r.t, 0x14); return 0; }
        _ => {}
    }
    DefWindowProcW(w, m, a, b)
}
/// One turn of the device. Returns how long it can sleep.
unsafe fn step() -> u64 {
    let t = s();
    if t.busy { return 5_000_000; }
    t.busy = true;
    super::BEAT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let d = match t.turn { Some(f) => (*f)(), None => 5_000_000 };
    t.busy = false;
    d
}
/// The loop of the program: messages, a turn of the device, sleep.
pub fn run(turn: &mut dyn FnMut() -> u64) -> ! {
    unsafe {
        s().turn = Some(std::mem::transmute::<&mut dyn FnMut() -> u64, *mut dyn FnMut() -> u64>(turn));
        loop {
            messages();
            let mut d = step();
            let t = s();
            if !t.input.is_empty() || !t.asks.is_empty() { continue; }
            if t.helper != 0 { d = d.min(100_000_000); }
            if d > 200_000 {
                // the timer, and the bell of the sockets
                let (mut h, mut n) = ([0 as H; 3], 0);
                if t.tick != 0 { let due = -((d.min(3_600_000_000_000) / 100) as i64); if SetWaitableTimer(t.tick, &due, 0, 0, 0, 0) != 0 { h[0] = t.tick; n = 1; } }
                let ms = if n == 1 { u32::MAX } else { (d / 1_000_000).clamp(1, 60_000) as u32 };
                let bell = super::sock::bell();
                if bell != 0 { h[n] = bell; n += 1; }
                let at = n.wrapping_sub(1);
                // and that of the other hands
                let more = super::sock::hands();
                if more != 0 { h[n] = more; n += 1; }
                tinydroid_core::hands::sleep(|| if super::resting(|| MsgWaitForMultipleObjectsEx(n as u32, h.as_ptr(), ms, 0x4ff, 4)) as usize == at && bell != 0 { super::sock::heard(); });
            }
        }
    }
}
unsafe fn messages() { let mut m = Msg::default(); while PeekMessageW(&mut m, 0, 0, 0, 1) != 0 { TranslateMessage(&m); DispatchMessageW(&m); } }
/// Input in, pixels out.
pub fn pump(m: &mut Machine) {
    let t = s();
    // (while somebody drags it Windows has its own idea of how big it is)
    if t.askew && !t.modal {
        t.askew = false;
        unsafe { if !t.big && IsZoomed(t.wnd) == 0 && IsIconic(t.wnd) == 0 && (t.client.0 > t.client.1 - t.bar) != (t.dev.0 > t.dev.1) { let mut r = Rect::default(); GetWindowRect(t.wnd, &mut r); shape(r); } }
    }
    for i in std::mem::take(&mut t.input) {
        match i {
            In::Touch(a, x, y) => {
                if !m.keymap_editing() && m.wants_mouse(830) {
                    if a == 0 || a == 1 { m.key(a, 830, 0); }
                } else {
                    m.touch(a, x, y);
                }
            }
            In::Wheel(x, y, dx, dy, n) => m.wheel(x, y, dx, dy, n),
            In::Key(d, c, k) => m.key(!d as i32, c, k),
            In::MouseBtn(d, code) => {
                if m.wants_mouse(code) {
                    m.key(!d as i32, code, 0);
                } else if !d && (code == 831 || code == 833) && btn_ready(0) {
                    m.key(0, 4, 0);
                    m.key(1, 4, 0);
                }
            }
            In::Text(x) => m.text(&x),
            In::Half(x) => m.compose(&x),
        }
    }
    let r = std::mem::take(&mut t.again);
    if r.r > r.l { m.expose(IRect::new(r.l, r.t, r.r, r.b)); }
    if !t.shown {
        let f = *t.first.get_or_insert_with(Instant::now);
        if should_reveal(t.whole, t.drawn, t.old != 0, f.elapsed().as_millis()) { reveal(); }
        return;
    }
    if t.big && !t.gone && !t.up && t.moved.is_some_and(|m| m.elapsed() > Duration::from_secs(3)) { t.gone = true; unsafe { SetCursor(0); } }
    // nothing moves any more
    let still = |t: Option<Instant>| t.map_or(true, |n| n.elapsed() > Duration::from_millis(1500));
    if still(t.need) { if still(t.alone) { super::quick(false); } if carry::bytes() != 0 && fits() { carry::free(); t.whole = false; } }
    // once, when the app has begun with whatever it does
    if t.about && unsafe { GetTickCount64().wrapping_sub(SINCE) > 3000 } {
        t.about = false;
        eprintln!("computer: {}; screen {}x{} dpi {}, in a window of {}x{}, FPS {}{}", super::computer(), t.dev.0, t.dev.1, t.dots, t.at.r - t.at.l, t.at.b - t.at.t, t.fps, if t.game { ", game mode" } else { "" });
    }
}
/// The clock that all processes have
pub fn ms() -> u64 { unsafe { GetTickCount64() } }
/// The first picture is there: take the place of the window before.
fn reveal() {
    let t = s();
    t.shown = true;
    unsafe { SINCE = GetTickCount64(); }
    // from the moment on in which the last process let go of everything
    let took = std::env::var("TINYDROID_LEFT").ok().and_then(|v| { let mut w = v.split(' ').map(|x| x.parse::<u64>().ok()); Some((w.next()??, w.next()??)) });
    std::env::remove_var("TINYDROID_LEFT");
    eprintln!("the window is there{}", took.map_or(String::new(), |(a, b)| format!(", {} ms after the one before ended ({} of them with its files)", unsafe { SINCE.saturating_sub(a) }, b.saturating_sub(a))));
    layout();
    unsafe {
        let o = std::mem::take(&mut t.old);
        let mut r = Rect::default();
        if o == 0 || IsWindow(o) == 0 {
            let p = t.place;
            if p.r - p.l > 100 && p.b - p.t > 100 {
                let k = ((p.r - p.l - frame(0, 0).0 - side_w()) as f32 / t.dev.0 as f32).min((p.b - p.t - frame(0, 0).1 - t.bar) as f32 / t.dev.1 as f32);
                if k > 0.1 && (k < 0.98 || k > 1.02) { t.zoom = k; }
                shape(p);
            } else if t.dev.0 > t.dev.1 { GetWindowRect(t.wnd, &mut r); shape(r); }
            if t.wish { fill(true); }
            ShowWindow(t.wnd, 10);
            layout();
            SetForegroundWindow(t.wnd);
            return;
        }
        GetWindowRect(o, &mut r);
        // one without a title fills the monitor
        let was = GetWindowLongPtrW(o, -16) & 0xc0_0000 == 0;
        if IsIconic(o) != 0 { shape(r); ShowWindow(t.wnd, 7); }
        else if IsZoomed(o) != 0 && !t.wish { ShowWindow(t.wnd, 3); }
        else {
            let (edge, lies) = (frame(0, 0), t.dev.0 > t.dev.1);
            let (ow, oh) = ((r.r - r.l - edge.0 - side_w()) as f32, (r.b - r.t - edge.1 - t.bar) as f32);
            if !was && IsZoomed(o) == 0 {
                // as big as it was, whichever way the device was held
                let (w, h) = if (ow > oh) == lies { t.dev } else { (t.dev.1, t.dev.0) };
                let k = (ow / w as f32).min(oh / h as f32);
                if k > 0.1 && (k < 0.98 || k > 1.02) { t.zoom = k; } else { t.zoom = 1.; }
            }
            if !was && (ow > oh) == lies { SetWindowPos(t.wnd, 0, r.l, r.t, r.r - r.l, r.b - r.t, 0x14); } else { shape(r); }
            if t.wish { fill(true); }
            SetWindowPos(t.wnd, 0, 0, 0, 0, 0, 0x43);
        }
        layout();
        SetForegroundWindow(t.wnd);
        messages();
        PostMessageW(o, GONE, 0, 0);
    }
}
fn reap_helper(t: &mut State) {
    if t.helper != 0 && unsafe { WaitForSingleObject(t.helper, 0) } == 0 {
        let mut c = 1;
        unsafe { GetExitCodeProcess(t.helper, &mut c); CloseHandle(t.helper); }
        t.helper = 0;
        if c == 0 { if let Ok(p) = crate::disk::text(picked(&data())) { t.asks.push(match p.strip_prefix("say ") { Some(x) => Ask::Say(x.into()), None => Ask::Install(p) }); } }
    }
}
pub fn asks() -> Vec<Ask> {
    let t = s();
    reap_helper(t);
    if let Some(a) = DROP_ASK.lock().unwrap().take() { t.asks.push(a); }
    std::mem::take(&mut t.asks)
}
pub fn begin_close() {
    let t = s();
    t.closing = true;
    unsafe {
        close_vol_flyout();
        if t.wnd != 0 {
            SendMessageW(t.wnd, 0x001f, 0, 0);
            ShowWindow(t.wnd, 0);
        }
    }
}
/// The app has drawn itself.
pub fn drawn() { s().drawn = true; }
pub fn title(x: &str) { unsafe { SetWindowTextW(s().wnd, wide(x).as_ptr()); } }
pub fn yes(q: &str) -> bool { super::resting(|| unsafe { MessageBoxW(s().wnd, wide(q).as_ptr(), wide("Tinydroid").as_ptr(), 0x24) == 6 }) }
/// `q`: paragraphs. Without the heap, because it may be the heap that is broken
pub unsafe fn ask(q: &[&str], how: u32) -> i32 {
    static mut B: [u16; 1024] = [0; 1024];
    let mut n = 0;
    for p in q.iter().filter(|p| !p.is_empty()) { for c in (if n > 0 { "\n\n" } else { "" }).encode_utf16().chain(p.encode_utf16()) { if n < 1023 { B[n] = c; n += 1; } } }
    B[n] = 0;
    #[allow(static_mut_refs)]
    super::resting(|| MessageBoxW(if s().shown && how & 0x4_0000 == 0 { s().wnd } else { 0 }, B.as_ptr(), [84u16, 105, 110, 121, 100, 114, 111, 105, 100, 0].as_ptr(), how | 0x1_0000))
}
pub fn say(q: &[&str]) { unsafe { ask(q, 0x30); } }
/// The last message. Its window belongs to nobody, because the one of the device does not answer any more.
pub fn farewell() { unsafe { ask(&[tr!("Tinydroid stopped because of an error."), crate::details()], 0x5_0030); } }
/// The end. Libraries are not asked: some of them wait for threads that are gone already.
pub fn quit() -> ! { unsafe { close_vol_flyout(); } super::sound::stop(); end(0) }
/// The same for a run without a window. At the end of a process Windows stops its threads first, and whoever waits for one of them afterwards fails.
pub fn end(code: u32) -> ! { use std::io::Write; let _ = std::io::stdout().flush(); unsafe { TerminateProcess(GetCurrentProcess(), code); } std::process::exit(code as i32) }
pub fn shown() -> bool { s().shown }
/// Has the next process been asked to take the window?
pub fn leaving() -> bool { s().leaving }
/// Is there no process before this one that would go on if this one ends?
pub fn alone_here() -> bool { !s().leaving && (s().shown || s().old == 0) }
/// The device does not get on. Should it end? (Asked by another thread, and in front of everything: a question that belongs to a window waits until that one answers.)
pub fn stuck() -> bool {
    let q = if s().shown { [tr!("This app isn't responding."), "", tr!("Open it again? If not, Tinydroid keeps waiting.")] }
        else if alone_here() { [tr!("Tinydroid got stuck while starting."), crate::details(), tr!("Close Tinydroid?")] }
        else { [tr!("This app got stuck while opening."), crate::details(), tr!("Go back to the home screen?")] };
    unsafe { ask(&q, 0x4_0034) == 6 }
}

// ---- a process that breaks is followed by a new one ----
/// A command line that is ready before anything goes wrong, and where the numbers belong in it: whoever is in trouble needs neither memory nor locks for it.
struct Ready { line: [u16; 4096], at: usize }
/// For the app that runs here, and for the home screen
static mut RISE: [Ready; 2] = [const { Ready { line: [0; 4096], at: 0 } }; 2];
/// When the window appeared, in ms of the system
static mut SINCE: u64 = 0;
/// Error, process, the window: left, top, right, bottom, and where in the program it was; each as eight digits
const NUMBERS: usize = 7;
#[allow(static_mut_refs)]
pub fn remember(app: Option<&[String]>, home: &[String]) {
    let Ok(p) = std::env::current_exe() else { return };
    for (k, a) in [app, Some(home)].into_iter().enumerate() {
        let Some(a) = a else { continue };
        let mut l = vec![];
        quote(&mut l, &p.to_string_lossy());
        for x in a { quote(&mut l, x); }
        for x in ["--rose", &"0".repeat(NUMBERS * 8)] { quote(&mut l, x); }
        unsafe { let r = &mut RISE[k]; if l.len() < r.line.len() { r.line[..l.len()].copy_from_slice(&l); r.line[l.len()] = 0; r.at = l.len() - NUMBERS * 8; } }
    }
}
/// This process cannot go on: the app comes back in a new one, at the same place. An app that has not even run for half a minute gives way to the
/// home screen, or it would come back for ever. False: there is nobody who could follow.
#[allow(static_mut_refs)]
pub unsafe fn rise(code: u32) -> bool {
    let t = s();
    if !t.shown { return false; }
    let long = GetTickCount64().wrapping_sub(SINCE) > 30_000;
    let r = &mut RISE[if long && RISE[0].at != 0 { 0 } else { 1 }];
    // the home screen itself does not get on
    if r.at == 0 || !long && RISE[0].at == 0 { return false; }
    let mut w = Rect::default();
    if t.big { w = t.back; } else if IsIconic(t.wnd) == 0 { GetWindowRect(t.wnd, &mut w); }
    for (i, v) in [code, GetCurrentProcessId(), w.l as u32, w.t as u32, w.r as u32, w.b as u32, super::BROKE.load(std::sync::atomic::Ordering::Relaxed)].iter().enumerate() { for k in 0..8 { r.line[r.at + i * 8 + k] = b"0123456789abcdef"[(v >> (28 - 4 * k) & 15) as usize] as u16; } }
    let i = Startup { size: 104, text: [0; 3], nums: [0, 0, 0, 0, 0, 0, 0, 0x80], show: 0, res: 0, more: 0, std: [0; 3] };
    let mut o = Started { process: 0, thread: 0, pid: 0, tid: 0 };
    if CreateProcessW(std::ptr::null(), r.line.as_mut_ptr(), 0, 0, 0, 0, 0, std::ptr::null(), &i, &mut o) == 0 { return false; }
    one::give(o.process);
    AllowSetForegroundWindow(o.pid);
    true
}
/// For tests: as if this app had run for long
pub fn long_enough() { unsafe { SINCE = 0; } }
/// The other side: wait until the broken one is gone, and take its place. Returns what it died of, and where.
pub fn risen(v: &str) -> Option<(u32, u32)> {
    let n: Vec<u32> = (0..NUMBERS).filter_map(|i| u32::from_str_radix(v.get(i * 8..i * 8 + 8)?, 16).ok()).collect();
    if n.len() < NUMBERS { return None; }
    unsafe { let h = OpenProcess(0x10_0000, 0, n[1]); if h != 0 { WaitForSingleObject(h, 5000); CloseHandle(h); } }
    s().place = Rect { l: n[2] as i32, t: n[3] as i32, r: n[4] as i32, b: n[5] as i32 };
    Some((n[0], n[6]))
}
/// How a program finds its arguments again: quotes around them, and a backslash before a quote is doubled.
pub fn quote(o: &mut Vec<u16>, a: &str) {
    if !o.is_empty() { o.push(32); }
    if !a.is_empty() && !a.contains([' ', '\t', '"']) { o.extend(a.encode_utf16()); return; }
    o.push(34);
    let mut back = 0;
    for c in a.encode_utf16() { if c == 92 { back += 1; } else { if c == 34 { o.extend(vec![92; back + 1]); } back = 0; } o.push(c); }
    o.extend(vec![92; back]);
    o.push(34);
}
/// The way back to the home screen if the next app ends before it shows anything: a command line that
/// is ready before the heap goes, and where the reason belongs in it.
static mut BACK: [u16; 8192] = [0; 8192];
static mut WHY: usize = 0;
#[allow(static_mut_refs)]
unsafe fn back(code: u32) -> H {
    if WHY == 0 { return 0; }
    for i in 0..8 { BACK[WHY + i] = b"0123456789abcdef"[(code >> (28 - 4 * i) & 15) as usize] as u16; }
    // once is enough
    WHY = 0;
    let i = Startup { size: 104, text: [0; 3], nums: [0, 0, 0, 0, 0, 0, 0, 0x80], show: 0, res: 0, more: 0, std: [0; 3] };
    let mut o = Started { process: 0, thread: 0, pid: 0, tid: 0 };
    if CreateProcessW(std::ptr::null(), BACK.as_mut_ptr(), 0, 0, 0, 0, 0, std::ptr::null(), &i, &mut o) == 0 { return 0; }
    CloseHandle(o.thread);
    one::give(o.process);
    AllowSetForegroundWindow(o.pid);
    o.process
}
#[derive(Debug, Clone, Copy, PartialEq)]
struct Handoff { chained: bool, left: u32, wait: u32 }
#[derive(Debug, Clone, Copy, PartialEq)]
enum HandoffAction { Continue, Fallback(u32), KillAndFallback(u32), GiveUp }
impl Handoff {
    const fn new() -> Self { Self { chained: false, left: 100, wait: 450 } }
    fn on_exit(&mut self, code: u32) -> HandoffAction {
        if self.chained { return HandoffAction::Continue; }
        if code == 0 { self.chained = true; self.left = 100; HandoffAction::Continue } else { self.wait = 450; HandoffAction::Fallback(code) }
    }
    fn on_tick(&mut self) -> HandoffAction {
        if self.chained {
            self.left = self.left.saturating_sub(1);
            if self.left == 0 { HandoffAction::GiveUp } else { HandoffAction::Continue }
        } else {
            self.wait = self.wait.saturating_sub(1);
            if self.wait == 0 { self.wait = 450; HandoffAction::KillAndFallback(super::STUCK) } else { HandoffAction::Continue }
        }
    }
}
pub fn spawn_and_exit(args: &[String]) -> ! {
    let t = s();
    unsafe { close_vol_flyout(); if t.wnd != 0 { SendMessageW(t.wnd, 0x001f, 0, 0); } }
    super::sound::stop();
    one::let_go();
    let pid = std::process::id().to_string();
    if let Ok(p) = std::env::current_exe() {
        let _ = std::process::Command::new(p)
            .args(args)
            .args(["--wait-pid", &pid])
            .env_remove("TINYDROID_DATA")
            .env_remove("TINYDROID_LEFT")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
    super::handed_over();
    unsafe {
        if t.wnd != 0 { DestroyWindow(t.wnd); }
        TerminateProcess(GetCurrentProcess(), 0);
    }
    std::process::exit(0);
}
pub fn switch_to(args: &[String]) -> ! {
    let t = s();
    unsafe { close_vol_flyout(); if t.wnd != 0 { SendMessageW(t.wnd, 0x001f, 0, 0); } }
    super::sound::stop();
    let from = if t.shown { t.wnd } else { t.old };
    one::let_go();
    let exe = std::env::current_exe();
    let c = exe.and_then(|p| std::process::Command::new(p).args(args).args(["--from", &from.to_string(), "--swap"]).env_remove("TINYDROID_DATA").env_remove("TINYDROID_LEFT").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn());
    let c = match c { Ok(c) => c, Err(e) => { say(&[&tr!("Tinydroid can't start itself again: {0}", e)]); std::process::exit(1) } };
    use std::os::windows::io::IntoRawHandle;
    t.next = c.into_raw_handle() as H;
    super::handed_over();
    if t.shown { title("Tinydroid, switching session..."); }
    unsafe {
        AllowSetForegroundWindow(GetProcessId(t.next));
        if !t.shown { TerminateProcess(GetCurrentProcess(), 0); }
        t.leaving = true;
        carry::rest();
        super::mem::give_all();
        let mut left = 200;
        loop {
            messages();
            let r = MsgWaitForMultipleObjectsEx(1, &t.next, 100, 0x4ff, 4);
            if r == 0 || left == 0 { TerminateProcess(GetCurrentProcess(), 0); }
            if r == 258 { left -= 1; }
        }
    }
}
fn spawn_no_feedback(exe: &std::path::Path, args: &[String], inherit: bool) -> std::io::Result<H> {
    let mut cmd = Vec::new();
    quote(&mut cmd, &exe.to_string_lossy());
    for a in args { quote(&mut cmd, a); }
    cmd.push(0);
    let si = Startup { size: 104, text: [0; 3], nums: [0, 0, 0, 0, 0, 0, 0, 0x80], show: 0, res: 0, more: 0, std: [0; 3] };
    let mut pi = Started { process: 0, thread: 0, pid: 0, tid: 0 };
    if unsafe { CreateProcessW(std::ptr::null(), cmd.as_mut_ptr(), 0, 0, inherit as i32, 0, 0, std::ptr::null(), &si, &mut pi) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    unsafe { CloseHandle(pi.thread); }
    Ok(pi.process)
}
/// Start the next process and hand the window over.
pub fn next(args: &[String]) -> ! {
    let t = s();
    unsafe { close_vol_flyout(); if t.wnd != 0 { SendMessageW(t.wnd, 0x001f, 0, 0); } }
    super::sound::stop();
    let from = if t.shown { t.wnd } else { t.old };
    let exe = std::env::current_exe();
    if let Ok(p) = &exe {
        let mut l = vec![];
        quote(&mut l, &p.to_string_lossy());
        let mut a = args.iter();
        while let Some(x) = a.next() { if ["--open", "--adb-fds"].contains(&x.as_str()) { a.next(); } else { quote(&mut l, x); } }
        for x in ["--from", &from.to_string(), "--died", "00000000"] { quote(&mut l, x); }
        #[allow(static_mut_refs)]
        unsafe { if l.len() < BACK.len() { BACK[..l.len()].copy_from_slice(&l); BACK[l.len()] = 0; WHY = l.len() - 8; } }
    }
    let mut next_args = args.to_vec();
    next_args.push("--from".into());
    next_args.push(from.to_string());
    let h = match exe.and_then(|p| spawn_no_feedback(&p, &next_args, true)) { Ok(h) => h, Err(e) => { say(&[&tr!("Tinydroid can't start itself again: {0}", e)]); std::process::exit(1) } };
    t.next = h;
    one::give(t.next);
    one::let_go();
    super::handed_over();
    if t.shown { title(tr!("Tinydroid, opening...")); }
    unsafe {
        AllowSetForegroundWindow(GetProcessId(t.next));
        if !t.shown { TerminateProcess(GetCurrentProcess(), 0); }
        t.leaving = true;
        carry::rest();
        // the next one needs the memory more than we do
        super::mem::give_all();
        let mut h = Handoff::new();
        loop {
            messages();
            let r = MsgWaitForMultipleObjectsEx(if h.chained { 0 } else { 1 }, &t.next, 100, 0x4ff, 4);
            if r == 0 && !h.chained {
                let mut c = 0;
                GetExitCodeProcess(t.next, &mut c);
                if let HandoffAction::Fallback(c) = h.on_exit(c) {
                    super::last_line(format_args!("the next app ended with {c:x} before it showed anything\n"));
                    let nh = back(c);
                    if nh == 0 { say(&[tr!("Tinydroid stopped because of an error."), crate::details()]); TerminateProcess(GetCurrentProcess(), 1); }
                    CloseHandle(std::mem::replace(&mut t.next, nh));
                }
            }
            if r == 258 {
                match h.on_tick() {
                    HandoffAction::Continue => {}
                    HandoffAction::GiveUp => { TerminateProcess(GetCurrentProcess(), 1); }
                    HandoffAction::KillAndFallback(code) => {
                        super::last_line(format_args!("the next app did not show a window in time\n"));
                        TerminateProcess(t.next, 1);
                        let nh = back(code);
                        if nh == 0 { TerminateProcess(GetCurrentProcess(), 1); }
                        CloseHandle(std::mem::replace(&mut t.next, nh));
                    }
                    HandoffAction::Fallback(_) => {}
                }
            }
        }
    }
}

// ---- installing: in a process of its own, because the dialog brings half of the Explorer along ----
fn data() -> String { std::env::var("TINYDROID_DATA").unwrap_or_default() }
fn picked(d: &str) -> String { format!("{d}\\data\\cache\\picked") }
/// Let the user choose a file.
pub fn pick(f: Option<String>) { take(&f.into_iter().collect::<Vec<_>>()) }
/// Show a file or a folder in the Explorer.
pub fn explore(p: &str) {
    use std::os::windows::process::CommandExt;
    let p = std::path::absolute(p).unwrap_or_else(|_| p.into()).to_string_lossy().replace('/', "\\");
    if p.contains('"') { return; }
    let e = format!("{}\\explorer.exe", std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()));
    let _ = std::process::Command::new(e).raw_arg(if std::path::Path::new(&p).is_dir() { format!("\"{p}\"") } else { format!("/select,\"{p}\"") }).spawn();
}
static DROP_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static DROP_ASK: std::sync::Mutex<Option<Ask>> = std::sync::Mutex::new(None);
/// Bring files in, or ask for one if there are none.
fn take(f: &[String]) {
    let t = s();
    reap_helper(t);
    if t.helper != 0 { return; }
    if !f.is_empty() {
        if DROP_BUSY.compare_exchange(false, true, std::sync::atomic::Ordering::Acquire, std::sync::atomic::Ordering::Relaxed).is_err() { return; }
        let d = data();
        let owner = t.wnd;
        let files = f.to_vec();
        std::thread::spawn(move || {
            let ask = import_files(&d, &files, |msg| unsafe { MessageBoxW(owner, wide(msg).as_ptr(), wide("Tinydroid").as_ptr(), 0x30); });
            if let Some(a) = ask { *DROP_ASK.lock().unwrap() = Some(a); }
            DROP_BUSY.store(false, std::sync::atomic::Ordering::Release);
            wake();
        });
        return;
    }
    let _ = std::fs::remove_file(picked(&data()));
    let args = vec!["--pick".into(), data(), "--from".into(), t.wnd.to_string()];
    match std::env::current_exe().and_then(|p| spawn_no_feedback(&p, &args, false)) {
        Ok(h) => { unsafe { AllowSetForegroundWindow(GetProcessId(h)); } t.helper = h; }
        Err(_) => t.asks.push(Ask::Say(tr!("The file can't be opened.").into())),
    }
}
fn import_files(d: &str, files: &[String], mut tell: impl FnMut(&str)) -> Option<Ask> {
    let (mut app, mut kept) = (None, vec![]);
    let _ = std::fs::create_dir_all(format!("{d}\\data\\app"));
    for f in files {
        let p = std::path::Path::new(f);
        let ext = p.extension().map_or(String::new(), |x| x.to_string_lossy().to_lowercase());
        let pack = crate::parts::archive(p);
        let ext = if pack { ext } else if ext == "apk" { ext } else { String::new() };
        if ext.is_empty() || p.is_dir() { match keep(d, p) { Ok(n) => kept.push(n), Err(e) => tell(&tr!("{0} can't be copied: {1}", f, e)) } continue; }
        let n: String = p.file_stem().map_or("app".into(), |x| x.to_string_lossy().chars().map(|c| if c.is_alphanumeric() || " ._-()".contains(c) { c } else { '_' }).collect::<String>());
        let (mut n, mut k) = (n.trim().to_string(), 2);
        let place = |n: &str| format!("{d}\\data\\app\\{n}.{ext}");
        let same = std::fs::canonicalize(f).ok().is_some_and(|a| std::fs::canonicalize(place(&n)).ok() == Some(a));
        if !same { let b = n.clone(); while std::path::Path::new(&place(&n)).exists() { n = format!("{b}-{k}"); k += 1; } }
        let to = place(&n);
        if !same && !(pack && std::fs::hard_link(f, &to).is_ok()) && !super::fs::copy(f, &to) { tell(&tr!("The file can't be copied to {0}", format!("{d}\\data\\app"))); continue; }
        app = Some(format!("/data/app/{n}.{ext}"));
    }
    match (app, kept.len()) {
        (Some(a), _) => Some(Ask::Install(a)),
        (None, 0) => None,
        (None, 1) => Some(Ask::Say(tr!("Copied to Downloads: {0}", kept[0]))),
        (None, n) => Some(Ask::Say(tr!("{0} {0|file|files} copied to Downloads", n))),
    }
}
#[repr(C)] struct Dialog { size: u32, owner: H, inst: H, filter: *const u16, custom: usize, ncustom: u32, index: u32, file: *mut u16, nfile: u32, title: usize, ntitle: u32, dir: usize, head: *const u16, flags: u32, off: u16, ext: u16, def: usize, data: usize, hook: usize, tmpl: usize, r1: usize, r2: u32, ex: u32 }
/// Put a file or a folder of the computer into Download. Returns its name there.
fn keep(d: &str, f: &std::path::Path) -> std::io::Result<String> {
    fn copy(a: &std::path::Path, b: &std::path::Path) -> std::io::Result<()> {
        if !a.is_dir() { return std::fs::copy(a, b).map(|_| ()); }
        std::fs::create_dir_all(b)?;
        for e in std::fs::read_dir(a)? { let e = e?; copy(&e.path(), &b.join(e.file_name()))?; }
        Ok(())
    }
    let to = std::path::PathBuf::from(format!("{d}\\storage\\emulated\\0\\Download"));
    std::fs::create_dir_all(&to)?;
    let part = |x: Option<&std::ffi::OsStr>| x.map_or(String::new(), |x| x.to_string_lossy().into_owned());
    let (a, z) = if f.is_dir() { (part(f.file_name()), String::new()) } else { (part(f.file_stem()), f.extension().map_or(String::new(), |x| format!(".{}", x.to_string_lossy()))) };
    let mut n = format!("{a}{z}");
    let mut k = 1;
    while to.join(&n).exists() { n = format!("{a} ({k}){z}"); k += 1; }
    copy(f, &to.join(&n))?;
    Ok(n)
}
/// The helper's work. Copies an APK to the installed apps and anything else into Download, and writes down what came of it.
pub fn helper(d: &str, owner: H, files: &[String]) -> i32 {
    aware();
    let mut files = files.to_vec();
    if files.is_empty() {
        let p = far("comdlg32.dll", c"GetOpenFileNameW");
        if p == 0 { return 2; }
        let p: unsafe extern "system" fn(*mut Dialog) -> i32 = unsafe { std::mem::transmute(p) };
        // extensions of the Explorer come along with the dialog, and they are COM objects
        let c = far("ole32.dll", c"CoInitializeEx");
        if c != 0 { let c: unsafe extern "system" fn(usize, u32) -> i32 = unsafe { std::mem::transmute(c) }; unsafe { c(0, 2 | 4); } }
        let mut b = vec![0u16; 32768];
        let (filter, head) = (wide(&format!("{} (*.apk, *.xapk, *.apks, *.apkm, *.apk+, *.zip)\0*.apk;*.xapk;*.apks;*.apkm;*.apk+;*.zip\0{}\0*.*\0", tr!("Android apps"), tr!("All files"))), wide(tr!("Open APK")));
        let mut o: Dialog = unsafe { std::mem::zeroed() };
        o.size = std::mem::size_of::<Dialog>() as u32;
        o.owner = owner;
        o.filter = filter.as_ptr();
        o.file = b.as_mut_ptr();
        o.nfile = 32768;
        o.head = head.as_ptr();
        o.flags = 0x8_0000 | 0x1000 | 0x800 | 0x4 | 0x8;
        if unsafe { p(&mut o) } == 0 { return 3; }
        files.push(String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]));
    }
    let ask = import_files(d, &files, |x| unsafe { MessageBoxW(owner, wide(x).as_ptr(), wide("Tinydroid").as_ptr(), 0x30); });
    let r = match ask { Some(Ask::Install(a)) => a, Some(Ask::Say(s)) => format!("say {s}"), _ => return 4 };
    let _ = std::fs::write(picked(d), r);
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fullscreen_pointer_mapping_properties() {
        let sizes = [(720, 1280), (1080, 1920), (1280, 720), (1920, 1080), (2560, 1440), (1366, 768), (864, 1536)];
        for &cw_ch in &sizes {
            for &dev in &sizes {
                let r = inside(cw_ch, dev);
                assert!(r.l >= 0 && r.t >= 0 && r.r <= cw_ch.0 && r.b <= cw_ch.1);
                assert!(r.r > r.l && r.b > r.t);
                let (x0, y0) = map_point(r, dev, r.l, r.t);
                let (x1, y1) = map_point(r, dev, r.r, r.b);
                let (xm, ym) = map_point(r, dev, (r.l + r.r) / 2, (r.t + r.b) / 2);
                assert!((x0 - 0.0).abs() < 1e-3 && (y0 - 0.0).abs() < 1e-3);
                assert!((x1 - dev.0 as f32).abs() < 1e-2 && (y1 - dev.1 as f32).abs() < 1e-2);
                assert!((xm - dev.0 as f32 / 2.0).abs() <= 2.0 && (ym - dev.1 as f32 / 2.0).abs() <= 2.0);
            }
        }
    }
    #[test]
    fn compact_bars_layout_properties() {
        let (bar, side) = (30, 36);
        for &(cw, ch) in &[(516, 884), (854, 480), (1316, 750), (1920, 1080)] {
            for collapsed in [false, true] {
                let anim = if collapsed { 0.0 } else { 1.0 };
                let mut rects: Vec<(i32, i32, i32, i32)> = Vec::new();
                for i in 0..(BOTTOM + SIDE_BTNS) {
                    let r = btn_rect_for((cw, ch), bar, side, anim, collapsed, false, false, i);
                    if collapsed && i > BOTTOM {
                        assert_eq!(r, Rect::default());
                    } else {
                        assert!(r.r > r.l && r.b > r.t && r.l >= 0 && r.t >= 0 && r.r <= cw && r.b <= ch);
                        assert_eq!(hit_button((cw, ch), bar, side, anim, collapsed, false, false, (r.l + r.r) / 2, (r.t + r.b) / 2), i);
                        for prev in &rects {
                            let overlap = r.l < prev.2 && r.r > prev.0 && r.t < prev.3 && r.b > prev.1;
                            assert!(!overlap, "button {i} overlaps on {cw}x{ch}");
                        }
                        rects.push((r.l, r.t, r.r, r.b));
                    }
                }
                assert_eq!(hit_button((cw, ch), bar, side, anim, collapsed, true, false, cw - 2, ch - 2), -1);
            }
            let mid_r = btn_rect_for((cw, ch), bar, side, 0.3, false, false, false, BOTTOM + 1);
            assert_eq!(mid_r, Rect::default());
            let cuts = fullscreen_cut((cw, ch), ch - bar, cw - side, true, true);
            assert_eq!((cuts[0].t, cuts[0].b), (ch - bar, ch));
            assert_eq!((cuts[1].l, cuts[1].r, cuts[1].b), (cw - side, cw, ch - bar));
            assert_eq!(fullscreen_cut((cw, ch), ch, cw, true, false), [Rect::default(); 2]);
        }
        let w0 = side_w_for(side, 0.0, false, false);
        let wm = side_w_for(side, 0.5, false, false);
        let w1 = side_w_for(side, 1.0, false, false);
        assert!(w0 >= 18 && w0 < wm && wm < w1 && w1 == side);
        assert_eq!(side_w_for(side, 1.0, true, false), 0);
    }

    #[test]
    fn volume_slider_properties() {
        for dpi in [96, 120, 144, 192] {
            let l = vol_layout(dpi);
            assert!(l.w > 0 && l.h > l.w);
            assert!(l.label.b <= l.track.t && l.track.b < l.mute.t && l.mute.b < l.h);
            assert!(l.track.l > 0 && l.track.r < l.w && l.mute.l > 0 && l.mute.r < l.w);
            assert_eq!(vol_from_y(l.track, l.track.t - 20), 100);
            assert_eq!(vol_from_y(l.track, l.track.t), 100);
            assert_eq!(vol_from_y(l.track, l.track.b), 0);
            assert_eq!(vol_from_y(l.track, l.track.b + 20), 0);
            let mut prev = 100u8;
            for y in l.track.t..=l.track.b {
                let v = vol_from_y(l.track, y);
                assert!(v <= prev, "non-monotonic at dpi={dpi} y={y}");
                prev = v;
            }
            for v in (0..=100u8).step_by(5) {
                let y = vol_thumb_y(l.track, v);
                assert!(y >= l.track.t && y <= l.track.b);
                assert!(vol_from_y(l.track, y).abs_diff(v) <= 1);
            }
        }
        assert_eq!(vol_step(98, 5), 100);
        assert_eq!(vol_step(2, -5), 0);
        assert_eq!(vol_toggle_mute(80, false, 80), (80, true, 80));
        assert_eq!(vol_toggle_mute(80, true, 80), (80, false, 80));
        assert_eq!(vol_toggle_mute(0, true, 65), (65, false, 65));
        assert_eq!(vol_toggle_mute(0, false, 0), (50, false, 50));

        let lay = vol_layout(96);
        let mut hashes = Vec::new();
        unsafe {
            let dc = CreateCompatibleDC(0);
            let font = CreateFontW(-12, 0, 0, 0, 500, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr());
            let mut px = 0usize;
            let bmi = Bmi { size: 40, w: lay.w, h: -lay.h, planes: 1, bits: 32, comp: 0, image: 0, xp: 0, yp: 0, used: 0, imp: 0, mask: [0; 3] };
            let bmp = CreateDIBSection(dc, &bmi, 0, &mut px, 0, 0);
            assert_ne!(bmp, 0);
            let old = SelectObject(dc, bmp);
            let buf = std::slice::from_raw_parts(px as *const u32, (lay.w * lay.h) as usize);
            for (vol, muted) in [(0, false), (50, false), (100, false), (75, true)] {
                render_vol_flyout(dc, &lay, vol, muted, false, font);
                GdiFlush();
                let mut h = 0xcbf2_9ce4_8422_2325u64;
                let mut non_bg = 0usize;
                for &p in buf {
                    let rgb = p & 0x00ff_ffff;
                    h = (h ^ rgb as u64).wrapping_mul(0x100_0000_01b3);
                    if rgb != 0x000a_0f1c { non_bg += 1; }
                }
                assert!(non_bg > 100, "blank render for vol={vol} muted={muted}");
                hashes.push(h);
            }
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteObject(font);
            DeleteDC(dc);
        }
        assert_ne!(hashes[0], hashes[1]);
        assert_ne!(hashes[1], hashes[2]);
        assert_eq!(hashes[0], hashes[3]);
    }

    #[test]
    fn button_spam_coalescing_and_cooldown_properties() {
        let mut asks = Vec::new();
        for i in 0..100u32 {
            push_ask(&mut asks, Ask::Home);
            push_ask(&mut asks, Ask::Turn);
            push_ask(&mut asks, Ask::Keymap);
            push_ask(&mut asks, Ask::Shot);
            push_ask(&mut asks, Ask::Update);
            push_ask(&mut asks, Ask::Net);
            push_ask(&mut asks, Ask::Meter);
            push_ask(&mut asks, Ask::Full(i % 2 == 0));
            push_ask(&mut asks, Ask::Fps(RATES[(i as usize) % RATES.len()]));
            push_ask(&mut asks, Ask::Game(["auto", "on", "off"][(i as usize) % 3]));
            push_ask(&mut asks, Ask::Volume((i % 101) as u8, i % 3 == 0));
            push_ask(&mut asks, Ask::SwitchSession(format!("s{}", i % 4), i % 2 == 1));
            push_ask(&mut asks, Ask::Close);
        }
        assert_eq!(asks.iter().filter(|a| matches!(a, Ask::Home)).count(), 1);
        assert_eq!(asks.iter().filter(|a| matches!(a, Ask::Turn)).count(), 1);
        assert_eq!(asks.iter().filter(|a| matches!(a, Ask::Keymap)).count(), 1);
        assert_eq!(asks.iter().filter(|a| matches!(a, Ask::Shot)).count(), 1);
        assert_eq!(asks.iter().filter(|a| matches!(a, Ask::Update)).count(), 1);
        assert_eq!(asks.iter().filter(|a| matches!(a, Ask::Net)).count(), 1);
        assert_eq!(asks.iter().filter(|a| matches!(a, Ask::Meter)).count(), 1);
        assert_eq!(asks.iter().filter(|a| matches!(a, Ask::Full(_))).count(), 1);
        assert!(asks.contains(&Ask::Full(false)));
        assert_eq!(asks.iter().filter(|a| matches!(a, Ask::Fps(_))).count(), 1);
        assert!(asks.contains(&Ask::Fps(RATES[99 % RATES.len()])));
        assert_eq!(asks.iter().filter(|a| matches!(a, Ask::Game(_))).count(), 1);
        assert!(asks.contains(&Ask::Game("auto")));
        assert_eq!(asks.iter().filter(|a| matches!(a, Ask::Volume(_, _))).count(), 1);
        assert!(asks.contains(&Ask::Volume(99, true)));
        assert_eq!(asks.iter().filter(|a| matches!(a, Ask::SwitchSession(_, _))).count(), 1);
        assert!(asks.contains(&Ask::SwitchSession("s3".into(), true)));
        assert_eq!(asks.iter().filter(|a| matches!(a, Ask::Close)).count(), 2);

        let mut ordered = Vec::new();
        push_ask(&mut ordered, Ask::Install("a.apk".into()));
        push_ask(&mut ordered, Ask::Install("b.apk".into()));
        push_ask(&mut ordered, Ask::Say("hi".into()));
        push_ask(&mut ordered, Ask::Say("bye".into()));
        assert_eq!(ordered.len(), 4);

        let t0 = Instant::now();
        for (idx, &cd) in BTN_COOLDOWN_MS.iter().enumerate() {
            assert!(cooldown_ok(None, t0, cd), "btn {idx} first press must pass");
            if cd > 0 {
                assert!(!cooldown_ok(Some(t0), t0 + Duration::from_millis(cd - 1), cd), "btn {idx} spam must be blocked");
                assert!(cooldown_ok(Some(t0), t0 + Duration::from_millis(cd), cd), "btn {idx} after cooldown must pass");
            } else {
                assert!(cooldown_ok(Some(t0), t0, cd), "btn {idx} zero-cooldown must pass");
            }
        }
    }

    #[test]
    fn handoff_and_reveal_no_freeze_properties() {
        for whole in [false, true] {
            for drawn in [false, true] {
                for has_old in [false, true] {
                    assert!(should_reveal(whole, drawn, has_old, 2501), "stuck hidden for whole={whole} drawn={drawn} has_old={has_old}");
                    let mut seen = false;
                    for ms in (0..=2600u128).step_by(50) {
                        let r = should_reveal(whole, drawn, has_old, ms);
                        if seen { assert!(r, "reveal must be monotonic"); }
                        if r { seen = true; }
                    }
                    assert!(seen);
                }
            }
        }
        assert!(should_reveal(true, true, true, 0));
        assert!(!should_reveal(true, false, true, 1000));
        assert!(should_reveal(true, false, true, 1501));
        assert!(should_reveal(true, false, false, 301));
        assert!(!should_reveal(false, true, true, 500));
        assert!(should_reveal(false, true, true, 601));

        let mut h = Handoff::new();
        for _ in 0..449 { assert_eq!(h.on_tick(), HandoffAction::Continue); }
        assert_eq!(h.on_tick(), HandoffAction::KillAndFallback(super::super::STUCK));

        let mut h2 = Handoff::new();
        assert_eq!(h2.on_exit(0xc000_0005), HandoffAction::Fallback(0xc000_0005));
        assert!(!h2.chained);

        let mut h3 = Handoff::new();
        assert_eq!(h3.on_exit(0), HandoffAction::Continue);
        assert!(h3.chained);
        for _ in 0..99 { assert_eq!(h3.on_tick(), HandoffAction::Continue); }
        assert_eq!(h3.on_tick(), HandoffAction::GiveUp);
    }

    #[test]
    fn drag_drop_import_in_process_property() {
        let base = std::env::temp_dir().join(format!("td_drop_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let data = base.join("data");
        let src = base.join("src");
        std::fs::create_dir_all(&src).unwrap();
        let apk1 = src.join("demo.apk");
        let apk2 = src.join("demo.apk");
        let txt = src.join("note.txt");
        std::fs::write(&apk1, b"PK\x03\x04fakeapk").unwrap();
        std::fs::write(&txt, b"hello").unwrap();
        let d = data.to_string_lossy().into_owned();
        let mut errs = Vec::new();

        assert_eq!(import_files(&d, &[], |e| errs.push(e.to_string())), None);
        assert_eq!(import_files(&d, &[apk1.to_string_lossy().into_owned()], |e| errs.push(e.to_string())), Some(Ask::Install("/data/app/demo.apk".into())));
        assert_eq!(import_files(&d, &[apk2.to_string_lossy().into_owned()], |e| errs.push(e.to_string())), Some(Ask::Install("/data/app/demo-2.apk".into())));
        assert!(data.join("data\\app\\demo.apk").is_file());
        assert!(data.join("data\\app\\demo-2.apk").is_file());
        assert_eq!(import_files(&d, &[txt.to_string_lossy().into_owned()], |e| errs.push(e.to_string())), Some(Ask::Say("Copied to Downloads: note.txt".into())));
        assert_eq!(import_files(&d, &[txt.to_string_lossy().into_owned()], |e| errs.push(e.to_string())), Some(Ask::Say("Copied to Downloads: note (1).txt".into())));
        assert!(errs.is_empty(), "unexpected errors: {errs:?}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn rotation_sidebar_never_clipped_by_viewport_property() {
        let (bar, side) = (30, 36);
        let pairs = [((854, 480), (480, 854)), ((1280, 720), (720, 1280)), ((1920, 1080), (1080, 1920))];
        for &(land, port) in &pairs {
            for &dev in &[land, port] {
                for collapsed in [false, true] {
                    let anim = if collapsed { 0.0 } else { 1.0 };
                    let sw = side_w_for(side, anim, false, false);
                    let cw = dev.0 + sw;
                    let ch = dev.1 + bar;
                    let at = inside((cw - sw, ch - bar), dev);
                    assert!(at.r <= cw - sw && at.b <= ch - bar, "viewport {at:?} clips bar for dev={dev:?} collapsed={collapsed}");
                    for i in 0..(BOTTOM + SIDE_BTNS) {
                        let r = btn_rect_for((cw, ch), bar, side, anim, collapsed, false, false, i);
                        if r.r <= r.l || r.b <= r.t { continue; }
                        if i < BOTTOM {
                            assert!(r.t >= at.b, "bottom btn {i} clipped by viewport for dev={dev:?}");
                        } else {
                            assert!(r.l >= at.r, "sidebar btn {i} clipped by viewport for dev={dev:?} collapsed={collapsed}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn physical_rotate_pointer_and_size_properties() {
        let dev = (480, 854);
        assert_eq!(phys_size(dev, 0), (480, 854));
        assert_eq!(phys_size(dev, 1), (854, 480));
        assert_eq!(phys_size(dev, 2), (480, 854));
        assert_eq!(phys_size(dev, 3), (854, 480));
        // 90 CW: display top-left -> Android bottom-left (0, dh); top-right -> (0, 0); bottom-right -> (dw, 0)
        let r90 = Rect { l: 0, t: 0, r: 854, b: 480 };
        assert_eq!(map_point_rot(r90, dev, 1, 0, 0), (0., 854.));
        assert_eq!(map_point_rot(r90, dev, 1, 854, 0), (0., 0.));
        assert_eq!(map_point_rot(r90, dev, 1, 0, 480), (480., 854.));
        assert_eq!(map_point_rot(r90, dev, 1, 854, 480), (480., 0.));
        // 180: display top-left -> (dw, dh), bottom-right -> (0, 0)
        let r180 = Rect { l: 0, t: 0, r: 480, b: 854 };
        assert_eq!(map_point_rot(r180, dev, 2, 0, 0), (480., 854.));
        assert_eq!(map_point_rot(r180, dev, 2, 480, 854), (0., 0.));
        // 270 CW: display top-left -> (dw, 0), bottom-left -> (0, 0), bottom-right -> (0, dh)
        assert_eq!(map_point_rot(r90, dev, 3, 0, 0), (480., 0.));
        assert_eq!(map_point_rot(r90, dev, 3, 0, 480), (0., 0.));
        assert_eq!(map_point_rot(r90, dev, 3, 854, 480), (0., 854.));
    }

    #[test]
    fn rot_flyout_layout_properties() {
        for dpi in [96, 120, 144, 192] {
            let lay = rot_layout(dpi);
            assert!(lay.w > 0 && lay.h > 0 && lay.sep_y > lay.rows[0].b && lay.sep_y < lay.rows[1].t);
            for (i, r) in lay.rows.iter().enumerate() {
                assert!(r.l >= 0 && r.t >= 0 && r.r <= lay.w && r.b <= lay.h && r.r > r.l && r.b > r.t);
                assert_eq!(rot_hit(&lay, (r.l + r.r) / 2, (r.t + r.b) / 2), i as i32);
                for (j, o) in lay.rows.iter().enumerate() {
                    if i != j { assert!(!(r.l < o.r && r.r > o.l && r.t < o.b && r.b > o.t)); }
                }
            }
            assert_eq!(rot_hit(&lay, 0, 0), -1);
            assert_eq!(rot_hit(&lay, lay.w / 2, lay.sep_y), -1);
        }
    }

    #[test]
    fn clipboard_dib_and_bg_mute_properties() {
        // 2x2 RGBA: top-left red (R=0x11,G=0x22,B=0x33,A=0xff), bottom-right blue
        let px = [0xff33_2211u32, 0xff00_0000, 0xff00_0000, 0xffaa_bbcc];
        let dib = rgba_to_dib(2, 2, &px);
        assert_eq!(dib.len(), 40 + 16);
        assert_eq!(u32::from_le_bytes(dib[0..4].try_into().unwrap()), 40);
        assert_eq!(i32::from_le_bytes(dib[4..8].try_into().unwrap()), 2);
        assert_eq!(i32::from_le_bytes(dib[8..12].try_into().unwrap()), 2);
        // Bottom-up: row 0 in DIB is bottom row of input -> pixel (1,1) at offset 40 + 4 is BGRA [0xaa, 0xbb, 0xcc, 0xff]
        assert_eq!(&dib[44..48], &[0xaa, 0xbb, 0xcc, 0xff]);
        // Top row of input -> row 1 in DIB -> pixel (0,0) at offset 40 + 8 is BGRA [0x33, 0x22, 0x11, 0xff]
        assert_eq!(&dib[48..52], &[0x33, 0x22, 0x11, 0xff]);
        // Background mute effective volume
        assert_eq!(effective_vol(80, false, false, true), 80);
        assert_eq!(effective_vol(80, false, true, false), 80);
        assert_eq!(effective_vol(80, false, true, true), 0);
        assert_eq!(effective_vol(80, true, false, false), 0);
    }
}
