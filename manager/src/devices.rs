//! The devices: each is a folder with its settings, its data and its log. Nothing else is kept anywhere, so the command line, the page and an agent all see the same, whoever of them runs.
//!   devices/<name>/config.json   what somebody chose
//!   devices/<name>/run.json      there while it is meant to run: its process and its ports
//!   devices/<name>/data          apps and everything they write
//!   devices/<name>/snapshots/<snapshot>
//!   templates/<name>             a device to make others from
use crate::{adb, os};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub type R<T> = Result<T, String>;
const SCREEN: u16 = 18100;
const ADB: u16 = 5701;
const MOST: usize = 500;

pub struct Home { dir: std::sync::RwLock<PathBuf>, pub base: PathBuf, pub engine: PathBuf, pub image: PathBuf }
fn e(p: &Path) -> impl Fn(std::io::Error) -> String + '_ { move |x| format!("{}: {x}", p.display()) }
fn read(p: &Path) -> Value { fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null) }
/// All of it or nothing, also if the computer goes off in between
fn write(p: &Path, v: &Value) -> R<()> { let t = p.with_extension("new"); fs::write(&t, serde_json::to_string_pretty(v).unwrap()).map_err(e(&t))?; fs::rename(&t, p).map_err(e(p)) }
pub fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
/// Names become folders, so they are only these letters
pub fn fine(n: &str) -> R<&str> { if !n.is_empty() && n.len() <= 40 && !n.starts_with('-') && n.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_') { Ok(n) } else { Err(format!("\"{n}\" can't be a name: use up to 40 letters, digits, - and _")) } }

/// What can be chosen for a device, and what it may be
pub fn checked(v: &Value) -> R<Map<String, Value>> {
    let mut out = Map::new();
    for (k, x) in v.as_object().into_iter().flatten() {
        // nothing there: as it comes
        if x.is_null() || x.as_str() == Some("") { out.insert(k.clone(), Value::Null); continue; }
        let s = x.as_str().map(|s| s.trim()).unwrap_or("");
        let number = |lo: u64, hi: u64| x.as_u64().or_else(|| s.parse().ok()).filter(|n| (lo..=hi).contains(n)).map(Value::from).ok_or_else(|| format!("{k} has to be a number from {lo} to {hi}"));
        let y = match k.as_str() {
            "proxy" if s.strip_prefix("http://").and_then(|r| r.trim_end_matches('/').rsplit('@').next()?.rsplit_once(':')).is_some_and(|(h, n)| !h.is_empty() && !h.contains(['/', ':']) && n.parse::<u16>().is_ok_and(|n| n != 0)) && !s.contains(char::is_whitespace) => json!(s),
            "proxy" => return Err("proxy has to look like http://user:password@host:port".into()),
            "size" if s.split_once('x').is_some_and(|(w, h)| [w, h].iter().all(|n| n.parse::<u32>().is_ok_and(|n| (120..=4096).contains(&n)))) => json!(s),
            "size" => return Err("size has to look like 720x1280".into()),
            "locale" if s.len() < 40 && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"-,".contains(&c)) => json!(s),
            "locale" => return Err("locale has to look like en-US".into()),
            "graphics" if ["auto", "gpu", "cpu"].contains(&s) => json!(s),
            "graphics" => return Err("graphics is auto, gpu or cpu".into()),
            "game" if ["auto", "on", "off"].contains(&s) => json!(s),
            "game" => return Err("game is auto, on or off".into()),
            "keymap" if ["moba", "racing", "rpg"].contains(&s) => json!(s),
            "keymap" => return Err("keymap is moba, racing or rpg".into()),
            "mode" if ["web", "native"].contains(&s) => json!(s),
            "mode" => return Err("mode is web or native".into()),
            "dpi" => number(72, 960)?,
            "fps" => number(1, 240)?,
            "memory" => number(20, 65536)?,
            "network" | "restart" | "force_landscape" => json!(x.as_bool().or_else(|| s.parse().ok()).ok_or_else(|| format!("{k} is true or false"))?),
            "note" => json!(s.chars().take(200).collect::<String>()),
            _ => return Err(format!("there is no setting \"{k}\"")),
        };
        out.insert(k.clone(), y);
    }
    Ok(out)
}
fn merge(to: &mut Value, from: Map<String, Value>) { if !to.is_object() { *to = json!({}); } let o = to.as_object_mut().unwrap(); for (k, v) in from { if v.is_null() { o.remove(&k); } else { o.insert(k, v); } } }

