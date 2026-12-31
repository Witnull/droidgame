//! The page and what it asks for. Only programs of this computer reach it, and only pages that come from here: a site somewhere else that sends requests to localhost is turned away.
use crate::devices::{each, Home};
use crate::tools;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

const PAGE: &str = include_str!("page.html");

struct Asked { method: String, path: String, query: Vec<(String, String)>, head: Vec<(String, String)>, len: u64 }
impl Asked {
    fn head(&self, k: &str) -> &str { self.head.iter().find(|h| h.0 == k).map_or("", |h| &h.1) }
    fn get(&self, k: &str) -> &str { self.query.iter().find(|h| h.0 == k).map_or("", |h| &h.1) }
}
fn plain(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        match (b[i], s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) { (b'%', Some(c)) => { out.push(c); i += 3; } (c, _) => { out.push(if c == b'+' { b' ' } else { c }); i += 1; } }
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn read(r: &mut BufReader<TcpStream>) -> Option<Asked> {
    // (a head without an end)
    let mut r = r.take(32 << 10);
    let mut l = String::new();
    r.read_line(&mut l).ok()?;
    let mut w = l.split_whitespace();
    let (method, target) = (w.next()?.to_string(), w.next()?.to_string());
    let (path, q) = target.split_once('?').unwrap_or((&target, ""));
    let query = q.split('&').filter(|x| !x.is_empty()).map(|x| { let (k, v) = x.split_once('=').unwrap_or((x, "")); (plain(k), plain(v)) }).collect();
    let mut head = vec![];
    loop { let mut l = String::new(); r.read_line(&mut l).ok()?; if !l.ends_with('\n') { return None; } let t = l.trim(); if t.is_empty() { break; } let (k, v) = t.split_once(':')?; head.push((k.to_ascii_lowercase(), v.trim().to_string())); }
    let len = head.iter().find(|h| h.0 == "content-length").map_or(Some(0), |h| h.1.parse().ok())?;
    Some(Asked { method, path: path.into(), query, head, len })
}
fn answer(s: &mut TcpStream, code: &str, kind: &str, body: &[u8]) {
    let h = format!("HTTP/1.1 {code}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src 'self' blob: data:; frame-src http://localhost:* http://127.0.0.1:*; frame-ancestors 'none'\r\nConnection: close\r\n\r\n", body.len());
    let _ = s.write_all(h.as_bytes()).and_then(|_| s.write_all(body));
}
fn tell(s: &mut TcpStream, code: &str, v: Value) { answer(s, code, "application/json", v.to_string().as_bytes()) }
/// Does this come from here? `Host` stands against names that somebody lets point to this computer, `Origin` against other pages
fn ours(a: &Asked, port: u16) -> bool {
    let host = a.head("host");
    let known = |h: &str| h == format!("localhost:{port}") || h == format!("127.0.0.1:{port}");
    let origin = a.head("origin");
    known(host) && (origin.is_empty() || origin.strip_prefix("http://").is_some_and(known)) && !matches!(a.head("sec-fetch-site"), "cross-site" | "same-site")
}
fn serve(h: &Home, s: TcpStream, port: u16) {
    let end = s.try_clone();
    respond(h, s, port);
    // whoever still sends when the answer is there gets to read it: a connection that closes with something unread in it takes the answer back
    if let Ok(mut s) = end { let _ = s.shutdown(std::net::Shutdown::Write); let _ = s.set_read_timeout(Some(Duration::from_secs(2))); let (t, mut b) = (Instant::now(), [0; 16 << 10]); while t.elapsed() < Duration::from_secs(5) && s.read(&mut b).is_ok_and(|n| n > 0) {} }
}
fn respond(h: &Home, s: TcpStream, port: u16) {
    let _ = s.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = s.set_nodelay(true);
    let Ok(mut out) = s.try_clone() else { return };
    let mut r = BufReader::new(s);
    let Some(a) = read(&mut r) else { return };
    // whoever follows a link to the page from elsewhere gets the page, and nothing more
    let link = a.method == "GET" && a.path == "/" && a.head("host").ends_with(&format!(":{port}")) && a.head("sec-fetch-mode") == "navigate";
    if !ours(&a, port) && !(link && ["localhost", "127.0.0.1"].contains(&a.head("host").split(':').next().unwrap_or(""))) { return answer(&mut out, "403 Forbidden", "text/plain", b"This is only for pages of Manydroid itself."); }
    let mut body = |most: u64| -> Option<Value> { if a.len > most { return None; } let mut b = vec![0; a.len as usize]; r.read_exact(&mut b).ok()?; serde_json::from_slice(&b).ok() };
    match (&a.method[..], &a.path[..]) {
        ("GET", "/") => answer(&mut out, "200 OK", "text/html; charset=utf-8", PAGE.as_bytes()),
        ("GET", "/api/state") => tell(&mut out, "200 OK", h.state()),
        ("GET", "/api/picture") => match h.picture(a.get("device")) { Ok(p) => answer(&mut out, "200 OK", "image/png", &p), Err(e) => tell(&mut out, "404 Not Found", json!({ "error": e })) },
        ("POST", "/api/call") => match body(4 << 20) {
            Some(v) => match tools::call(h, v["tool"].as_str().unwrap_or(""), &v["arguments"]) { Ok(c) => tell(&mut out, "200 OK", json!({ "content": c })), Err(e) => tell(&mut out, "400 Bad Request", json!({ "error": e })) },
            None => tell(&mut out, "400 Bad Request", json!({ "error": "this is no JSON" })),
        },
        // the file is the body, so that it never has to fit into memory
        ("POST", "/api/install") => { let r = install(h, &a, &mut r); match r { Ok(v) => tell(&mut out, "200 OK", v), Err(e) => { tell(&mut out, "400 Bad Request", json!({ "error": e })) } } }
        ("POST", "/mcp") => match body(4 << 20) {
            Some(m) => match tools::mcp(h, &m) { Some(v) => tell(&mut out, "200 OK", v), None => answer(&mut out, "202 Accepted", "text/plain", b"") },
            None => tell(&mut out, "400 Bad Request", json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "this is no JSON" } })),
        },
        (_, "/mcp") => answer(&mut out, "405 Method Not Allowed", "text/plain", b""),
        _ => answer(&mut out, "404 Not Found", "text/plain", b"There is nothing here."),
    }
}
fn install(h: &Home, a: &Asked, r: &mut BufReader<TcpStream>) -> Result<Value, String> {
    let name = a.get("name").rsplit(['/', '\\']).next().unwrap_or("").to_string();
    if name.is_empty() || name.starts_with('.') || name.contains(':') { return Err("the file has no name".into()); }
    let to = h.pick(a.get("devices"))?;
    if to.is_empty() { return Err("no device is chosen".into()); }
    let dir = h.dir().join("uploads").join(format!("{}-{:?}", std::process::id(), std::thread::current().id()).replace(['(', ')'], ""));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let done = (|| {
        let f = dir.join(&name);
        let n = std::io::copy(&mut r.take(a.len), &mut std::fs::File::create(&f).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        if n != a.len || n == 0 { return Err("the file did not arrive completely".to_string()); }
        let l = each(&to, |n| h.install(n, &f));
        Ok(json!({ "results": l.into_iter().map(|(n, r)| json!({ "device": n, "error": r.err() })).collect::<Vec<_>>() }))
    })();
    let _ = std::fs::remove_dir_all(&dir);
    done
}
/// Start what fell over and is to be started again, less and less often if that does not help
fn watch(h: &Home) {
    let mut tried: std::collections::HashMap<String, (u32, Instant)> = Default::default();
    loop {
        std::thread::sleep(Duration::from_secs(3));
        for n in h.names() {
            if !h.fallen(&n) || h.config(&n).map_or(true, |c| c["restart"] != json!(true)) { if tried.get(&n).is_some_and(|t| t.1.elapsed() > Duration::from_secs(600)) { tried.remove(&n); } continue; }
            let t = tried.entry(n.clone()).or_insert((0, Instant::now()));
            if t.0 > 0 && t.1.elapsed() < Duration::from_secs(5 << t.0.min(6)) { continue; }
            *t = (t.0 + 1, Instant::now());
            match h.start(&n) { Ok(()) => println!("{n} had stopped by itself and runs again"), Err(e) => eprintln!("{e}") }
        }
    }
}
pub fn run(h: Home, port: u16, show: bool) -> Result<(), String> {
    let l = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(|e| format!("port {port}: {e}. Is Manydroid open already? Another port: manydroid ui --port {}", port.saturating_add(1)))?;
    let port = l.local_addr().map_err(|e| e.to_string())?.port();
    let url = format!("http://localhost:{port}/");
    println!("Manydroid: {url}\nMCP: {url}mcp\nDevices are in {}. They go on when this ends.", h.dir().display());
    if show { crate::os::browse(&url); }
    let h = Arc::new(h);
    let w = h.clone();
    std::thread::spawn(move || watch(&w));
    for s in l.incoming().flatten() { let h = h.clone(); let _ = std::thread::Builder::new().stack_size(512 << 10).spawn(move || serve(&h, s, port)); }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn who_may_ask() {
        let a = |h: &str, o: &str, f: &str| ours(&Asked { method: "POST".into(), path: "/api/call".into(), query: vec![], head: vec![("host".into(), h.into()), ("origin".into(), o.into()), ("sec-fetch-site".into(), f.into())], len: 0 }, 9000);
        assert!(a("localhost:9000", "http://localhost:9000", "same-origin") && a("127.0.0.1:9000", "", ""));
        // a page elsewhere, a name that points here, a page of a device on another port
        assert!(!a("localhost:9000", "https://evil.example", "") && !a("evil.example:9000", "", "") && !a("localhost:9000", "http://localhost:18100", "same-site") && !a("localhost:9000", "null", ""));
    }
    #[test]
    fn addresses() { assert_eq!(plain("a%20b+c%2Fd%"), "a b c/d%"); }
}
