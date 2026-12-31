use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const SCREEN_BASE: u16 = 18100;
const ADB_BASE: u16 = 5701;

#[derive(Default, Debug, Clone, PartialEq)]
pub struct Cfg {
    pub size: Option<String>,
    pub dpi: Option<i32>,
    pub locale: Option<String>,
    pub proxy: Option<String>,
    pub network: Option<bool>,
    pub graphics: Option<String>,
    pub fps: Option<u32>,
    pub memory: Option<u32>,
    pub game: Option<String>,
    pub force_landscape: bool,
    pub keymap: Option<String>,
    pub mode: Option<String>,
    pub screen: Option<u16>,
    pub adb: Option<u16>,
}

#[derive(Default, Debug, Clone, PartialEq)]
pub struct RunInfo {
    pub pid: u32,
    pub mode: String,
    pub screen: u16,
    pub adb: u16,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub name: String,
    pub running: Option<RunInfo>,
}

pub fn valid_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 40 && !n.starts_with('-') && n.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

pub fn app_dir() -> PathBuf {
    let exe = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from("."));
    [exe.clone(), exe.join("../.."), PathBuf::from(".")]
        .into_iter()
        .find(|d| d.join("image/system").exists() || d.join("manydroid").is_dir() || d.join("home.txt").is_file())
        .unwrap_or(exe)
}

pub fn default_home_in(base: &Path) -> PathBuf { base.join("manydroid") }

pub fn resolve_home_in(base: &Path, env_override: Option<&str>) -> PathBuf {
    if let Some(v) = env_override.map(str::trim).filter(|s| !s.is_empty()) {
        return PathBuf::from(v);
    }
    if let Ok(t) = fs::read_to_string(base.join("home.txt")) {
        let s = t.trim();
        if !s.is_empty() { return PathBuf::from(s); }
    }
    default_home_in(base)
}

pub fn home_dir() -> PathBuf {
    let env = std::env::var("MANYDROID_HOME").ok();
    resolve_home_in(&app_dir(), env.as_deref())
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn sort_names(l: &mut [String]) {
    l.sort_by_key(|n| {
        let d = n.len() - n.bytes().rev().take_while(|c| c.is_ascii_digit()).count();
        (n[..d].to_string(), n[d..].parse::<u128>().unwrap_or(0), n.clone())
    });
}

fn json_raw<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let mut rest = s;
    loop {
        let i = rest.find(&needle)?;
        let after = rest[i + needle.len()..].trim_start();
        if let Some(v) = after.strip_prefix(':') {
            return Some(v.trim_start());
        }
        rest = &rest[i + needle.len()..];
    }
}

fn json_str(s: &str, key: &str) -> Option<String> {
    let v = json_raw(s, key)?;
    let v = v.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                x => out.push(x),
            },
            x => out.push(x),
        }
    }
    None
}

fn json_u64(s: &str, key: &str) -> Option<u64> {
    let v = json_raw(s, key)?;
    let digits: String = v.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn json_bool(s: &str, key: &str) -> Option<bool> {
    let v = json_raw(s, key)?;
    if v.starts_with("true") { Some(true) } else if v.starts_with("false") { Some(false) } else { None }
}

pub fn parse_cfg(json: &str) -> Cfg {
    Cfg {
        size: json_str(json, "size"),
        dpi: json_u64(json, "dpi").map(|n| n as i32),
        locale: json_str(json, "locale"),
        proxy: json_str(json, "proxy"),
        network: json_bool(json, "network"),
        graphics: json_str(json, "graphics"),
        fps: json_u64(json, "fps").map(|n| n as u32),
        memory: json_u64(json, "memory").map(|n| n as u32),
        game: json_str(json, "game"),
        force_landscape: json_bool(json, "force_landscape").unwrap_or(false),
        keymap: json_str(json, "keymap"),
        mode: json_str(json, "mode"),
        screen: json_u64(json, "screen").map(|n| n as u16),
        adb: json_u64(json, "adb").map(|n| n as u16),
    }
}

pub fn parse_run(json: &str) -> Option<RunInfo> {
    let pid = json_u64(json, "pid")? as u32;
    if pid == 0 { return None; }
    Some(RunInfo {
        pid,
        mode: json_str(json, "mode").unwrap_or_else(|| "web".into()),
        screen: json_u64(json, "screen").unwrap_or(0) as u16,
        adb: json_u64(json, "adb").unwrap_or(0) as u16,
    })
}

pub fn names_in(home: &Path) -> Vec<String> {
    let mut l: Vec<String> = fs::read_dir(home.join("devices"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|f| f.path().join("config.json").is_file())
        .filter_map(|f| f.file_name().into_string().ok())
        .filter(|n| valid_name(n))
        .collect();
    sort_names(&mut l);
    l
}

fn free_port(taken: &[u16], from: u16, step: u16) -> u16 {
    let mut p = from;
    loop {
        if !taken.contains(&p) && std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, p)).is_ok() {
            return p;
        }
        p = p.saturating_add(step);
        if p == u16::MAX { return from; }
    }
}

