//! Keys for games: what a key does in the app in front, as whoever sits at the window has chosen it for that app. One press of a key is one finger or one other key,
//! and that is all there can be: nothing here presses twice, plays back several presses or waits for a time to come. The only clock is that of a swipe, which needs a
//! moment to get from one place to the other. What programs send does not come through here (robot.rs).
//!
//! The map of an app is the file /data/system/keys/<package>, a line for each key (written by tinydroid/Keymap.java). Keyboard keys have the numbers of Android, gamepad inputs use the range below; places are parts
//! of the width and of the height of the screen, and how far a stick goes is a part of the shorter side.
//!     tap 62 0.5 0.9                    a finger that is there as long as the key is down
//!     swipe 45 0.2 0.5 0.8 0.5          a finger that goes from one place to another and lifts
//!     stick 51 29 47 32 0.2 0.8 0.15    a finger that goes up, left, down and right from its place, or two of them at once
//!     key 38 66                         another key
//!     off                               for now every key is what it is
use crate::fw::os::InputEv;
use crate::vm::Vm;

/// So long a swipe takes, and so long it is from one step of it to the next, in ns
const WAY: u64 = 150_000_000;
const STICK_WAY: u64 = 48_000_000;
const STICK_TURN: u64 = 24_000_000;
const RAPID_HOLD: u64 = 40_000_000;
const RAPID_GAP: u64 = 45_000_000;
const PACE: u64 = 8_000_000;
/// Host-only sources: standard gamepad buttons, then left stick up, down, left and right. 820 cancels the pad.
pub const PAD: std::ops::Range<i32> = 800..820;
/// Host-only mouse button sources: 830=LMB, 831=RMB, 832=MMB, 833=M4 (X1), 834=M5 (X2).
pub const MOUSE: std::ops::Range<i32> = 830..835;
fn host_only(code: i32) -> bool { PAD.contains(&code) || MOUSE.contains(&code) }
/// Home and Back are never anything else: there is always a way out.
const OUT: [i32; 2] = [3, 4];
/// Ctrl+Shift+F9 opens the layer in which the map is made, and closes it (tinydroid/KeyEditor.java).
const EDIT: (i32, i32) = (139, 0x1001);
/// Ctrl and Shift, on the left and on the right
const WITH: [i32; 4] = [113, 114, 59, 60];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Does { Tap, Rapid, Swipe, Stick, Key(i32) }
struct Entry { does: Does, keys: [i32; 4], at: [f32; 4], down: u8, since: Option<u64>, dur: u64, from: [f32; 2], cur: [f32; 2] }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Act { /* down, up or move, which finger, where on the screen */ Touch(i32, i32, f32, f32), /* down or up, and which one */ Key(i32, i32), /* for the layer in which the map is made */ Pressed(i32), Edit }
#[derive(Default)]
pub struct Map { all: Vec<Entry>, /* keys that are down and that the app knows nothing of */ held: Vec<i32>, /* somebody writes text */ pub typing: bool, /* the map is being made */ edit: bool, /* Ctrl or Shift, if one of them went down last while it is */ alone: Option<i32>, /* when swipes went on last */ went: u64, out: Vec<Act> }