/// One thing at a time with a device, whoever asks for it: the page, an agent, or what starts it again
struct Hold(PathBuf);
static HELD: (std::sync::Mutex<Vec<PathBuf>>, std::sync::Condvar) = (std::sync::Mutex::new(Vec::new()), std::sync::Condvar::new());
fn hold(p: &Path) -> Hold { let mut l = HELD.0.lock().unwrap(); while l.iter().any(|x| x == p) { l = HELD.1.wait(l).unwrap(); } l.push(p.into()); Hold(p.into()) }
impl Drop for Hold { fn drop(&mut self) { HELD.0.lock().unwrap().retain(|x| *x != self.0); HELD.1.notify_all(); } }

impl Home {
    pub fn dir(&self) -> PathBuf { self.dir.read().unwrap().clone() }
    pub fn find() -> R<Home> {
        let var = |k: &str| std::env::var_os(k).filter(|x| !x.is_empty()).map(PathBuf::from);
        let base = os::app_dir();
        let dir = var("MANYDROID_HOME").unwrap_or_else(os::home);
        for d in ["devices", "templates"] { let p = dir.join(d); fs::create_dir_all(&p).map_err(e(&p))?; }
        let here = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default();
        let engine = var("MANYDROID_ENGINE").or_else(|| {
            let mut l: Vec<PathBuf> = fs::read_dir(&here).ok()?.flatten().map(|f| f.path()).filter(|p| { let n = p.file_name().map_or(String::new(), |n| n.to_string_lossy().to_lowercase()); if cfg!(windows) { n.starts_with("tinydroid") && n.ends_with(".exe") } else { n == "tinydroid" } }).collect();
            l.sort();
            l.pop()
        }).unwrap_or_else(|| here.join("tinydroid"));
        let image = var("MANYDROID_IMAGE").or_else(|| [here.join("image"), here.join("../../image")].into_iter().find(|p| p.join("system").is_dir())).unwrap_or_else(|| here.join("image"));
        let home = Home { dir: std::sync::RwLock::new(std::path::absolute(&dir).map_err(e(&dir))?), base, engine, image };
        home.adopt_legacy();
        Ok(home)
    }
    fn adopt_legacy(&self) {
        let legacy = self.base.join("storage");
        let def = self.dir().join("devices/default");
        if legacy.is_dir() && !def.join("config.json").is_file() {
            if fs::create_dir_all(&def).is_ok() {
                let dst = def.join("data");
                let moved = fs::rename(&legacy, &dst).is_ok() || (os::copy(&legacy, &dst).is_ok() && fs::remove_dir_all(&legacy).is_ok());
                if moved {
                    let mut taken = vec![];
                    let screen = self.free(&mut taken, SCREEN, 1).unwrap_or(SCREEN);
                    let adb = self.free(&mut taken, ADB, 2).unwrap_or(ADB);
                    let _ = write(&def.join("config.json"), &json!({ "screen": screen, "adb": adb, "network": true, "made": now() }));
                }
            }
        }
    }
    fn at(&self, n: &str) -> R<PathBuf> { let p = self.dir().join("devices").join(fine(n)?); if p.join("config.json").exists() { Ok(p) } else { Err(format!("there is no device \"{n}\"")) } }
    fn list(&self, what: &str) -> Vec<String> {
        let mut l: Vec<String> = fs::read_dir(self.dir().join(what)).into_iter().flatten().flatten().filter(|f| f.path().join("config.json").exists()).filter_map(|f| f.file_name().into_string().ok()).filter(|n| fine(n).is_ok()).collect();
        l.sort_by_key(|n| { let d = n.len() - n.bytes().rev().take_while(|c| c.is_ascii_digit()).count(); (n[..d].to_string(), n[d..].parse::<u128>().unwrap_or(0), n.clone()) });
        l
    }
    pub fn names(&self) -> Vec<String> { self.list("devices") }
    pub fn templates(&self) -> Vec<String> { self.list("templates") }
    /// "all", "running", "stopped", or names with commas and stars: droid-1,test-*
    pub fn pick(&self, s: &str) -> R<Vec<String>> {
        let (all, mut out) = (self.names(), vec![]);
        for w in s.split(',').map(str::trim).filter(|w| !w.is_empty()) {
            let l: Vec<String> = match w {
                "all" => all.clone(),
                "running" | "stopped" => all.iter().filter(|n| self.running(n).is_some() == (w == "running")).cloned().collect(),
                _ if w.ends_with('*') => all.iter().filter(|n| n.starts_with(w.trim_end_matches('*'))).cloned().collect(),
                _ => { self.at(w)?; vec![w.to_string()] }
            };
            if l.is_empty() && w.ends_with('*') { return Err(format!("no device is called {w}")); }
            for n in l { if !out.contains(&n) { out.push(n); } }
        }
        Ok(out)
    }
    pub fn config(&self, n: &str) -> R<Value> { Ok(read(&self.at(n)?.join("config.json"))) }
    pub fn configure(&self, n: &str, v: &Value) -> R<()> { let p = self.at(n)?.join("config.json"); let mut c = read(&p); merge(&mut c, checked(v)?); write(&p, &c) }
    /// Its process and ports, if it runs
    fn running(&self, n: &str) -> Option<Value> { let p = self.at(n).ok()?; let r = read(&p.join("run.json")); let pid = r["pid"].as_u64()? as u32; os::alive(pid, &p.join("data")).then_some(r) }
    pub fn port(&self, n: &str) -> R<u16> { self.at(n)?; self.running(n).and_then(|r| r["adb"].as_u64()).map(|p| p as u16).ok_or_else(|| format!("{n} is not running")) }