fn taken_ports_in(home: &Path) -> Vec<u16> {
    let mut taken = vec![];
    for other in names_in(home) {
        if let Ok(s) = fs::read_to_string(home.join("devices").join(&other).join("config.json")) {
            let c = parse_cfg(&s);
            if let Some(p) = c.screen { taken.push(p); }
            if let Some(p) = c.adb { taken.push(p); }
        }
    }
    taken
}

fn rewrite_cfg_ports(raw: &str, screen: u16, adb: u16, made: u64) -> String {
    let mut lines: Vec<String> = raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && *l != "{" && *l != "}")
        .map(|l| l.trim_end_matches(',').to_string())
        .filter(|l| !l.starts_with("\"screen\"") && !l.starts_with("\"adb\"") && !l.starts_with("\"made\""))
        .collect();
    lines.push(format!("\"screen\": {screen}"));
    lines.push(format!("\"adb\": {adb}"));
    lines.push(format!("\"made\": {made}"));
    format!("{{\n  {}\n}}\n", lines.join(",\n  "))
}

pub fn create_in(home: &Path, name: &str) -> Result<PathBuf, String> {
    if !valid_name(name) { return Err(format!("\"{name}\" is not a valid session name")); }
    let dev = home.join("devices").join(name);
    if dev.join("config.json").is_file() { return Err(format!("Session \"{name}\" already exists")); }
    fs::create_dir_all(dev.join("data")).map_err(|e| format!("create session: {e}"))?;
    let mut taken = taken_ports_in(home);
    let screen = free_port(&taken, SCREEN_BASE, 1);
    taken.push(screen);
    let adb = free_port(&taken, ADB_BASE, 2);
    let cfg = format!("{{\n  \"screen\": {screen},\n  \"adb\": {adb},\n  \"network\": true,\n  \"made\": {}\n}}\n", now_secs());
    fs::write(dev.join("config.json"), cfg).map_err(|e| format!("write config: {e}"))?;
    Ok(dev.join("data"))
}

pub fn duplicate_in(home: &Path, from: &str, to: &str) -> Result<PathBuf, String> {
    if !valid_name(from) { return Err(format!("\"{from}\" is not a valid session name")); }
    if !valid_name(to) { return Err(format!("\"{to}\" is not a valid session name")); }
    if from.eq_ignore_ascii_case(to) { return Err("New name must differ from source session".into()); }
    let src = home.join("devices").join(from);
    if !src.join("config.json").is_file() { return Err(format!("Session \"{from}\" does not exist")); }
    if names_in(home).iter().any(|n| n.eq_ignore_ascii_case(to)) { return Err(format!("Session \"{to}\" already exists")); }
    let dst = home.join("devices").join(to);
    let mut taken = taken_ports_in(home);
    let screen = free_port(&taken, SCREEN_BASE, 1);
    taken.push(screen);
    let adb = free_port(&taken, ADB_BASE, 2);
    let raw = fs::read_to_string(src.join("config.json")).unwrap_or_else(|_| "{\n  \"network\": true\n}\n".into());
    let cfg = rewrite_cfg_ports(&raw, screen, adb, now_secs());
    let res = (|| -> Result<PathBuf, String> {
        fs::create_dir_all(dst.join("data")).map_err(|e| format!("create target: {e}"))?;
        if src.join("data").is_dir() { copy_dir(&src.join("data"), &dst.join("data")).map_err(|e| format!("copy data: {e}"))?; }
        fs::write(dst.join("config.json"), cfg).map_err(|e| format!("write config: {e}"))?;
        Ok(dst.join("data"))
    })();
    if res.is_err() { let _ = fs::remove_dir_all(&dst); }
    res
}

