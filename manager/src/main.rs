//! Manydroid: many devices of Tinydroid at once. The page, the command line and the MCP server are three ways to the same few functions (tools.rs, devices.rs).
mod adb;
mod devices;
mod os;
mod tools;
mod web;

use devices::{each, Home, R};
use serde_json::{json, Map, Value};
use std::io::{BufRead, Write};

const HELP: &str = "manydroid: many small Androids on one computer

  manydroid                              the page in the browser (also: ui --port 9100 --no-browser)
  manydroid list                         all devices
  manydroid new 10 [--name test] [--from TEMPLATE] [size=720x1280 proxy=http://... ...]
  manydroid start|stop|delete WHO        start takes --native or --web; delete asks first (--yes skips)
  manydroid set WHO key=value ...        size, dpi, locale, proxy, network, restart, graphics, fps, memory, game, force_landscape, keymap, mode, note
  manydroid home [DIR | --reset]         show or migrate the shared session data folder
  manydroid clone DEVICE [5] [--name copy]
  manydroid rename OLD NEW
  manydroid template DEVICE NAME         keep it as a template
  manydroid templates [delete NAME]
  manydroid snapshot DEVICE [save|restore|delete NAME]
  manydroid install app.apk [--to WHO]
  manydroid open WHO org.example.app
  manydroid shell WHO COMMAND ...
  manydroid screenshot DEVICE file.png
  manydroid log DEVICE [--logcat]
  manydroid mcp                          the MCP server on standard input and output

WHO is a name, several with commas, a prefix with a star (test-*), or all, running, stopped.
MANYDROID_HOME says where the devices are, MANYDROID_ENGINE where tinydroid is, MANYDROID_IMAGE where the system image is.
";

/// The value of an option, which is taken out of the list
fn option(a: &mut Vec<String>, k: &str) -> R<Option<String>> { let Some(i) = a.iter().position(|x| x == k) else { return Ok(None) }; a.remove(i); if i < a.len() { Ok(Some(a.remove(i))) } else { Err(format!("{k} needs a value")) } }
fn flag(a: &mut Vec<String>, k: &str) -> bool { let n = a.len(); a.retain(|x| x != k); a.len() < n }
fn settings(a: &[String]) -> R<Value> { let mut m = Map::new(); for x in a { let (k, v) = x.split_once('=').ok_or_else(|| format!("\"{x}\" is not key=value"))?; m.insert(k.into(), v.into()); } Ok(m.into()) }

fn list(h: &Home) {
    let s = h.state();
    let l = s["devices"].as_array().unwrap();
    if l.is_empty() { println!("There are no devices yet. Make some: manydroid new 5"); return; }
    let wide = l.iter().map(|d| d["name"].as_str().unwrap_or("").len()).max().unwrap_or(0).max(6);
    println!("{:wide$}  {:14}  {:>7}  {:24}  adb", "name", "state", "memory", "screen");
    for d in l {
        let on = d["running"] == json!(true);
        let mode = d["mode"].as_str().unwrap_or("web");
        println!("{:wide$}  {:14}  {:>7}  {:24}  {}", d["name"].as_str().unwrap_or(""), if on { format!("runs ({mode})") } else if d["crashed"] == json!(true) { "fell over".into() } else { "off".into() }, d["ram"].as_u64().map_or("".into(), |r| format!("{} MB", r >> 20)), if on && mode != "native" { format!("http://localhost:{}/", d["screen"]) } else if on { "native window".into() } else { "".into() }, if on { format!("localhost:{}", d["adb"]) } else { "".into() });
    }
}
fn run() -> R<()> {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    let what = if a.is_empty() || a[0].starts_with("--") && a[0] != "--help" && a[0] != "--version" { "ui".to_string() } else { a.remove(0) };
    match &what[..] { "help" | "--help" | "-h" => { print!("{HELP}"); return Ok(()); } "version" | "--version" => { println!("manydroid {}", env!("CARGO_PKG_VERSION")); return Ok(()); } _ => {} }
    let h = Home::find()?;
    // what a tool answers, on the terminal
    let show = |r: R<Value>| -> R<()> { for c in r?.as_array().into_iter().flatten() { println!("{}", c["text"].as_str().unwrap_or("")); } Ok(()) };
    let call = |name: &str, v: Value| show(tools::call(&h, name, &v));
    let need = |a: &[String], i: usize, what: &str| a.get(i).cloned().ok_or_else(|| format!("{what} is missing. manydroid help shows how it goes"));
    match &what[..] {
        "ui" => { let port = option(&mut a, "--port")?.map_or(Ok(9100), |p| p.parse().map_err(|_| format!("\"{p}\" is no port")))?; let quiet = flag(&mut a, "--no-browser"); if let Some(x) = a.first() { return Err(format!("what is {x}?")); } web::run(h, port, !quiet) }
        "mcp" => { for l in std::io::stdin().lock().lines() { let l = l.map_err(|e| e.to_string())?; if l.trim().is_empty() { continue; } let v = match serde_json::from_str(&l) { Ok(m) => tools::mcp(&h, &m), Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": e.to_string() } })) }; if let Some(v) = v { println!("{v}"); let _ = std::io::stdout().flush(); } } Ok(()) }
        "list" | "ls" => { list(&h); Ok(()) }
        "new" => { let (name, from) = (option(&mut a, "--name")?, option(&mut a, "--from")?); let count = a.first().and_then(|n| n.parse::<u64>().ok()); if count.is_some() { a.remove(0); } call("create_devices", json!({ "count": count.unwrap_or(1), "prefix": name.as_deref().unwrap_or(from.as_deref().unwrap_or("droid")), "template": from, "settings": settings(&a)? })) }
        "start" => { let mode = if flag(&mut a, "--native") { Some("native") } else if flag(&mut a, "--web") { Some("web") } else { None }; call("start_devices", json!({ "devices": need(&a, 0, "Which device")?, "mode": mode })) }
        "stop" => call("stop_devices", json!({ "devices": need(&a, 0, "Which device")? })),
        "home" => {
            if flag(&mut a, "--reset") { return call("change_home", json!({ "path": "" })); }
            match a.first() { Some(p) => call("change_home", json!({ "path": p })), None => { println!("{}", h.dir().display()); Ok(()) } }
        }
        "delete" => {
            let yes = flag(&mut a, "--yes");
            let l = h.pick(&need(&a, 0, "Which device")?)?;
            if l.is_empty() { return Err("no device fits".into()); }
            if !yes { print!("Delete {} with everything in them? [y/N] ", l.join(", ")); let _ = std::io::stdout().flush(); let mut s = String::new(); let _ = std::io::stdin().read_line(&mut s); if !s.trim().eq_ignore_ascii_case("y") { println!("Nothing is deleted."); return Ok(()); } }
            call("delete_devices", json!({ "devices": l.join(",") }))
        }
        "set" => call("configure_devices", json!({ "devices": need(&a, 0, "Which device")?, "settings": settings(&a[1..])? })),
        "clone" => { let name = option(&mut a, "--name")?; call("clone_device", json!({ "device": need(&a, 0, "Which device")?, "count": a.get(1).map_or(Ok(1), |n| n.parse::<u64>().map_err(|_| format!("\"{n}\" is no number")))?, "prefix": name })) }
        "rename" => call("rename_device", json!({ "device": need(&a, 0, "Which device")?, "name": need(&a, 1, "New name")? })),
        "template" => call("save_template", json!({ "device": need(&a, 0, "Which device")?, "template": need(&a, 1, "Its name")? })),
        "templates" => match a.first().map(|x| &x[..]) { None => { println!("{}", h.templates().join("\n")); Ok(()) } Some("delete") => call("delete_template", json!({ "template": need(&a, 1, "Its name")? })), Some(x) => Err(format!("what is {x}?")) },
        "snapshot" => { let d = need(&a, 0, "Which device")?; if a.len() < 2 { for s in h.snapshots(&d)? { println!("{}", s["name"].as_str().unwrap_or("")); } return Ok(()); } call("snapshot", json!({ "device": d, "action": a[1], "name": a.get(2) })) }
        "install" => {
            let to = option(&mut a, "--to")?.unwrap_or("running".into());
            let l = h.pick(&to)?;
            if l.is_empty() { return Err(if to == "running" { "no device is running. --to all takes those that are off, too".into() } else { "no device fits".into() }); }
            let mut bad = 0;
            for f in &a { let f = std::path::Path::new(f); if !f.is_file() { return Err(format!("there is no file {}", f.display())); } for (n, r) in each(&l, |n| h.install(n, f)) { match r { Ok(()) => println!("{n}: installed"), Err(e) => { bad += 1; println!("{n}: failed: {e}"); } } } }
            if a.is_empty() { Err("Which file?".into()) } else if bad > 0 { Err(format!("{bad} went wrong")) } else { Ok(()) }
        }
        "open" => call("open_app", json!({ "devices": need(&a, 0, "Which device")?, "app": need(&a, 1, "Which app")? })),
        "shell" => { need(&a, 1, "The command")?; call("shell", json!({ "devices": a[0], "command": a[1..].join(" ") })) }
        "screenshot" => { let f = need(&a, 1, "The file")?; std::fs::write(&f, h.picture(&need(&a, 0, "Which device")?)?).map_err(|e| format!("{f}: {e}")) }
        "log" => { let l = flag(&mut a, "--logcat"); call("read_log", json!({ "device": need(&a, 0, "Which device")?, "logcat": l, "lines": 500 })) }
        x => Err(format!("there is no command \"{x}\". manydroid help shows all")),
    }
}
fn main() { if let Err(e) = run() { eprintln!("{e}"); std::process::exit(1); } }