    fn free(&self, taken: &mut Vec<u16>, from: u16, step: u16) -> R<u16> {
        let mut p = from;
        loop {
            if !taken.contains(&p) && std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, p)).is_ok() { taken.push(p); return Ok(p); }
            p = p.checked_add(step).ok_or("there is no free port left")?;
        }
    }
    /// New devices, from a template or from nothing. They are named prefix-1, prefix-2 ...
    pub fn create(&self, count: usize, prefix: &str, template: Option<&str>, config: &Value) -> R<Vec<String>> {
        if count == 0 || count > MOST { return Err(format!("from 1 to {MOST} devices at a time")); }
        let from = match template.filter(|t| !t.is_empty()) { Some(t) => { let p = self.dir().join("templates").join(fine(t)?); if !p.join("config.json").exists() { return Err(format!("there is no template \"{t}\"")); } Some(p) } None => None };
        self.make(count, prefix, from.as_deref(), config)
    }
    fn make(&self, count: usize, prefix: &str, from: Option<&Path>, config: &Value) -> R<Vec<String>> {
        fine(&format!("{prefix}-99999"))?;
        let own = checked(config)?;
        let root = self.dir();
        let _one = hold(&root);
        let mut taken: Vec<u16> = self.names().iter().flat_map(|n| { let c = self.config(n).unwrap_or_default(); ["screen", "adb"].map(|k| c[k].as_u64().unwrap_or(0) as u16) }).collect();
        let (mut out, mut k) = (vec![], 0);
        while out.len() < count {
            k += 1;
            let n = format!("{prefix}-{k}");
            let p = root.join("devices").join(&n);
            if p.exists() { continue; }
            let mut c = from.map_or(json!({}), |f| read(&f.join("config.json")));
            merge(&mut c, own.clone());
            c["screen"] = self.free(&mut taken, SCREEN, 1)?.into();
            c["adb"] = self.free(&mut taken, ADB, 2)?.into();
            c["made"] = now().into();
            fs::create_dir_all(&p).map_err(e(&p))?;
            let r = match from { Some(f) if f.join("data").is_dir() => os::copy(&f.join("data"), &p.join("data")), _ => fs::create_dir_all(p.join("data")) };
            // the settings come last: without them it is no device yet
            if let Err(x) = r.map_err(e(&p)).and_then(|_| write(&p.join("config.json"), &c)) { let _ = fs::remove_dir_all(&p); return Err(x); }
            out.push(n);
        }
        Ok(out)
    }
    /// Do something with a device that must not run meanwhile, and start it again if it did
    fn still<T>(&self, n: &str, f: impl FnOnce(&Path) -> R<T>) -> R<T> {
        let p = self.at(n)?;
        let _one = hold(&p);
        let on = self.running(n);
        let mode = on.as_ref().and_then(|r| r["mode"].as_str().map(String::from));
        if on.is_some() { self.down(n)?; }
        let r = f(&p);
        if on.is_some() { self.up(n, mode.as_deref())?; }
        r
    }
    pub fn clone(&self, n: &str, count: usize, prefix: Option<&str>) -> R<Vec<String>> {
        if count == 0 || count > MOST { return Err(format!("from 1 to {MOST} devices at a time")); }
        self.still(n, |p| self.make(count, prefix.unwrap_or(n), Some(p), &json!({})))
    }
    /// Copy a device (or a snapshot) to a place where nothing is yet
    fn keep(from: &Path, config: &Path, to: &Path) -> R<()> {
        if to.exists() { return Err(format!("\"{}\" exists already", to.file_name().unwrap_or_default().to_string_lossy())); }
        let mut c = read(config);
        for k in ["screen", "adb", "made"] { c.as_object_mut().map(|o| o.remove(k)); }
        c["saved"] = now().into();
        fs::create_dir_all(to).map_err(e(to))?;
        os::copy(from, &to.join("data")).map_err(e(to)).and_then(|_| write(&to.join("config.json"), &c)).inspect_err(|_| { let _ = fs::remove_dir_all(to); })
    }
    pub fn template(&self, n: &str, name: &str) -> R<()> { let to = self.dir().join("templates").join(fine(name)?); self.still(n, |p| Self::keep(&p.join("data"), &p.join("config.json"), &to)) }
    pub fn forget_template(&self, name: &str) -> R<()> { let p = self.dir().join("templates").join(fine(name)?); fs::remove_dir_all(&p).map_err(e(&p)) }
    pub fn snapshots(&self, n: &str) -> R<Vec<Value>> {
        let mut l: Vec<Value> = fs::read_dir(self.at(n)?.join("snapshots")).into_iter().flatten().flatten().filter_map(|f| { let c = read(&f.path().join("config.json")); c.is_object().then(|| json!({ "name": f.file_name().to_string_lossy(), "saved": c["saved"] })) }).collect();
        l.sort_by_key(|x| x["saved"].as_u64());
        Ok(l)
    }
    pub fn snapshot(&self, n: &str, name: &str) -> R<()> { fine(name)?; self.still(n, |p| Self::keep(&p.join("data"), &p.join("config.json"), &p.join("snapshots").join(name))) }
    /// Back to a snapshot. What was there before goes only when the copy is complete.
    pub fn restore(&self, n: &str, name: &str) -> R<()> {
        fine(name)?;
        self.still(n, |p| {
            let (from, new, old, data) = (p.join("snapshots").join(name).join("data"), p.join("data.new"), p.join("data.old"), p.join("data"));
            if !from.is_dir() { return Err(format!("{n} has no snapshot \"{name}\"")); }
            for d in [&new, &old] { let _ = fs::remove_dir_all(d); }
            os::copy(&from, &new).map_err(e(&new))?;
            fs::rename(&data, &old).map_err(e(&data))?;
            if let Err(x) = fs::rename(&new, &data) { let _ = fs::rename(&old, &data); return Err(e(&data)(x)); }
            let _ = fs::remove_dir_all(&old);
            Ok(())
        })
    }
    pub fn forget_snapshot(&self, n: &str, name: &str) -> R<()> { let p = self.at(n)?.join("snapshots").join(fine(name)?); fs::remove_dir_all(&p).map_err(e(&p)) }
    pub fn delete(&self, n: &str) -> R<()> { let p = self.at(n)?; let _one = hold(&p); self.down(n)?; fs::remove_dir_all(&p).map_err(e(&p)) }
    pub fn rename(&self, from: &str, to: &str) -> R<()> {
        fine(from)?; fine(to)?;
        if from == to { return Ok(()); }
        let src = self.at(from)?;
        let same_ci = from.eq_ignore_ascii_case(to);
        if !same_ci && self.names().iter().any(|x| x.eq_ignore_ascii_case(to)) { return Err(format!("\"{to}\" exists already")); }
        let on = self.running(from);
        let mode = on.as_ref().and_then(|r| r["mode"].as_str().map(String::from));
        if on.is_some() { self.down(from)?; }
        let dst = self.dir().join("devices").join(to);
        if same_ci {
            let tmp = self.dir().join("devices").join(format!(".ren-{}-{}", std::process::id(), now()));
            fs::rename(&src, &tmp).map_err(e(&src))?;
            if let Err(x) = fs::rename(&tmp, &dst) { let _ = fs::rename(&tmp, &src); return Err(e(&dst)(x)); }
        } else {
            fs::rename(&src, &dst).map_err(e(&src))?;
        }
        let act = self.dir().join("active.txt");
        if fs::read_to_string(&act).ok().is_some_and(|s| s.trim() == from) { let _ = fs::write(&act, format!("{to}\n")); }
        if on.is_some() { self.up(to, mode.as_deref())?; }
        Ok(())
    }

    pub fn start(&self, n: &str) -> R<()> { self.start_mode(n, None) }
    pub fn start_mode(&self, n: &str, mode: Option<&str>) -> R<()> { let p = self.at(n)?; let _one = hold(&p); self.up(n, mode) }
    pub fn stop(&self, n: &str) -> R<()> { let p = self.at(n)?; let _one = hold(&p); self.down(n) }
    fn up(&self, n: &str, wanted_mode: Option<&str>) -> R<()> {
        let p = self.at(n)?;
        let c = self.config(n)?;
        let target = wanted_mode.or_else(|| c["mode"].as_str()).unwrap_or("web");
        let native = cfg!(windows) && target == "native";
        let mode_str = if native { "native" } else { "web" };
        if let Some(r) = self.running(n) {
            let cur_mode = r["mode"].as_str().unwrap_or("web");
            if cur_mode == mode_str {
                if native { os::focus_window(&p.join("data")); }
                return Ok(());
            }
            self.down(n)?;
        }
        if !self.engine.is_file() { return Err(format!("the program {} is missing", self.engine.display())); }
        if !self.image.join("system").is_dir() { return Err(format!("the system image {} is missing", self.image.display())); }
        let log = p.join("log.txt");
        let _ = fs::rename(&log, p.join("log.old.txt"));
        let mut k = Command::new(&self.engine);
        k.arg("--session").arg(n).arg("--sys").arg(&self.image).arg("--data").arg(p.join("data")).arg("--no-stats").args(["--log", "5"]);
        k.env("MANYDROID_HOME", self.dir());
        if !native {
            for (o, key) in [("--serve", "screen"), ("--adb", "adb")] {
                let v = &c[key];
                if !v.is_null() { k.arg(o).arg(v.as_str().map_or_else(|| v.to_string(), String::from)); }
            }
        } else if !c["adb"].is_null() {
            k.arg("--adb").arg(c["adb"].as_str().map_or_else(|| c["adb"].to_string(), String::from));
        }
        for (o, key) in [("--proxy", "proxy"), ("--size", "size"), ("--dpi", "dpi"), ("--locale", "locale"), ("--gl", "graphics"), ("--fps", "fps"), ("--budget", "memory"), ("--ram", "memory"), ("--keymap", "keymap")] {
            let v = &c[key];
            if !v.is_null() { k.arg(o).arg(v.as_str().map_or_else(|| v.to_string(), String::from)); }
        }
        match c["game"].as_str() {
            Some("on") => { k.arg("--game"); }
            Some("off") => { k.arg("--no-game"); }
            _ => {}
        }
        if c["force_landscape"] == json!(true) { k.arg("--force-landscape"); }
        k.arg(if c["network"] == json!(false) { "--offline" } else { "--net" });
        k.stdin(Stdio::null()).current_dir(&p);
        if native {
            k.stdout(Stdio::null()).stderr(Stdio::null());
            os::detach_gui(&mut k);
            let mut child = k.spawn().map_err(|x| format!("{}: {x}", self.engine.display()))?;
            let run = json!({ "pid": child.id(), "mode": "native", "screen": 0, "adb": c["adb"], "since": now() });
            write(&p.join("run.json"), &run)?;
            let _ = fs::write(self.dir().join("active.txt"), format!("{n}\n"));
            std::thread::spawn(move || { let _ = child.wait(); });
            return Ok(());
        }
        let f = fs::File::create(&log).map_err(e(&log))?;
        k.stdout(f.try_clone().map_err(e(&log))?).stderr(f);
        os::detach(&mut k);
        let mut child = k.spawn().map_err(|x| format!("{}: {x}", self.engine.display()))?;
        let mut run = json!({ "pid": child.id(), "mode": "web", "screen": c["screen"], "adb": c["adb"], "since": now() });
        let t = Instant::now();
        loop {
            let s = String::from_utf8_lossy(&fs::read(&log).unwrap_or_default()).into_owned();
            let port = |mark: &str| s.lines().find_map(|l| l.strip_prefix(mark)?.trim_end_matches('/').parse::<u16>().ok());
            if let (Some(a), Some(b)) = (port("http://localhost:"), port("adb connect localhost:")) { run["screen"] = a.into(); run["adb"] = b.into(); break; }
            if let Ok(Some(x)) = child.try_wait() {
                return Err(format!("{n} did not start ({x}): {}", s.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("it said nothing")));
            }
            if t.elapsed() > Duration::from_secs(30) { break; }
            std::thread::sleep(Duration::from_millis(40));
        }
        write(&p.join("run.json"), &run)?;
        std::thread::spawn(move || { let _ = child.wait(); });
        Ok(())
    }
    fn down(&self, n: &str) -> R<()> {
        let p = self.at(n)?;
        let (r, data) = (self.running(n), p.join("data"));
        let _ = fs::remove_file(p.join("run.json"));
        let port = r.as_ref().and_then(|r| r["adb"].as_u64()).map(|p| p as u16);
        let Some(pid) = r.and_then(|r| r["pid"].as_u64()).map(|x| x as u32) else { return Ok(()) };
        // the app goes to the background first: that is when apps save what they have not saved yet
        if let Some(port) = port { let _ = adb::shell(port, "input keyevent 3; sleep 0.3", Duration::from_secs(3)); }
        for hard in [false, true] {
            os::stop(pid, hard);
            let t = Instant::now();
            while t.elapsed() < Duration::from_secs(5) { if !os::alive(pid, &data) { return Ok(()); } std::thread::sleep(Duration::from_millis(30)); }
        }
        Err(format!("{n} doesn't stop (process {pid})"))
    }
    /// It was meant to run, and does not
    pub fn fallen(&self, n: &str) -> bool { self.at(n).is_ok_and(|p| p.join("run.json").exists()) && self.running(n).is_none() }

    pub fn install(&self, n: &str, file: &Path) -> R<()> {
        let name = file.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
        let kind = name.rsplit('.').next().unwrap_or("").to_lowercase();
        if !["apk", "xapk", "apks", "apkm", "apk+"].contains(&kind.as_str()) { return Err(format!("{name} is no app: .apk, .xapk, .apks, .apkm or .apk+")); }
        // a single APK goes into a device that runs; an archive of several, or a device that is off, takes it when it starts
        if let (Ok(port), "apk") = (self.port(n), kind.as_str()) {
            let size = fs::metadata(file).map_err(e(file))?.len();
            let limit = Duration::from_secs(120 + size / 1_000_000);
            let mut a = String::new();
            // (no answer at all: the device was going over to another app. To install it twice does no harm)
            for k in 0..5 {
                if k > 0 { std::thread::sleep(Duration::from_millis(300)); }
                let mut f = fs::File::open(file).map_err(e(file))?;
                let r = adb::Adb::open(port, &format!("exec:cmd package install -r -S {size}"), limit).and_then(|c| c.feed(&mut f));
                a = match r { Ok(b) => String::from_utf8_lossy(&b).trim().to_string(), Err(x) if k == 4 => return Err(x), Err(_) => continue };
                if !a.is_empty() { break; }
            }
            return if a.contains("Success") { Ok(()) } else { Err(if a.is_empty() { format!("{name}: the device did not say whether it is installed") } else { a }) };
        }
        self.still(n, |p| { let d = p.join("data/data/app"); fs::create_dir_all(&d).map_err(e(&d))?; fs::copy(file, d.join(&name)).map_err(e(&d))?; Ok(()) })
    }
    pub fn shell(&self, n: &str, cmd: &str) -> R<adb::Said> { adb::shell(self.port(n)?, cmd, Duration::from_secs(60)) }
    pub fn picture(&self, n: &str) -> R<Vec<u8>> { let b = adb::exec(self.port(n)?, "screencap -p", Duration::from_secs(15))?; if b.starts_with(b"\x89PNG") { Ok(b) } else { Err(String::from_utf8_lossy(&b).trim().chars().take(300).collect()) } }
    pub fn log(&self, n: &str, lines: usize) -> R<String> { let b = fs::read(self.at(n)?.join("log.txt")).unwrap_or_default(); let s = String::from_utf8_lossy(&b[b.len().saturating_sub(400_000)..]); let l: Vec<&str> = s.lines().collect(); Ok(l[l.len().saturating_sub(lines)..].join("\n")) }

    pub fn migrate(&self, to: Option<&Path>) -> R<PathBuf> {
        let from = self.dir();
        let def = std::path::absolute(self.base.join("manydroid")).unwrap_or_else(|_| self.base.join("manydroid"));
        let dest = match to.filter(|p| !p.as_os_str().is_empty()) {
            Some(p) => std::path::absolute(p).map_err(e(p))?,
            None => def.clone(),
        };
        if dest == from { return Ok(dest); }
        if dest.starts_with(&from) || from.starts_with(&dest) { return Err("New folder cannot be inside the current folder (or vice versa)".into()); }
        let _one = hold(&from);
        let all = self.names();
        for n in &all { if self.running(n).is_some() { self.down(n)?; } }
        for d in ["devices", "templates"] {
            fs::create_dir_all(dest.join(d)).map_err(e(&dest))?;
            let src = from.join(d);
            if src.is_dir() { os::copy(&src, &dest.join(d)).map_err(e(&dest))?; }
        }
        if from.join("active.txt").is_file() { let _ = fs::copy(from.join("active.txt"), dest.join("active.txt")); }
        for n in &all {
            if !dest.join("devices").join(n).join("config.json").is_file() {
                return Err(format!("Migration verification failed for \"{n}\""));
            }
        }
        let ptr = self.base.join("home.txt");
        if dest == def { let _ = fs::remove_file(&ptr); }
        else { fs::write(&ptr, format!("{}\n", dest.to_string_lossy())).map_err(e(&ptr))?; }
        *self.dir.write().unwrap() = dest.clone();
        for d in ["devices", "templates"] { let _ = fs::remove_dir_all(from.join(d)); }
        let _ = fs::remove_file(from.join("active.txt"));
        let _ = fs::remove_dir(&from);
        Ok(dest)
    }

    pub fn device(&self, n: &str) -> R<Value> {
        let (c, r) = (self.config(n)?, self.running(n));
        let l = r.as_ref().and_then(|r| os::load(r["pid"].as_u64()? as u32));
        let on = r.is_some();
        let r = r.unwrap_or_default();
        let mode = if on { r["mode"].as_str().unwrap_or("web") } else { c["mode"].as_str().unwrap_or("web") };
        let settings: Map<String, Value> = c.as_object().into_iter().flatten().filter(|(k, _)| !["screen", "adb", "made", "saved"].contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
        Ok(json!({ "name": n, "running": on, "mode": mode, "crashed": !on && self.fallen(n), "screen": if on { &r["screen"] } else { &c["screen"] }, "adb": if on { &r["adb"] } else { &c["adb"] }, "since": r["since"], "ram": l.as_ref().map(|l| l.ram), "cpu": l.as_ref().map(|l| l.cpu), "settings": settings }))
    }
    pub fn state(&self) -> Value {
        let cur = self.dir();
        let def = std::path::absolute(self.base.join("manydroid")).unwrap_or_else(|_| self.base.join("manydroid"));
        let active = fs::read_to_string(cur.join("active.txt")).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        json!({ "version": env!("CARGO_PKG_VERSION"), "platform": if cfg!(windows) { "windows" } else { "linux" }, "home": cur.to_string_lossy(), "default_home": def.to_string_lossy(), "active": active, "devices": self.names().iter().filter_map(|n| self.device(n).ok()).collect::<Vec<_>>(), "templates": self.templates() })
    }
}