pub fn rename_in(home: &Path, from: &str, to: &str) -> Result<(), String> {
    if !valid_name(from) { return Err(format!("\"{from}\" is not a valid session name")); }
    if !valid_name(to) { return Err(format!("\"{to}\" is not a valid session name")); }
    if from == to { return Ok(()); }
    let src = home.join("devices").join(from);
    if !src.join("config.json").is_file() { return Err(format!("Session \"{from}\" does not exist")); }
    let same_ci = from.eq_ignore_ascii_case(to);
    if !same_ci && names_in(home).iter().any(|n| n.eq_ignore_ascii_case(to)) {
        return Err(format!("Session \"{to}\" already exists"));
    }
    if read_run_in(home, from).is_some() { return Err(format!("Stop session \"{from}\" before renaming")); }
    let dst = home.join("devices").join(to);
    if same_ci {
        let tmp = home.join("devices").join(format!(".ren-{}-{}", std::process::id(), now_secs()));
        fs::rename(&src, &tmp).map_err(|e| format!("rename session: {e}"))?;
        if let Err(e) = fs::rename(&tmp, &dst) {
            let _ = fs::rename(&tmp, &src);
            return Err(format!("rename session: {e}"));
        }
    } else {
        fs::rename(&src, &dst).map_err(|e| format!("rename session: {e}"))?;
    }
    if fs::read_to_string(home.join("active.txt")).ok().is_some_and(|s| s.trim() == from) {
        set_active_in(home, to);
    }
    Ok(())
}