/// A line of the file; None: nobody understands it
fn entry(l: &str) -> Option<Entry> {
    let w: Vec<&str> = l.split_ascii_whitespace().collect();
    let key = |i: usize| w.get(i).and_then(|k| k.parse().ok()).filter(|k| (1..1000).contains(k));
    let part = |i: usize| w.get(i).and_then(|p| p.parse().ok()).filter(|p| (0. ..=1.).contains(p));
    let (does, n, m) = match *w.first()? { "tap" => (Does::Tap, 1, 2), "rapid" => (Does::Rapid, 1, 2), "swipe" => (Does::Swipe, 1, 4), "stick" => (Does::Stick, 4, 3), "key" => (Does::Key(key(2).filter(|k| !(PAD.start..=PAD.end).contains(k) && !MOUSE.contains(k))?), 1, 0), _ => return None };
    let (mut keys, mut at) = ([0; 4], [0.; 4]);
    for i in 0..n { keys[i] = key(1 + i).filter(|k| !OUT.contains(k) && *k != PAD.end)?; }
    for i in 0..m { at[i] = part(1 + n + i)?; }
    Some(Entry { does, keys, at, down: 0, since: None, dur: 0, from: [0.; 2], cur: [0.; 2] })
}
fn read(s: &str) -> Vec<Entry> { if s.lines().any(|l| l.trim() == "off") { vec![] } else { s.lines().filter_map(entry).collect() } }
/// A place on a screen of this size, and never beside it
fn on((w, h): (f32, f32), x: f32, y: f32) -> (f32, f32) { (x.clamp(0., w - 1.), y.clamp(0., h - 1.)) }
impl Entry {
    fn first(&self, s: (f32, f32)) -> (f32, f32) { on(s, self.at[0] * s.0, self.at[1] * s.1) }
    fn stick_target(&self, s: (f32, f32)) -> (f32, f32) {
        let k = |b: u8| (self.down >> b & 1) as f32;
        let (x, y) = (k(3) - k(1), k(2) - k(0));
        let far = self.at[2] * s.0.min(s.1) / x.hypot(y).max(1.);
        on(s, self.at[0] * s.0 + x * far, self.at[1] * s.1 + y * far)
    }
    fn stick_at(&self, now: u64, s: (f32, f32)) -> (f32, f32) {
        let to = self.stick_target(s);
        let Some(since) = self.since.filter(|_| self.dur != 0) else { return if self.cur != [0., 0.] || self.down != 0 { on(s, self.cur[0] * s.0, self.cur[1] * s.1) } else { to }; };
        let t = (now.saturating_sub(since) as f32 / self.dur as f32).min(1.);
        let (fx, fy) = (self.from[0] * s.0, self.from[1] * s.1);
        on(s, fx + (to.0 - fx) * t, fy + (to.1 - fy) * t)
    }
    fn set_cur(&mut self, p: (f32, f32), s: (f32, f32)) { self.cur = [p.0 / s.0.max(1.), p.1 / s.1.max(1.)]; }
    fn swipe(&self, now: u64, s: (f32, f32)) -> (f32, f32) {
        let t = (now.saturating_sub(self.since.unwrap_or(now)) as f32 / WAY as f32).min(1.);
        on(s, (self.at[0] + (self.at[2] - self.at[0]) * t) * s.0, (self.at[1] + (self.at[3] - self.at[1]) * t) * s.1)
    }
}
impl Map {
    /// A key goes down (0) or comes up (1). If the app is not to hear of it, what comes of it instead is in `out`.
    fn key(&mut self, action: i32, code: i32, meta: i32, now: u64, s: (f32, f32)) -> bool {
        if code == PAD.end {
            // A swipe can still be moving after its button came up. Leave the keyboard and mouse alone.
            for k in PAD { self.key(1, k, 0, now, s); }
            for (i, e) in self.all.iter_mut().enumerate() {
                if e.does == Does::Swipe && e.since.is_some() && PAD.contains(&e.keys[0]) {
                    let p = e.swipe(now, s);
                    self.out.push(Act::Touch(1, i as i32 + 1, p.0, p.1));
                    e.since = None;
                }
            }
            return true;
        }
        let held = self.held.iter().position(|k| *k == code);
        if action == 0 {
            // whoever holds a key down has pressed it once
            if held.is_some() { return true; }
            let done = code == EDIT.0 && meta & EDIT.1 == EDIT.1;
            if done || self.edit && code != OUT[0] {
                self.held.push(code);
                // (whoever closes the layer presses Ctrl and Shift first: they are meant when they come up and nothing has come after them)
                self.alone = Some(code).filter(|k| WITH.contains(k));
                if self.alone.is_none() { self.out.push(if done { Act::Edit } else { Act::Pressed(code) }); }
                return true;
            }
            if self.typing { return host_only(code); }
        } else if let Some(i) = held {
            self.held.swap_remove(i);
            if self.alone == Some(code) { self.alone = None; self.out.push(Act::Pressed(code)); }
        } else { return host_only(code); }
        let Some((i, k)) = self.all.iter().enumerate().find_map(|(i, e)| e.keys.iter().position(|x| *x == code && code > 0).map(|k| (i, k))) else { return action != 0 || host_only(code) };
        // each entry has one finger at most, and 0 is that of the mouse
        let (e, who, out) = (&mut self.all[i], i as i32 + 1, &mut self.out);
        let was = e.down;
        if action == 0 { self.held.push(code); e.down |= 1 << k; } else { e.down &= !(1 << k); }
        // its finger is gone already
        if was == e.down { return true; }
        let p = e.first(s);
        match e.does {
            Does::Tap => out.push(Act::Touch(action, who, p.0, p.1)),
            Does::Rapid => if action == 0 {
                (e.since, e.dur, self.went) = (Some(now), RAPID_HOLD, now);
                out.push(Act::Touch(0, who, p.0, p.1));
            } else {
                let touching = e.dur == RAPID_HOLD;
                (e.since, e.dur) = (None, 0);
                if touching { out.push(Act::Touch(1, who, p.0, p.1)); }
            },
            Does::Key(c) => out.push(Act::Key(action, c)),
            Does::Swipe => if action == 0 {
                if e.since.is_some() { let q = e.swipe(now, s); out.push(Act::Touch(1, who, q.0, q.1)); }
                (e.since, self.went) = (Some(now), now);
                out.push(Act::Touch(0, who, p.0, p.1));
            },
            Does::Stick => {
                if was == 0 {
                    e.from = [p.0 / s.0.max(1.), p.1 / s.1.max(1.)];
                    e.cur = e.from;
                    (e.since, e.dur, self.went) = (Some(now), STICK_WAY, now);
                    out.push(Act::Touch(0, who, p.0, p.1));
                } else if e.down == 0 {
                    e.down = was;
                    let q = e.stick_at(now, s);
                    e.down = 0;
                    (e.since, e.dur, e.cur) = (None, 0, [0., 0.]);
                    out.push(Act::Touch(2, who, q.0, q.1));
                    out.push(Act::Touch(1, who, q.0, q.1));
                } else {
                    let old_down = e.down;
                    e.down = was;
                    let q = e.stick_at(now, s);
                    e.down = old_down;
                    e.set_cur(q, s);
                    e.from = e.cur;
                    (e.since, e.dur, self.went) = (Some(now), STICK_TURN, now);
                }
            }
        }
        true
    }
    fn lift(&mut self, now: u64, s: (f32, f32)) {
        for (i, e) in self.all.iter_mut().enumerate() {
            let p = match e.does { Does::Swipe => e.swipe(now, s), Does::Stick => e.stick_at(now, s), _ => e.first(s) };
            let there = match e.does { Does::Swipe => e.since.is_some(), Does::Rapid => e.down != 0 && e.dur == RAPID_HOLD, _ => e.down != 0 };
            (e.down, e.since, e.dur, e.cur) = (0, None, 0, [0., 0.]);
            if there { self.out.push(if let Does::Key(c) = e.does { Act::Key(1, c) } else { Act::Touch(1, i as i32 + 1, p.0, p.1) }); }
        }
    }
    fn go(&mut self, now: u64, s: (f32, f32)) -> u64 {
        if self.all.iter().all(|e| e.since.is_none()) { return u64::MAX; }
        if now < self.went.saturating_add(PACE) { return self.went.saturating_add(PACE) - now; }
        self.went = now;
        for (i, e) in self.all.iter_mut().enumerate().filter(|e| e.1.since.is_some()) {
            let who = i as i32 + 1;
            let since = e.since.unwrap();
            if e.does == Does::Stick {
                let p = e.stick_at(now, s);
                e.set_cur(p, s);
                self.out.push(Act::Touch(2, who, p.0, p.1));
                if now >= since.saturating_add(e.dur) { e.since = None; e.dur = 0; }
            } else if e.does == Does::Rapid {
                if now >= since.saturating_add(e.dur) {
                    let p = e.first(s);
                    if e.dur == RAPID_HOLD {
                        self.out.push(Act::Touch(1, who, p.0, p.1));
                        (e.since, e.dur) = (Some(now), RAPID_GAP);
                    } else {
                        self.out.push(Act::Touch(0, who, p.0, p.1));
                        (e.since, e.dur) = (Some(now), RAPID_HOLD);
                    }
                }
            } else {
                let p = e.swipe(now, s);
                self.out.push(Act::Touch(2, who, p.0, p.1));
                if now >= since.saturating_add(WAY) { e.since = None; self.out.push(Act::Touch(1, who, p.0, p.1)); }
            }
        }
        if self.all.iter().any(|e| e.since.is_some()) { PACE } else { u64::MAX }
    }
}