/// The same for many devices, a few at a time: what became of each
pub fn each<T: Send>(names: &[String], f: impl Fn(&str) -> R<T> + Sync) -> Vec<(String, R<T>)> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| for _ in 0..names.len().min(4) {
        s.spawn(|| while let Some(n) = names.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) { let r = f(n); out.lock().unwrap().push((n.clone(), r)); });
    });
    let mut out = out.into_inner().unwrap();
    out.sort_by_key(|x| names.iter().position(|n| *n == x.0));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn home(t: &str) -> Home { let root = std::env::temp_dir().join(format!("manydroid-{t}-{}", std::process::id())); let _ = fs::remove_dir_all(&root); let dir = root.join("manydroid"); for d in ["devices", "templates"] { fs::create_dir_all(dir.join(d)).unwrap(); } Home { engine: root.join("none"), image: root.join("none"), base: root, dir: std::sync::RwLock::new(dir) } }
    #[test]
    fn names_stay_in_their_folder() { for n in ["", "..", "a/b", "a\\b", "-x", "a b", "имя"] { assert!(fine(n).is_err(), "{n}"); } assert!(fine("droid-1_b").is_ok()); }
    #[test]
    fn many_at_once_and_from_a_template() {
        let h = home("many");
        let a = h.create(12, "d", None, &json!({ "size": "480x800" })).unwrap();
        assert_eq!((a.len(), &a[11][..]), (12, "d-12"));
        assert_eq!(h.names()[1..3], ["d-2", "d-3"]);
        let mut ports: Vec<u64> = a.iter().flat_map(|n| { let c = h.config(n).unwrap(); [c["screen"].as_u64().unwrap(), c["adb"].as_u64().unwrap()] }).collect();
        ports.sort(); ports.dedup(); assert_eq!(ports.len(), 24, "every device has ports of its own");
        fs::write(h.dir().join("devices/d-1/data/x"), "1").unwrap();
        fs::write(h.dir().join("devices/d-1/data/.lock"), "").unwrap();
        h.template("d-1", "base").unwrap();
        assert!(h.template("d-1", "base").is_err(), "nothing is written over");
        let b = h.create(2, "t", Some("base"), &Value::Null).unwrap();
        assert_eq!(fs::read_to_string(h.dir().join("devices").join(&b[1]).join("data/x")).unwrap(), "1");
        assert!(!h.dir().join("devices").join(&b[1]).join("data/.lock").exists());
        assert_eq!(h.config(&b[0]).unwrap()["size"], "480x800");
        assert_eq!(h.pick("t-*,d-3").unwrap(), ["t-1", "t-2", "d-3"]);
        assert!(h.pick("nobody").is_err() && h.pick("x*").is_err());
        fs::remove_dir_all(&h.base).unwrap();
    }
    #[test]
    fn back_to_a_snapshot() {
        let h = home("back"); h.create(1, "d", None, &Value::Null).unwrap();
        let x = h.dir().join("devices/d-1/data/x");
        fs::write(&x, "before").unwrap(); h.snapshot("d-1", "s").unwrap(); fs::write(&x, "after").unwrap();
        assert!(h.restore("d-1", "other").is_err()); assert_eq!(fs::read_to_string(&x).unwrap(), "after");
        h.restore("d-1", "s").unwrap(); assert_eq!(fs::read_to_string(&x).unwrap(), "before");
        h.delete("d-1").unwrap(); assert!(h.names().is_empty()); fs::remove_dir_all(&h.base).unwrap();
    }

    #[test]
    fn rename_preserves_data_and_updates_active() {
        let h = home("rename");
        h.create(1, "alpha", None, &json!({})).unwrap();
        fs::write(h.dir().join("devices/alpha-1/data/k"), "ok").unwrap();
        fs::write(h.dir().join("active.txt"), "alpha-1\n").unwrap();
        h.rename("alpha-1", "beta").unwrap();
        assert_eq!(h.names(), vec!["beta"]);
        assert_eq!(fs::read_to_string(h.dir().join("devices/beta/data/k")).unwrap(), "ok");
        assert_eq!(fs::read_to_string(h.dir().join("active.txt")).unwrap().trim(), "beta");
        h.rename("beta", "Beta").unwrap();
        assert_eq!(h.names(), vec!["Beta"]);
        assert!(h.rename("Beta", "../bad").is_err());
        fs::remove_dir_all(&h.base).unwrap();
    }
    #[test]
    fn settings_and_home_migration() {
        assert!(checked(&json!({ "size": "720x1280", "dpi": "320", "proxy": "http://a:b@c:1", "network": false, "game": "on", "keymap": "moba", "force_landscape": true, "mode": "native", "memory": 2048, "note": "" })).is_ok());
        for v in [json!({ "size": "big" }), json!({ "proxy": "--app" }), json!({ "proxy": "socks5://h:1" }), json!({ "proxy": "http://h" }), json!({ "dpi": 1 }), json!({ "args": "x" }), json!({ "graphics": "x" }), json!({ "game": "fast" }), json!({ "keymap": "fps" }), json!({ "mode": "other" })] { assert!(checked(&v).is_err(), "{v}"); }
        let h = home("mig");
        h.create(1, "s", None, &json!({ "memory": 1024, "game": "on" })).unwrap();
        fs::write(h.dir().join("devices/s-1/data/keep.txt"), "ok").unwrap();
        let dest = h.base.join("custom-store");
        h.migrate(Some(&dest)).unwrap();
        assert_eq!(h.dir(), dest);
        assert_eq!(fs::read_to_string(dest.join("devices/s-1/data/keep.txt")).unwrap(), "ok");
        assert!(h.base.join("home.txt").is_file());
        h.migrate(None).unwrap();
        assert!(!h.base.join("home.txt").exists());
        assert_eq!(fs::read_to_string(h.dir().join("devices/s-1/data/keep.txt")).unwrap(), "ok");
        fs::remove_dir_all(&h.base).unwrap();
    }
}