pub fn delete_in(home: &Path, name: &str) -> Result<(), String> {
    if !valid_name(name) { return Err(format!("\"{name}\" is not a valid session name")); }
    let p = home.join("devices").join(name);
    if !p.exists() { return Err(format!("Session \"{name}\" does not exist")); }
    if let Some(run) = read_run_in(home, name) {
        stop_pid(run.pid);
        for _ in 0..40 {
            if !pid_alive(run.pid) { break; }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        if pid_alive(run.pid) { return Err(format!("Could not stop running session \"{name}\"")); }
        clear_run_in(home, name, run.pid);
    }
    fs::remove_dir_all(&p).map_err(|e| format!("delete session: {e}"))?;
    if fs::read_to_string(home.join("active.txt")).ok().is_some_and(|s| s.trim() == name) {
        let rest = names_in(home);
        if let Some(first) = rest.first() { set_active_in(home, first); } else { let _ = fs::remove_file(home.join("active.txt")); }
    }
    Ok(())
}

pub fn ensure_default_in(base: &Path, home: &Path) -> Result<String, String> {
    let _ = fs::create_dir_all(home.join("devices"));
    let _ = fs::create_dir_all(home.join("templates"));
    let legacy = base.join("storage");
    let def_dir = home.join("devices/default");
    if !def_dir.join("config.json").is_file() {
        if legacy.is_dir() {
            fs::create_dir_all(&def_dir).map_err(|e| format!("migrate storage: {e}"))?;
            let dst = def_dir.join("data");
            if fs::rename(&legacy, &dst).is_err() {
                copy_dir(&legacy, &dst).map_err(|e| format!("copy storage: {e}"))?;
                let _ = fs::remove_dir_all(&legacy);
            }
        }
        if names_in(home).is_empty() || def_dir.join("data").is_dir() {
            let _ = create_in(home, "default");
        }
    }
    let active = fs::read_to_string(home.join("active.txt"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|n| valid_name(n) && home.join("devices").join(n).join("config.json").is_file());
    if let Some(a) = active { return Ok(a); }
    let list = names_in(home);
    if let Some(first) = list.first() { return Ok(first.clone()); }
    create_in(home, "default")?;
    Ok("default".into())
}

pub fn set_active_in(home: &Path, name: &str) {
    if valid_name(name) { let _ = fs::write(home.join("active.txt"), format!("{name}\n")); }
}

pub fn data_dir_in(home: &Path, name: &str) -> PathBuf { home.join("devices").join(name).join("data") }

pub fn load_cfg_in(home: &Path, name: &str) -> Cfg {
    fs::read_to_string(home.join("devices").join(name).join("config.json"))
        .map(|s| parse_cfg(&s))
        .unwrap_or_default()
}

pub fn write_run_in(home: &Path, name: &str, mode: &str, pid: u32, screen: u16, adb: u16) {
    let p = home.join("devices").join(name).join("run.json");
    let body = format!("{{\n  \"pid\": {pid},\n  \"mode\": \"{mode}\",\n  \"screen\": {screen},\n  \"adb\": {adb},\n  \"since\": {}\n}}\n", now_secs());
    let _ = fs::write(p, body);
}

pub fn clear_run_in(home: &Path, name: &str, my_pid: u32) {
    let p = home.join("devices").join(name).join("run.json");
    if let Ok(s) = fs::read_to_string(&p) {
        if parse_run(&s).is_some_and(|r| r.pid == my_pid) { let _ = fs::remove_file(p); }
    }
}

pub fn read_run_in(home: &Path, name: &str) -> Option<RunInfo> {
    let s = fs::read_to_string(home.join("devices").join(name).join("run.json")).ok()?;
    let r = parse_run(&s)?;
    if pid_alive(r.pid) { Some(r) } else { None }
}

pub fn list_in(home: &Path) -> Vec<Entry> {
    names_in(home)
        .into_iter()
        .map(|name| {
            let running = read_run_in(home, &name);
            Entry { name, running }
        })
        .collect()
}

pub fn next_free_name_in(home: &Path, prefix: &str) -> String {
    let existing = names_in(home);
    for i in 1..10_000 {
        let cand = format!("{prefix}-{i}");
        if !existing.contains(&cand) { return cand; }
    }
    format!("{prefix}-{}", now_secs())
}

#[cfg(windows)]
pub fn pid_alive(pid: u32) -> bool {
    if pid == 0 { return false; }
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn GetExitCodeProcess(h: isize, code: *mut u32) -> i32;
        fn CloseHandle(h: isize) -> i32;
    }
    unsafe {
        let h = OpenProcess(0x1000, 0, pid);
        if h == 0 { return false; }
        let mut c = 0u32;
        let on = GetExitCodeProcess(h, &mut c) != 0 && c == 259;
        CloseHandle(h);
        on
    }
}

#[cfg(not(windows))]
pub fn pid_alive(pid: u32) -> bool {
    pid != 0 && Path::new(&format!("/proc/{pid}")).exists()
}

#[cfg(windows)]
pub fn stop_pid(pid: u32) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("taskkill")
        .args(["/T", "/F", "/PID", &pid.to_string()])
        .creation_flags(0x0800_0000)
        .output();
}

#[cfg(not(windows))]
pub fn stop_pid(pid: u32) {
    unsafe { libc::kill(pid as i32, libc::SIGTERM); }
}

pub fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)? {
        let e = e?;
        if e.file_name() == ".lock" || e.file_name() == "run.json" { continue; }
        let (a, b, t) = (e.path(), to.join(e.file_name()), e.file_type()?);
        if t.is_dir() { copy_dir(&a, &b)?; continue; }
        #[cfg(unix)]
        if t.is_symlink() { std::os::unix::fs::symlink(fs::read_link(&a)?, &b)?; continue; }
        if t.is_file() { fs::copy(&a, &b)?; }
    }
    Ok(())
}

