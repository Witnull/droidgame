//! What can be done with devices, for an agent (MCP), the page and the command line alike
use crate::adb::quote;
use crate::devices::{each, Home, R};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

/// Something on the screen, and where to touch it
#[derive(Debug, PartialEq)]
pub struct Spot { pub text: String, pub id: String, pub kind: String, pub x: i64, pub y: i64, pub click: bool, pub scroll: bool, pub edit: bool }
fn plain(s: &str) -> String { let mut s = s.to_string(); for (a, b) in [("&quot;", "\""), ("&apos;", "'"), ("&lt;", "<"), ("&gt;", ">"), ("&#10;", " "), ("&amp;", "&")] { s = s.replace(a, b); } s }
/// The list of views that uiautomator writes, without those that say nothing
pub fn spots(xml: &str) -> Vec<Spot> {
    xml.split("<node ").skip(1).filter_map(|n| {
        let n = n.split_once('>').map_or(n, |x| x.0);
        let get = |k: &str| { let a = n.find(&format!("{k}=\"")).filter(|i| *i == 0 || n.as_bytes()[i - 1] == b' ')? + k.len() + 2; Some(plain(&n[a..a + n[a..].find('"')?])) };
        let b: Vec<i64> = get("bounds")?.split(|c: char| !c.is_ascii_digit() && c != '-').filter_map(|v| v.parse().ok()).collect();
        if b.len() != 4 || b[2] <= b[0] || b[3] <= b[1] { return None; }
        let yes = |k: &str| get(k).as_deref() == Some("true");
        let text = get("text").filter(|t| !t.is_empty()).or_else(|| get("content-desc")).unwrap_or_default();
        let kind = get("class").unwrap_or_default().rsplit('.').next().unwrap_or("").to_string();
        let s = Spot { text, id: get("resource-id").unwrap_or_default().rsplit('/').next().unwrap_or("").into(), x: (b[0] + b[2]) / 2, y: (b[1] + b[3]) / 2, click: yes("clickable"), scroll: yes("scrollable"), edit: kind.contains("EditText"), kind };
        (!s.text.is_empty() || s.click || s.scroll || s.edit).then_some(s)
    }).collect()
}
fn look(h: &Home, n: &str) -> R<Vec<Spot>> {
    let s = h.shell(n, "uiautomator dump /sdcard/.look.xml >/dev/null && cat /sdcard/.look.xml; rm -f /sdcard/.look.xml")?;
    let s = s.text;
    if s.contains("<hierarchy") { Ok(spots(&s)) } else { Err(format!("the screen can't be read: {}", s.trim())) }
}
pub const KEYS: &[(&str, u32)] = &[("back", 4), ("home", 3), ("enter", 66), ("delete", 67), ("tab", 61), ("escape", 111), ("up", 19), ("down", 20), ("left", 21), ("right", 22), ("menu", 82), ("recents", 187), ("volume_up", 24), ("volume_down", 25)];

/// Hands: what a finger or a keyboard does
pub fn act(h: &Home, n: &str, a: &Value) -> R<String> {
    let num = |k: &str| a[k].as_f64().filter(|v| v.is_finite()).map(|v| v.round() as i64).ok_or_else(|| format!("{k} is missing"));
    let s = |k: &str| a[k].as_str().filter(|s| !s.is_empty()).ok_or_else(|| format!("{k} is missing"));
    let cmd = match a["do"].as_str().unwrap_or("") {
        "tap" if a["text"].is_string() => {
            let want = s("text")?.to_lowercase();
            let l = look(h, n)?;
            let p = l.iter().find(|p| p.text.to_lowercase() == want).or_else(|| l.iter().find(|p| p.text.to_lowercase().contains(&want))).ok_or_else(|| format!("nothing on the screen says \"{want}\""))?;
            format!("input tap {} {}", p.x, p.y)
        }
        "tap" => format!("input tap {} {}", num("x")?, num("y")?),
        "hold" => format!("input swipe {0} {1} {0} {1} 800", num("x")?, num("y")?),
        "swipe" => format!("input swipe {} {} {} {} {}", num("x")?, num("y")?, num("to_x")?, num("to_y")?, a["ms"].as_u64().unwrap_or(300).clamp(1, 20_000)),
        // (input makes a space of %s, and so does the shell of nothing else)
        "type" => format!("input text {}", quote(&s("text")?.replace(' ', "%s"))),
        "key" => { let k = s("key")?.to_lowercase(); let c = KEYS.iter().find(|x| x.0 == k).map(|x| x.1).or_else(|| k.parse().ok()).ok_or_else(|| format!("there is no key \"{k}\""))?; format!("input keyevent {c}") }
        "open" => format!("monkey -p {} 1", quote(s("app")?)),
        "uninstall" => format!("pm uninstall {}", quote(s("app")?)),
        x => return Err(format!("nobody knows how to \"{x}\"")),
    };
    // (without a code: it has brought the device to another app itself, as the key for home does)
    let s = h.shell(n, &cmd)?;
    let r = s.text.trim();
    if s.code.is_some_and(|c| c != 0) || r.contains("monkey aborted") || r.starts_with("Failure") { Err(if r.contains("aborted") { "there is no such app on it".into() } else { r.into() }) } else { Ok(if r.is_empty() || r.contains("Events injected") { "done".into() } else { r.into() }) }
}