fn size(vm: &Vm) -> (f32, f32) { let s = &vm.ext.fw.screen; (s.w.max(1) as f32, s.h.max(1) as f32) }
/// What has come of it goes to the app, or to the layer in which the map is made.
fn say(vm: &mut Vm, meta: i32) {
    let now = vm.host.now();
    for a in std::mem::take(&mut vm.ext.fw.keymap.out) {
        let (action, x, y, key, meta) = match a {
            Act::Touch(a, who, x, y) => (a, x, y, 0, who),
            Act::Key(a, k) => (a, 0., 0., k, meta),
            Act::Pressed(k) => { crate::machine::tell(vm, "Ltinydroid/KeyEditor;", "pressed(Ljava/lang/String;)V", &k.to_string()); continue; }
            Act::Edit => { crate::machine::tell(vm, "Ltinydroid/KeyEditor;", "toggle(Ljava/lang/String;)V", ""); continue; }
        };
        crate::machine::wake(vm, now);
        vm.ext.fw.pulse.hand = now;
        crate::fw::input::inject(vm, InputEv { action, x, y, time: now as i64, key, meta });
    }
}
/// A key of whoever sits at the window. Is it one of the map, so that the app hears nothing of the key itself?
pub fn key(vm: &mut Vm, action: i32, code: i32, meta: i32) -> bool {
    let (now, s) = (vm.host.now(), size(vm));
    let m = &mut vm.ext.fw.keymap;
    // the app is left
    if code == OUT[0] { m.lift(now, s); }
    let mine = m.key(action, code, meta, now, s);
    say(vm, meta);
    mine
}
/// How long until there is something to do; 0: something has just been done
pub fn step(vm: &mut Vm) -> u64 {
    let (now, s) = (vm.host.now(), size(vm));
    let d = vm.ext.fw.keymap.go(now, s);
    if vm.ext.fw.keymap.out.is_empty() { return d; }
    say(vm, 0);
    0
}
fn lift(vm: &mut Vm) { let (now, s) = (vm.host.now(), size(vm)); vm.ext.fw.keymap.lift(now, s); say(vm, 0); }
/// The map of the app in front, which is new or has changed. `edit`: it is being made now, and the keys are for the layer that does that
pub fn preset(name: &str) -> Option<&'static str> {
    match name {
        "moba" => Some("stick 51 29 47 32 0.16 0.78 0.15\ntap 38 0.88 0.82\ntap 39 0.78 0.86\ntap 40 0.82 0.68\ntap 49 0.90 0.62\ntap 62 0.88 0.82\n"),
        "racing" => Some("tap 29 0.12 0.84\ntap 32 0.88 0.84\ntap 62 0.88 0.64\n"),
        "rpg" => Some("tap 8 0.18 0.88\ntap 9 0.34 0.88\ntap 10 0.50 0.88\ntap 11 0.66 0.88\ntap 12 0.82 0.88\ntap 62 0.50 0.85\n"),
        _ => None,
    }
}
pub fn begin(vm: &mut Vm, edit: bool) {
    lift(vm);
    let f = format!("/data/system/keys/{}", vm.ext.fw.pkg);
    let s = if edit { None } else { vm.ext.files.slurp(&f) };
    let fallback = if edit || s.is_some() { None } else { vm.props.iter().rev().find(|(k, _)| k == "tinydroid.keymap").and_then(|(_, v)| preset(v)) };
    let all = s.map(|s| read(&String::from_utf8_lossy(&s))).or_else(|| fallback.map(read)).unwrap_or_default();
    let m = &mut vm.ext.fw.keymap;
    (m.all, m.edit, m.alone) = (all, edit, None);
}
/// Somebody begins to write text, or has done so: until then every key is what it is.
pub fn typing(vm: &mut Vm, on: bool) { if on { lift(vm); } vm.ext.fw.keymap.typing = on; }
pub fn wants_mouse(vm: &Vm, code: i32) -> bool { vm.ext.fw.keymap.wants_mouse(code) }
pub fn editing(vm: &Vm) -> bool { vm.ext.fw.keymap.is_editing() }
impl Map {
    pub fn load_text(&mut self, s: &str) { self.all = read(s); self.held.clear(); self.out.clear(); }
    pub fn set_edit(&mut self, on: bool) { self.edit = on; }
    pub fn is_editing(&self) -> bool { self.edit }
    pub fn wants_mouse(&self, code: i32) -> bool { MOUSE.contains(&code) && (self.edit || !self.typing && self.all.iter().any(|e| e.keys.contains(&code))) }
    pub fn sim_key(&mut self, action: i32, code: i32, now_ns: u64, size: (f32, f32)) -> (bool, Vec<(i32, i32, f32, f32)>) {
        let hit = self.key(action, code, 0, now_ns, size);
        let evs = std::mem::take(&mut self.out).into_iter().filter_map(|a| match a { Act::Touch(t, id, x, y) => Some((t, id, x, y)), _ => None }).collect();
        (hit, evs)
    }
    pub fn sim_go(&mut self, now_ns: u64, size: (f32, f32)) -> (u64, Vec<(i32, i32, f32, f32)>) {
        let d = self.go(now_ns, size);
        let evs = std::mem::take(&mut self.out).into_iter().filter_map(|a| match a { Act::Touch(t, id, x, y) => Some((t, id, x, y)), _ => None }).collect();
        (d, evs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Act::*;
    const S: (f32, f32) = (200., 400.);
    fn map(s: &str) -> Map { Map { all: read(s), ..Default::default() } }
    /// A key at this time (ms): is it one of the map, and what comes of it?
    fn key(m: &mut Map, action: i32, code: i32, ms: u64) -> (bool, Vec<Act>) { let r = m.key(action, code, 0, ms * 1_000_000, S); (r, std::mem::take(&mut m.out)) }
    fn near(a: &[Act], b: &[Act]) { assert!(a.len() == b.len() && a.iter().zip(b).all(|(a, b)| match (a, b) { (Touch(a, i, x, y), Touch(b, k, u, v)) => a == b && i == k && (x - u).abs() < 0.1 && (y - v).abs() < 0.1, _ => a == b }), "{a:?} instead of {b:?}"); }

    #[test]
    fn keymap_presets_property() {
        for name in ["moba", "racing", "rpg"] {
            let s = preset(name).unwrap();
            let mut m = map(s);
            assert!(!m.all.is_empty(), "empty preset {name}");
            let codes: Vec<i32> = m.all.iter().map(|e| e.keys[0]).collect();
            for &(w, h) in &[(720f32, 1280f32), (1280., 720.), (1920., 1080.)] {
                for &c in &codes {
                    assert!(m.key(0, c, 0, 1_000_000, (w, h)));
                    for a in std::mem::take(&mut m.out) {
                        if let Touch(_, _, x, y) = a { assert!(x >= 0. && x < w && y >= 0. && y < h); }
                    }
                    assert!(m.key(1, c, 0, 2_000_000, (w, h)));
                    m.out.clear();
                }
            }
        }
        assert!(preset("unknown").is_none());
    }

    #[test]
    fn keymap_lines() {
        let m = read("alpha 0.30\ntap 51 0.25 0.5 1.25\n\ntap 52\ntap 52 0.5\ntap 52 1.5 0.5\ntap 52 NaN 0.5\ntap x 0.5 0.5\ntap -1 0.5 0.5\ntap 4 0.5 0.5\ntap 3 0.5 0.5\nturbo 52 0.5 0.5\nkey 52\nstick 51 29 47 32 0.2 0.8\n\u{fffd}\nkey 38 66\n");
        assert_eq!(m.iter().map(|e| (e.does, e.keys[0])).collect::<Vec<_>>(), [(Does::Tap, 51), (Does::Key(66), 38)]);
        assert!(read("tap 51 0.25 0.5\noff\n").is_empty() && read("").is_empty());
    }
    #[test]
    fn keymap_places() {
        let mut m = map("tap 51 0.25 0.5\ntap 32 1 1");
        assert_eq!(key(&mut m, 0, 51, 0), (true, vec![Touch(0, 1, 50., 200.)]));
        // it comes again and again while it is held
        assert_eq!(key(&mut m, 0, 51, 500), (true, vec![]));
        // another finger, at the same time, and on the screen
        assert_eq!(key(&mut m, 0, 32, 510), (true, vec![Touch(0, 2, 199., 399.)]));
        assert_eq!(key(&mut m, 1, 51, 600), (true, vec![Touch(1, 1, 50., 200.)]));
        assert_eq!(key(&mut m, 1, 32, 600), (true, vec![Touch(1, 2, 199., 399.)]));
        // others are what they are
        assert_eq!((key(&mut m, 0, 33, 700), key(&mut m, 1, 33, 710), key(&mut m, 0, 0, 720)), ((false, vec![]), (false, vec![]), (false, vec![])));
    }
    #[test]
    fn keymap_other_keys() {
        let mut m = map("key 38 66");
        assert_eq!((key(&mut m, 0, 38, 0).1, key(&mut m, 0, 38, 400).1, key(&mut m, 1, 38, 500).1), (vec![Key(0, 66)], vec![], vec![Key(1, 66)]));
    }
    #[test]
    fn keymap_sticks() {
        let mut m = map("stick 51 29 47 32 0.5 0.5 0.2");
        let go = |m: &mut Map, ms: u64| (m.go(ms * 1_000_000, S), std::mem::take(&mut m.out));
        near(&key(&mut m, 0, 51, 0).1, &[Touch(0, 1, 100., 200.)]);
        near(&go(&mut m, 24).1, &[Touch(2, 1, 100., 180.)]);
        let (next_d, acts) = go(&mut m, 48);
        assert_eq!(next_d, u64::MAX);
        near(&acts, &[Touch(2, 1, 100., 160.)]);
        assert_eq!(go(&mut m, 5000), (u64::MAX, vec![]));
        assert_eq!(key(&mut m, 0, 32, 5000).1, vec![]);
        near(&go(&mut m, 5024).1, &[Touch(2, 1, 128.28, 171.72)]);
        assert_eq!(key(&mut m, 1, 51, 5030).1, vec![]);
        near(&go(&mut m, 5054).1, &[Touch(2, 1, 140., 200.)]);
        assert_eq!(key(&mut m, 0, 29, 5060).1, vec![]);
        near(&go(&mut m, 5084).1, &[Touch(2, 1, 100., 200.)]);
        assert_eq!(key(&mut m, 1, 32, 5090).1, vec![]);
        near(&go(&mut m, 5114).1, &[Touch(2, 1, 60., 200.)]);
        near(&key(&mut m, 1, 29, 5120).1, &[Touch(2, 1, 60., 200.), Touch(1, 1, 60., 200.)]);
    }

    #[test]
    fn keymap_animation_deadline_property() {
        // Property: for any start timestamp t0 (including t0 = 0), stepping at exact deadline t0 + dur
        // must finish the stick or swipe animation (returning u64::MAX) and keep all touch points in bounds.
        for &t0 in &[0u64, 1, 7, PACE - 1, PACE, 1_000_000, 9_876_543_210] {
            let mut ms = map("stick 51 29 47 32 0.5 0.5 0.2");
            assert!(ms.key(0, 51, 0, t0, S));
            ms.out.clear();
            let d = ms.go(t0 + STICK_WAY, S);
            assert_eq!(d, u64::MAX, "stick did not finish at exact deadline for t0={t0}");
            let acts = std::mem::take(&mut ms.out);
            near(&acts, &[Touch(2, 1, 100., 160.)]);
            // Turn at t0 + STICK_WAY and finish at exact turn deadline
            let t1 = t0 + STICK_WAY + 10_000_000;
            assert!(ms.key(0, 32, 0, t1, S));
            assert_eq!(ms.go(t1 + STICK_TURN, S), u64::MAX, "stick turn did not finish at deadline for t0={t0}");
            for a in std::mem::take(&mut ms.out) {
                if let Touch(_, _, x, y) = a { assert!(x >= 0. && x < S.0 && y >= 0. && y < S.1); }
            }

            let mut mw = map("swipe 45 0.1 0.5 0.9 0.5");
            assert!(mw.key(0, 45, 0, t0, S));
            mw.out.clear();
            let dw = mw.go(t0 + WAY, S);
            assert_eq!(dw, u64::MAX, "swipe did not finish at exact deadline for t0={t0}");
            let wacts = std::mem::take(&mut mw.out);
            near(&wacts, &[Touch(2, 1, 180., 200.), Touch(1, 1, 180., 200.)]);
        }
    }
    #[test]
    fn keymap_swipes() {
        let mut m = map("swipe 45 0 0.5 1 0.5");
        let go = |m: &mut Map, ms: u64| (m.go(ms * 1_000_000, S), std::mem::take(&mut m.out));
        assert_eq!(go(&mut m, 90), (u64::MAX, vec![]));
        assert_eq!(key(&mut m, 0, 45, 100).1, [Touch(0, 1, 0., 200.)]);
        // the key may come up before the finger is there
        assert_eq!((key(&mut m, 1, 45, 101), go(&mut m, 102)), ((true, vec![]), (6_000_000, vec![])));
        near(&go(&mut m, 175).1, &[Touch(2, 1, 100., 200.)]);
        near(&go(&mut m, 260).1, &[Touch(2, 1, 199., 200.), Touch(1, 1, 199., 200.)]);
        assert_eq!(go(&mut m, 300), (u64::MAX, vec![]));
        // pressed again on the way: that finger lifts where it is, and there is a new one
        key(&mut m, 0, 45, 400); key(&mut m, 1, 45, 410);
        near(&key(&mut m, 0, 45, 475).1, &[Touch(1, 1, 100., 200.), Touch(0, 1, 0., 200.)]);
    }
    #[test]
    fn keymap_lets_go() {
        let mut m = map("tap 51 0.5 0.5\nkey 38 66\nswipe 45 0 0.5 1 0.5\nstick 19 21 20 22 0.5 0.5 0.2");
        for k in [51, 38, 45, 22] { key(&mut m, 0, k, 0); }
        m.go(60_000_000, S);
        m.out.clear();
        m.lift(75_000_000, S);
        near(&std::mem::take(&mut m.out), &[Touch(1, 1, 100., 200.), Key(1, 66), Touch(1, 3, 100., 200.), Touch(1, 4, 140., 200.)]);
        // the keys are still down: they do nothing before they are pressed again, and the app does not hear that they come up
        for k in [51, 38, 45, 22] { assert_eq!((key(&mut m, 0, k, 100), key(&mut m, 1, k, 110)), ((true, vec![]), (true, vec![]))); }
        assert_eq!(key(&mut m, 0, 51, 200).1, [Touch(0, 1, 100., 200.)]);
        // somebody writes: the finger still lifts with its key, then every key is what it is
        m.typing = true;
        assert_eq!((key(&mut m, 1, 51, 300), key(&mut m, 0, 51, 310), key(&mut m, 1, 51, 320)), ((true, vec![Touch(1, 1, 100., 200.)]), (false, vec![]), (false, vec![])));
    }
    #[test]
    fn keymap_is_made() {
        let mut m = map("");
        assert_eq!((m.key(0, 139, 0x3041, 0, S), m.key(1, 139, 0, 0, S), std::mem::take(&mut m.out)), (true, true, vec![Edit]));
        assert_eq!((key(&mut m, 0, 139, 0), key(&mut m, 1, 139, 0)), ((false, vec![]), (false, vec![])));
        m.edit = true;
        // Back is for the layer, too, but not Home
        assert_eq!((key(&mut m, 0, 51, 0), key(&mut m, 1, 51, 0), key(&mut m, 0, 4, 0), key(&mut m, 1, 4, 0), key(&mut m, 0, 3, 0)), ((true, vec![Pressed(51)]), (true, vec![]), (true, vec![Pressed(4)]), (true, vec![]), (false, vec![])));
        // Ctrl and Shift are keys like others, but whoever closes the layer presses them, too: they count when they come up and were alone
        for k in [113, 59, 114, 60] { assert_eq!((key(&mut m, 0, k, 0), key(&mut m, 0, k, 400), key(&mut m, 1, k, 500)), ((true, vec![]), (true, vec![]), (true, vec![Pressed(k)]))); }
        for k in [113, 59] { assert_eq!(key(&mut m, 0, k, 600), (true, vec![])); }
        assert_eq!((m.key(0, 139, 0x3041, 0, S), std::mem::take(&mut m.out)), (true, vec![Edit]));
        for k in [59, 139, 113] { assert_eq!(key(&mut m, 1, k, 700), (true, vec![])); }
        // with one of them down any other key is what it always is
        assert_eq!((key(&mut m, 0, 59, 800), key(&mut m, 0, 51, 810), key(&mut m, 1, 51, 820), key(&mut m, 1, 59, 830)), ((true, vec![]), (true, vec![Pressed(51)]), (true, vec![]), (true, vec![])));
    }
    #[test]
    fn gamepad_switch() {
        let mut m = map("stick 816 818 817 819 0.5 0.5 0.2");
        key(&mut m, 0, 816, 0);
        key(&mut m, 0, 819, 1);
        m.go(40_000_000, S);
        m.out.clear();
        m.lift(50_000_000, S);
        near(&std::mem::take(&mut m.out), &[Touch(1, 1, 128.28, 171.72)]);
        m.all = read("key 816 66");
        assert_eq!(key(&mut m, 0, 816, 51), (true, vec![]));
        assert_eq!(key(&mut m, 1, 816, 52), (true, vec![]));
        assert_eq!(key(&mut m, 0, 816, 53).1, [Key(0, 66)]);
        assert_eq!(key(&mut m, 1, 820, 54).1, [Key(1, 66)]);
        assert!(read("key 29 800\nkey 29 820\ntap 820 0 0").is_empty());
    }
    #[test]
    fn gamepad() {
        let mut m = map("tap 800 0.5 0.5\nkey 801 66\nswipe 812 0 0 1 1\nkey 29 30");
        assert_eq!(key(&mut m, 0, 800, 1), (true, vec![Touch(0, 1, 100., 200.)]));
        assert_eq!(key(&mut m, 0, 800, 2), (true, vec![]));
        key(&mut m, 0, 801, 3);
        key(&mut m, 0, 812, 4);
        key(&mut m, 1, 812, 5);
        key(&mut m, 0, 29, 6);
        near(&key(&mut m, 1, 820, 79).1, &[Touch(1, 1, 100., 200.), Key(1, 66), Touch(1, 3, 100., 200.)]);
        assert_eq!(key(&mut m, 1, 29, 80).1, vec![Key(1, 30)]);
        assert_eq!(m.go(999999999, S), u64::MAX);
        m.typing = true;
        assert_eq!(key(&mut m, 0, 800, 81), (true, vec![]));
        assert!(!key(&mut m, 0, 29, 82).0);
        assert_eq!(key(&mut map("off\ntap 800 0 0"), 0, 800, 83), (true, vec![]));
    }
    #[test]
    fn rapid_tap_repeats_and_releases_cleanly() {
        let mut m = map("rapid 62 0.5 0.5");
        assert_eq!(key(&mut m, 0, 62, 0), (true, vec![Touch(0, 1, 100., 200.)]));
        // Before RAPID_HOLD (40ms): still held, no release yet
        m.go(20_000_000, S);
        assert!(std::mem::take(&mut m.out).is_empty());
        // At 40ms: lifts finger
        m.go(40_000_000, S);
        assert_eq!(std::mem::take(&mut m.out), vec![Touch(1, 1, 100., 200.)]);
        // Releasing during UP gap emits no extra Touch(1)
        assert_eq!(key(&mut m, 1, 62, 50), (true, vec![]));
        assert_eq!(m.go(200_000_000, S), u64::MAX);
        // Second hold: down -> up -> down -> release during down
        assert_eq!(key(&mut m, 0, 62, 100), (true, vec![Touch(0, 1, 100., 200.)]));
        m.go(140_000_000, S);
        assert_eq!(std::mem::take(&mut m.out), vec![Touch(1, 1, 100., 200.)]);
        m.go(190_000_000, S);
        assert_eq!(std::mem::take(&mut m.out), vec![Touch(0, 1, 100., 200.)]);
        assert_eq!(key(&mut m, 1, 62, 200), (true, vec![Touch(1, 1, 100., 200.)]));
        assert_eq!(m.go(300_000_000, S), u64::MAX);
    }
}