pub fn migrate_home_in(base: &Path, from: &Path, to: &Path) -> Result<PathBuf, String> {
    let from_abs = std::path::absolute(from).unwrap_or_else(|_| from.to_path_buf());
    let to_abs = std::path::absolute(to).unwrap_or_else(|_| to.to_path_buf());
    if from_abs == to_abs { return Ok(to_abs); }
    if to_abs.starts_with(&from_abs) || from_abs.starts_with(&to_abs) {
        return Err("New folder cannot be inside the current folder (or vice versa)".into());
    }
    let names = names_in(&from_abs);
    fs::create_dir_all(to_abs.join("devices")).map_err(|e| format!("create target: {e}"))?;
    fs::create_dir_all(to_abs.join("templates")).map_err(|e| format!("create templates: {e}"))?;
    for sub in ["devices", "templates"] {
        let src = from_abs.join(sub);
        if src.is_dir() { copy_dir(&src, &to_abs.join(sub)).map_err(|e| format!("copy {sub}: {e}"))?; }
    }
    if from_abs.join("active.txt").is_file() {
        let _ = fs::copy(from_abs.join("active.txt"), to_abs.join("active.txt"));
    }
    for n in &names {
        if !to_abs.join("devices").join(n).join("config.json").is_file() {
            return Err(format!("Migration verification failed for session \"{n}\""));
        }
    }
    let def = std::path::absolute(default_home_in(base)).unwrap_or_else(|_| default_home_in(base));
    let ptr = base.join("home.txt");
    if to_abs == def {
        let _ = fs::remove_file(&ptr);
    } else {
        fs::write(&ptr, format!("{}\n", to_abs.to_string_lossy())).map_err(|e| format!("write home.txt: {e}"))?;
    }
    for sub in ["devices", "templates"] { let _ = fs::remove_dir_all(from_abs.join(sub)); }
    let _ = fs::remove_file(from_abs.join("active.txt"));
    let _ = fs::remove_dir(&from_abs);
    Ok(to_abs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_home_resolution_precedence() {
        let d = std::env::temp_dir().join(format!("tinydroid-sess-home-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        assert_eq!(resolve_home_in(&d, None), d.join("manydroid"));
        assert_eq!(resolve_home_in(&d, Some("X:\\Custom")), PathBuf::from("X:\\Custom"));
        fs::write(d.join("home.txt"), "D:\\MySessions\n").unwrap();
        assert_eq!(resolve_home_in(&d, None), PathBuf::from("D:\\MySessions"));
        assert_eq!(resolve_home_in(&d, Some("X:\\Override")), PathBuf::from("X:\\Override"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn migrates_legacy_storage_and_creates_sessions() {
        let d = std::env::temp_dir().join(format!("tinydroid-sess-mig-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("storage/data/app")).unwrap();
        fs::write(d.join("storage/data/app/game.apk"), b"apk").unwrap();
        let home = default_home_in(&d);
        let active = ensure_default_in(&d, &home).unwrap();
        assert_eq!(active, "default");
        assert!(home.join("devices/default/data/data/app/game.apk").is_file());
        assert!(!d.join("storage").exists());
        create_in(&home, "alt-1").unwrap();
        assert_eq!(names_in(&home), vec!["alt-1", "default"]);
        assert!(create_in(&home, "alt-1").is_err());
        assert!(create_in(&home, "../bad").is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn smart_home_migration_moves_all_data_and_updates_pointer() {
        let root = std::env::temp_dir().join(format!("tinydroid-sess-move-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let base = root.join("app");
        let custom = root.join("moved-data");
        let def = default_home_in(&base);
        fs::create_dir_all(&base).unwrap();
        ensure_default_in(&base, &def).unwrap();
        fs::write(def.join("devices/default/data/save.dat"), b"progress").unwrap();
        set_active_in(&def, "default");
        migrate_home_in(&base, &def, &custom).unwrap();
        assert_eq!(resolve_home_in(&base, None), custom);
        assert_eq!(fs::read(custom.join("devices/default/data/save.dat")).unwrap(), b"progress");
        assert!(!def.exists());
        migrate_home_in(&base, &custom, &def).unwrap();
        assert_eq!(resolve_home_in(&base, None), def);
        assert!(!base.join("home.txt").exists());
        assert_eq!(fs::read(def.join("devices/default/data/save.dat")).unwrap(), b"progress");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parses_session_config_and_run_json() {
        let raw = r#"{"size":"1280x720","dpi":320,"locale":"en-US","proxy":"http://a:b@h:8080","network":false,"graphics":"gpu","fps":90,"memory":2048,"game":"on","force_landscape":true,"keymap":"moba","mode":"native","screen":18105,"adb":5705}"#;
        let c = parse_cfg(raw);
        assert_eq!(c.size.as_deref(), Some("1280x720"));
        assert_eq!(c.dpi, Some(320));
        assert_eq!(c.network, Some(false));
        assert_eq!(c.fps, Some(90));
        assert_eq!(c.memory, Some(2048));
        assert_eq!(c.game.as_deref(), Some("on"));
        assert!(c.force_landscape);
        assert_eq!(c.keymap.as_deref(), Some("moba"));
        assert_eq!(c.mode.as_deref(), Some("native"));
        assert_eq!((c.screen, c.adb), (Some(18105), Some(5705)));
        let r = parse_run(r#"{"pid":4242,"mode":"native","screen":18105,"adb":5705}"#).unwrap();
        assert_eq!((r.pid, r.mode.as_str(), r.screen, r.adb), (4242, "native", 18105, 5705));
    }

    #[test]
    fn duplicate_rename_delete_property() {
        use std::collections::{BTreeMap, HashSet};
        let root = std::env::temp_dir().join(format!("tinydroid-sess-crud-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("devices")).unwrap();
        create_in(&root, "default").unwrap();
        fs::write(root.join("devices/default/config.json"), "{\n  \"size\": \"1280x720\",\n  \"memory\": 2048,\n  \"screen\": 18100,\n  \"adb\": 5701,\n  \"network\": true,\n  \"made\": 1\n}\n").unwrap();
        fs::write(root.join("devices/default/data/save.bin"), b"seed0").unwrap();
        fs::write(root.join("devices/default/run.json"), "{\"pid\": 0}").unwrap();
        set_active_in(&root, "default");

        let mut model: BTreeMap<String, Vec<u8>> = BTreeMap::from([("default".into(), b"seed0".to_vec())]);
        let mut rng = 0x5e55_10a1_cafe_1235u64;
        let mut next = || -> u64 { rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17; rng };

        for step in 0..40u64 {
            let keys: Vec<String> = model.keys().cloned().collect();
            let op = next() % 4;
            match op {
                0 => {
                    let n = format!("s{step}");
                    create_in(&root, &n).unwrap();
                    let payload = format!("data-{step}").into_bytes();
                    fs::write(root.join("devices").join(&n).join("data/save.bin"), &payload).unwrap();
                    model.insert(n, payload);
                }
                1 => {
                    let src = &keys[(next() as usize) % keys.len()];
                    let dst = format!("dup-{step}");
                    duplicate_in(&root, src, &dst).unwrap();
                    assert!(!root.join("devices").join(&dst).join("run.json").exists());
                    let c_src = load_cfg_in(&root, src);
                    let c_dst = load_cfg_in(&root, &dst);
                    assert_ne!(c_src.screen, c_dst.screen);
                    assert_ne!(c_src.adb, c_dst.adb);
                    assert_eq!(c_src.memory, c_dst.memory);
                    assert_eq!(c_src.size, c_dst.size);
                    assert!(duplicate_in(&root, src, &dst.to_uppercase()).is_err());
                    let payload = model[src].clone();
                    model.insert(dst, payload);
                }
                2 => {
                    let src = keys[(next() as usize) % keys.len()].clone();
                    let dst = if step % 5 == 0 { src.to_uppercase() } else { format!("ren-{step}") };
                    if !src.eq_ignore_ascii_case(&dst) && model.keys().any(|k| k.eq_ignore_ascii_case(&dst)) { continue; }
                    set_active_in(&root, &src);
                    rename_in(&root, &src, &dst).unwrap();
                    assert_eq!(fs::read_to_string(root.join("active.txt")).unwrap().trim(), dst);
                    let payload = model.remove(&src).unwrap();
                    model.insert(dst, payload);
                }
                _ if keys.len() > 1 => {
                    let victim = keys[(next() as usize) % keys.len()].clone();
                    set_active_in(&root, &victim);
                    delete_in(&root, &victim).unwrap();
                    model.remove(&victim);
                    let act = fs::read_to_string(root.join("active.txt")).unwrap();
                    assert!(model.contains_key(act.trim()));
                }
                _ => {}
            }
            let disk_names = names_in(&root);
            assert_eq!(disk_names.len(), model.len());
            let mut ports = HashSet::new();
            for (k, v) in &model {
                assert_eq!(fs::read(root.join("devices").join(k).join("data/save.bin")).unwrap(), *v);
                let cfg = load_cfg_in(&root, k);
                assert!(ports.insert(cfg.screen.unwrap()), "duplicate screen port");
                assert!(ports.insert(cfg.adb.unwrap()), "duplicate adb port");
            }
        }
        assert!(rename_in(&root, "missing", "x").is_err());
        assert!(delete_in(&root, "missing").is_err());
        assert!(duplicate_in(&root, "missing", "x").is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