fn tool(name: &str, about: &str, must: &[&str], p: Value) -> Value { json!({ "name": name, "description": about, "inputSchema": { "type": "object", "properties": p, "required": must } }) }
pub fn list() -> Value {
    let one = json!({ "type": "string", "description": "Name of a device" });
    let many = json!({ "type": "string", "description": "Names with commas, a prefix with a star (test-*), or all, running, stopped" });
    let (s, n) = (|d: &str| json!({ "type": "string", "description": d }), |d: &str| json!({ "type": "integer", "description": d }));
    json!([
        tool("list_devices", "All devices: whether they run, their ports, memory and settings; and the templates", &[], json!({})),
        tool("create_devices", "Make new devices, as many as wanted, empty or from a template. They are off until start_devices", &[], json!({ "count": n("How many (1)"), "prefix": s("They are called prefix-1, prefix-2 ... (droid)"), "template": s("Name of a template"), "settings": { "type": "object", "description": "size (720x1280), dpi, locale (en-US), proxy (http://user:password@host:port), network (true), restart (start again after a crash), graphics (auto, gpu, cpu), fps, memory (MB), game (auto, on, off), force_landscape (bool), keymap (moba, racing, rpg), mode (web, native), note" } })),
        tool("configure_devices", "Change settings. They count from the next start", &["devices", "settings"], json!({ "devices": many, "settings": { "type": "object", "description": "As in create_devices; null takes one away" } })),
        tool("start_devices", "Start devices in browser wall (web) or native desktop window (native)", &["devices"], json!({ "devices": many, "mode": s("Optional launch mode: web or native") })),
        tool("change_home", "Move all session data to a new folder (smart migration), or reset to portable default when path is empty", &[], json!({ "path": s("Target folder path, or empty for portable default") })),
        tool("stop_devices", "Stop devices", &["devices"], json!({ "devices": many })),
        tool("delete_devices", "Delete devices with all their data, for good", &["devices"], json!({ "devices": many })),
        tool("rename_device", "Rename a device", &["device", "name"], json!({ "device": one, "name": s("New device name") })),
        tool("clone_device", "Copies of a device with its apps and data", &["device"], json!({ "device": one, "count": n("How many (1)"), "prefix": s("Name of the copies (that of the device)") })),
        tool("save_template", "Keep a device as a template for new ones", &["device", "template"], json!({ "device": one, "template": s("Name of the template") })),
        tool("delete_template", "Delete a template. Devices made from it stay", &["template"], json!({ "template": s("Name of the template") })),
        tool("snapshot", "Save the state of a device, go back to it, or list what is saved", &["device", "action"], json!({ "device": one, "action": { "type": "string", "enum": ["save", "restore", "delete", "list"] }, "name": s("Name of the snapshot") })),
        tool("install_app", "Install an app from a file on this computer (.apk, .xapk, .apks, .apkm)", &["devices", "file"], json!({ "devices": many, "file": s("Path of the file") })),
        tool("uninstall_app", "Remove an app", &["devices", "app"], json!({ "devices": many, "app": s("Package name, such as org.example.app") })),
        tool("list_apps", "Which apps are installed", &["device"], json!({ "device": one })),
        tool("open_app", "Open an app", &["devices", "app"], json!({ "devices": many, "app": s("Package name") })),
        tool("read_screen", "What is on the screen as text, with the place to tap for each thing. Try this before screenshot: it is smaller and exact. Games draw their own screen and show nothing here", &["device"], json!({ "device": one })),
        tool("screenshot", "A picture of the screen", &["device"], json!({ "device": one })),
        tool("tap", "Tap a place in pixels of the screenshot, or something by its text", &["devices"], json!({ "devices": many, "x": n("From the left"), "y": n("From the top"), "text": s("What is written on it, instead of x and y"), "hold": { "type": "boolean", "description": "Hold it" } })),
        tool("swipe", "Swipe from one place to another", &["devices", "x", "y", "to_x", "to_y"], json!({ "devices": many, "x": n("From"), "y": n("From"), "to_x": n("To"), "to_y": n("To"), "ms": n("How long (300)") })),
        tool("type_text", "Type into the field that has the focus", &["devices", "text"], json!({ "devices": many, "text": s("The text") })),
        tool("press_key", "Press a key", &["devices", "key"], json!({ "devices": many, "key": s("back, home, enter, delete, tab, up, down, left, right, menu, volume_up, volume_down, or a number of Android") })),
        tool("shell", "Run a command in the shell of devices", &["devices", "command"], json!({ "devices": many, "command": s("Such as: pm list packages -3") })),
        tool("read_log", "The last lines of a device: what the device itself writes, or logcat of its apps", &["device"], json!({ "device": one, "logcat": { "type": "boolean", "description": "Those of the apps" }, "lines": n("How many (100)") })),
    ])
}
fn text(s: impl Into<String>) -> Value { json!([{ "type": "text", "text": s.into() }]) }
/// A line for each device; an error only if it went wrong everywhere
fn told(l: Vec<(String, R<String>)>) -> R<Value> {
    if l.is_empty() { return Err("no device fits".into()); }
    let bad = l.iter().all(|x| x.1.is_err());
    let s: Vec<String> = l.into_iter().map(|(n, r)| match r { Ok(t) if t.contains('\n') => format!("{n}:\n{t}"), Ok(t) => format!("{n}: {t}"), Err(t) => format!("{n}: failed: {t}") }).collect();
    if bad { Err(s.join("\n")) } else { Ok(text(s.join("\n"))) }
}
pub fn call(h: &Home, name: &str, a: &Value) -> R<Value> {
    let s = |k: &str| a[k].as_str().filter(|s| !s.is_empty()).ok_or_else(|| format!("{k} is missing"));
    let many = || h.pick(s("devices")?);
    let hands = |v: Value| -> R<Value> { told(each(&many()?, |n| act(h, n, &v))) };
    let done = |_| "done".to_string();
    let count = a["count"].as_u64().unwrap_or(1) as usize;
    match name {
        "list_devices" => Ok(text(serde_json::to_string_pretty(&h.state()).unwrap())),
        "create_devices" => Ok(text(h.create(count, a["prefix"].as_str().unwrap_or("droid"), a["template"].as_str(), &a["settings"])?.join("\n"))),
        "configure_devices" => told(each(&many()?, |n| h.configure(n, &a["settings"]).map(done))),
        "start_devices" => { let mode = a["mode"].as_str().filter(|m| !m.is_empty()); told(each(&many()?, |n| h.start_mode(n, mode).map(|_| "runs".into()))) }
        "change_home" => { let p = a["path"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(Path::new); let to = h.migrate(p)?; Ok(text(format!("Moved data to {}", to.display()))) }
        "stop_devices" => told(each(&many()?, |n| h.stop(n).map(|_| "is off".into()))),
        "delete_devices" => told(each(&many()?, |n| h.delete(n).map(|_| "deleted".into()))),
        "rename_device" => { let (from, to) = (s("device")?, s("name")?); h.rename(from, to)?; Ok(text(format!("{from} -> {to}"))) }
        "clone_device" => Ok(text(h.clone(s("device")?, count, a["prefix"].as_str().filter(|p| !p.is_empty()))?.join("\n"))),
        "save_template" => h.template(s("device")?, s("template")?).map(|_| text("saved")),
        "delete_template" => h.forget_template(s("template")?).map(|_| text("deleted")),
        "snapshot" => { let d = s("device")?; match s("action")? { "save" => h.snapshot(d, s("name")?), "restore" => h.restore(d, s("name")?), "delete" => h.forget_snapshot(d, s("name")?), "list" => return Ok(text(serde_json::to_string(&h.snapshots(d)?).unwrap())), x => return Err(format!("there is no action \"{x}\"")) }.map(|_| text("done")) }
        "install_app" => { let f = s("file")?; if !Path::new(f).is_file() { return Err(format!("there is no file {f}")); } told(each(&many()?, |n| h.install(n, Path::new(f)).map(|_| "installed".into()))) }
        "uninstall_app" => hands(json!({ "do": "uninstall", "app": a["app"] })),
        "list_apps" => Ok(text(h.shell(s("device")?, "pm list packages -3")?.text.lines().filter_map(|l| l.strip_prefix("package:")).collect::<Vec<_>>().join("\n"))),
        "open_app" => hands(json!({ "do": "open", "app": a["app"] })),
        "read_screen" => {
            let l = look(h, s("device")?)?;
            let l: Vec<String> = l.iter().map(|p| { let mut w = vec![]; if p.click { w.push("tap"); } if p.edit { w.push("type"); } if p.scroll { w.push("scroll"); } format!("({}, {}) {} \"{}\"{}{}", p.x, p.y, p.kind, p.text, if p.id.is_empty() { String::new() } else { format!(" #{}", p.id) }, if w.is_empty() { String::new() } else { format!(" [{}]", w.join(", ")) }) }).collect();
            Ok(text(if l.is_empty() { "Nothing here has text. Use screenshot.".into() } else { l.join("\n") }))
        }
        "screenshot" => Ok(json!([{ "type": "image", "mimeType": "image/png", "data": base64(&h.picture(s("device")?)?) }])),
        "tap" => { let mut v = a.clone(); v["do"] = if a["hold"] == json!(true) { "hold" } else { "tap" }.into(); hands(v) }
        "swipe" | "type_text" | "press_key" => { let mut v = a.clone(); v["do"] = match name { "swipe" => "swipe", "type_text" => "type", _ => "key" }.into(); hands(v) }
        "shell" => { let c = s("command")?; told(each(&many()?, |n| h.shell(n, c).map(|t| { let s = t.text.trim_end(); match t.code { Some(0) => s.to_string(), Some(k) => format!("{s}\n(it ended with code {k})").trim_start().to_string(), None => format!("{s}\n(the device went over to another app before this came to its end)").trim_start().to_string() } }))) }
        "read_log" => { let (d, k) = (s("device")?, a["lines"].as_u64().unwrap_or(100).clamp(1, 5000)); if a["logcat"] == json!(true) { crate::adb::shell(h.port(d)?, &format!("logcat -d -t {k}"), Duration::from_secs(20)).map(|s| text(s.text)) } else { h.log(d, k as usize).map(text) } }
        _ => Err(format!("there is no tool \"{name}\"")),
    }
}
pub fn base64(d: &[u8]) -> String {
    let a = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(d.len() * 4 / 3 + 4);
    for c in d.chunks(3) { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; for k in 0..4 { s.push(if k <= c.len() { a[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' }); } }
    s
}
/// One message of the Model Context Protocol. None: it wants no answer
pub fn mcp(h: &Home, m: &Value) -> Option<Value> {
    let id = m.get("id").filter(|i| !i.is_null())?;
    let p = &m["params"];
    let r = match m["method"].as_str().unwrap_or("") {
        "initialize" => Ok(json!({ "protocolVersion": p["protocolVersion"].as_str().unwrap_or("2025-06-18"), "capabilities": { "tools": {} }, "serverInfo": { "name": "manydroid", "version": env!("CARGO_PKG_VERSION") }, "instructions": "Many small Android 11 devices on this computer. Usual way: list_devices, create_devices, start_devices, install_app, open_app; then read_screen, tap and type_text, and screenshot where read_screen shows nothing." })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": list() })),
        "tools/call" => Ok(match call(h, p["name"].as_str().unwrap_or(""), &p["arguments"]) { Ok(c) => json!({ "content": c }), Err(x) => json!({ "content": text(x), "isError": true }) }),
        x => Err(json!({ "code": -32601, "message": format!("no method {x}") })),
    };
    Some(match r { Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }), Err(x) => json!({ "jsonrpc": "2.0", "id": id, "error": x }) })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn screen() {
        let l = spots(r#"<?xml?><hierarchy><node index="0" text="" class="android.widget.FrameLayout" clickable="false" bounds="[0,0][720,1280]"><node text="Save &amp; go" resource-id="a.b:id/ok" class="android.widget.Button" content-desc="" clickable="true" bounds="[10,20][110,60]"/><node text="" class="android.widget.EditText" bounds="[0,100][720,200]" /></node></hierarchy>"#);
        assert_eq!(l.len(), 2);
        assert_eq!((&l[0].text[..], &l[0].id[..], l[0].x, l[0].y, l[0].click), ("Save & go", "ok", 60, 40, true));
        assert!(l[1].edit);
    }
    #[test]
    fn letters() { for (a, b) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v")] { assert_eq!(base64(a.as_bytes()), b); } }
}
