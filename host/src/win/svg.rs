use super::api::*;
use std::collections::HashMap;
use std::sync::Mutex;

pub const ICONS: [&str; 18] = [
    include_str!("../../../assets/icons/arrow-left.svg"),
    include_str!("../../../assets/icons/circle.svg"),
    include_str!("../../../assets/icons/chevron-right.svg"),
    include_str!("../../../assets/icons/folder-plus.svg"),
    include_str!("../../../assets/icons/gamepad-2.svg"),
    include_str!("../../../assets/icons/rotate-cw.svg"),
    include_str!("../../../assets/icons/volume-2.svg"),
    include_str!("../../../assets/icons/camera.svg"),
    include_str!("../../../assets/icons/wifi.svg"),
    include_str!("../../../assets/icons/sliders-horizontal.svg"),
    include_str!("../../../assets/icons/maximize-2.svg"),
    include_str!("../../../assets/icons/chevron-left.svg"),
    include_str!("../../../assets/icons/volume-x.svg"),
    include_str!("../../../assets/icons/wifi-off.svg"),
    include_str!("../../../assets/icons/minimize-2.svg"),
    include_str!("../../../assets/icons/layers.svg"),
    include_str!("../../../assets/icons/download.svg"),
    include_str!("../../../assets/icons/rotate-device.svg"),
];

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let k = format!("{name}=\"");
    let i = tag.find(&k)? + k.len();
    Some(&tag[i..i + tag[i..].find('"')?])
}
fn attr_f(tag: &str, name: &str) -> f32 { attr(tag, name).and_then(|v| v.parse().ok()).unwrap_or(0.0) }

struct Tok<'a> { b: &'a [u8], i: usize }
impl<'a> Tok<'a> {
    fn skip(&mut self) { while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b',' | b'\t' | b'\n' | b'\r') { self.i += 1; } }
    fn cmd(&mut self) -> Option<u8> { self.skip(); let c = *self.b.get(self.i)?; if c.is_ascii_alphabetic() { self.i += 1; Some(c) } else { None } }
    fn flag(&mut self) -> Option<f32> { self.skip(); let c = *self.b.get(self.i)?; if c == b'0' || c == b'1' { self.i += 1; Some((c - b'0') as f32) } else { None } }
    fn num(&mut self) -> Option<f32> {
        self.skip();
        let s = self.i;
        if self.i < self.b.len() && matches!(self.b[self.i], b'+' | b'-') { self.i += 1; }
        let mut dot = false;
        while self.i < self.b.len() {
            match self.b[self.i] {
                b'0'..=b'9' => self.i += 1,
                b'.' if !dot => { dot = true; self.i += 1; }
                _ => break,
            }
        }
        if self.i == s || (self.i == s + 1 && !self.b[s].is_ascii_digit()) { self.i = s; return None; }
        std::str::from_utf8(&self.b[s..self.i]).ok()?.parse().ok()
    }
}

fn arc_segs(out: &mut Vec<((f32, f32), (f32, f32))>, x1: f32, y1: f32, mut rx: f32, mut ry: f32, rot: f32, large: bool, sweep: bool, x2: f32, y2: f32) {
    if (x1 - x2).abs() < 1e-4 && (y1 - y2).abs() < 1e-4 { return; }
    rx = rx.abs(); ry = ry.abs();
    if rx < 1e-4 || ry < 1e-4 { out.push(((x1, y1), (x2, y2))); return; }
    let phi = rot.to_radians();
    let (cp, sp) = (phi.cos(), phi.sin());
    let (dx, dy) = ((x1 - x2) * 0.5, (y1 - y2) * 0.5);
    let (x1p, y1p) = (cp * dx + sp * dy, -sp * dx + cp * dy);
    let lam = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lam > 1.0 { let s = lam.sqrt(); rx *= s; ry *= s; }
    let num = (rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p).max(0.0);
    let den = (rx * rx * y1p * y1p + ry * ry * x1p * x1p).max(1e-9);
    let k = (num / den).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (cxp, cyp) = (k * rx * y1p / ry, -k * ry * x1p / rx);
    let (cx, cy) = (cp * cxp - sp * cyp + (x1 + x2) * 0.5, sp * cxp + cp * cyp + (y1 + y2) * 0.5);
    let ang = |ux: f32, uy: f32, vx: f32, vy: f32| -> f32 {
        let a = ((ux * vx + uy * vy) / ((ux * ux + uy * uy).sqrt() * (vx * vx + vy * vy).sqrt()).max(1e-9)).clamp(-1.0, 1.0).acos();
        if ux * vy - uy * vx < 0.0 { -a } else { a }
    };
    let t1 = ang(1.0, 0.0, (x1p - cxp) / rx, (y1p - cyp) / ry);
    let mut dt = ang((x1p - cxp) / rx, (y1p - cyp) / ry, (-x1p - cxp) / rx, (-y1p - cyp) / ry);
    if !sweep && dt > 0.0 { dt -= std::f32::consts::TAU; }
    if sweep && dt < 0.0 { dt += std::f32::consts::TAU; }
    let steps = ((dt.abs() / 0.25).ceil() as usize).clamp(4, 24);
    let mut prev = (x1, y1);
    for i in 1..=steps {
        let t = t1 + dt * (i as f32 / steps as f32);
        let (ax, ay) = (rx * t.cos(), ry * t.sin());
        let cur = (cp * ax - sp * ay + cx, sp * ax + cp * ay + cy);
        out.push((prev, cur));
        prev = cur;
    }
}

fn parse_path(d: &str, out: &mut Vec<((f32, f32), (f32, f32))>) {
    let mut t = Tok { b: d.as_bytes(), i: 0 };
    let (mut x, mut y, mut sx, mut sy, mut cmd) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0u8);
    while t.i < t.b.len() {
        if let Some(c) = t.cmd() { cmd = c; } else if cmd == 0 { break; }
        let rel = cmd.is_ascii_lowercase();
        match cmd.to_ascii_uppercase() {
            b'M' => {
                let (Some(nx), Some(ny)) = (t.num(), t.num()) else { break };
                x = if rel { x + nx } else { nx }; y = if rel { y + ny } else { ny };
                sx = x; sy = y;
                cmd = if rel { b'l' } else { b'L' };
            }
            b'L' => {
                let (Some(nx), Some(ny)) = (t.num(), t.num()) else { break };
                let (tx, ty) = (if rel { x + nx } else { nx }, if rel { y + ny } else { ny });
                out.push(((x, y), (tx, ty))); x = tx; y = ty;
            }
            b'H' => {
                let Some(nx) = t.num() else { break };
                let tx = if rel { x + nx } else { nx };
                out.push(((x, y), (tx, y))); x = tx;
            }
            b'V' => {
                let Some(ny) = t.num() else { break };
                let ty = if rel { y + ny } else { ny };
                out.push(((x, y), (x, ty))); y = ty;
            }
            b'C' => {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x3), Some(y3)) = (t.num(), t.num(), t.num(), t.num(), t.num(), t.num()) else { break };
                let (p1, p2, p3) = if rel { ((x + x1, y + y1), (x + x2, y + y2), (x + x3, y + y3)) } else { ((x1, y1), (x2, y2), (x3, y3)) };
                let mut prev = (x, y);
                for i in 1..=10 {
                    let u = i as f32 / 10.0; let v = 1.0 - u;
                    let cur = (v*v*v*x + 3.0*v*v*u*p1.0 + 3.0*v*u*u*p2.0 + u*u*u*p3.0, v*v*v*y + 3.0*v*v*u*p1.1 + 3.0*v*u*u*p2.1 + u*u*u*p3.1);
                    out.push((prev, cur)); prev = cur;
                }
                x = p3.0; y = p3.1;
            }
            b'Q' => {
                let (Some(x1), Some(y1), Some(x2), Some(y2)) = (t.num(), t.num(), t.num(), t.num()) else { break };
                let (p1, p2) = if rel { ((x + x1, y + y1), (x + x2, y + y2)) } else { ((x1, y1), (x2, y2)) };
                let mut prev = (x, y);
                for i in 1..=8 {
                    let u = i as f32 / 8.0; let v = 1.0 - u;
                    let cur = (v*v*x + 2.0*v*u*p1.0 + u*u*p2.0, v*v*y + 2.0*v*u*p1.1 + u*u*p2.1);
                    out.push((prev, cur)); prev = cur;
                }
                x = p2.0; y = p2.1;
            }
            b'A' => {
                let (Some(rx), Some(ry), Some(rot), Some(la), Some(sw), Some(nx), Some(ny)) = (t.num(), t.num(), t.num(), t.flag(), t.flag(), t.num(), t.num()) else { break };
                let (tx, ty) = (if rel { x + nx } else { nx }, if rel { y + ny } else { ny });
                arc_segs(out, x, y, rx, ry, rot, la != 0.0, sw != 0.0, tx, ty);
                x = tx; y = ty;
            }
            b'Z' => { out.push(((x, y), (sx, sy))); x = sx; y = sy; cmd = 0; }
            _ => break,
        }
    }
}

pub fn segments(svg: &str) -> Vec<((f32, f32), (f32, f32))> {
    let mut out = vec![];
    for part in svg.split('<').skip(1) {
        let tag = part.split('>').next().unwrap_or("");
        if tag.starts_with("path ") {
            if let Some(d) = attr(tag, "d") { parse_path(d, &mut out); }
        } else if tag.starts_with("line ") {
            out.push(((attr_f(tag, "x1"), attr_f(tag, "y1")), (attr_f(tag, "x2"), attr_f(tag, "y2"))));
        } else if tag.starts_with("circle ") {
            let (cx, cy, r) = (attr_f(tag, "cx"), attr_f(tag, "cy"), attr_f(tag, "r"));
            let n = 24;
            for i in 0..n {
                let a0 = i as f32 * std::f32::consts::TAU / n as f32;
                let a1 = (i + 1) as f32 * std::f32::consts::TAU / n as f32;
                out.push(((cx + r * a0.cos(), cy + r * a0.sin()), (cx + r * a1.cos(), cy + r * a1.sin())));
            }
        } else if tag.starts_with("rect ") {
            let (x, y, w, h, rx) = (attr_f(tag, "x"), attr_f(tag, "y"), attr_f(tag, "width"), attr_f(tag, "height"), attr_f(tag, "rx").min(attr_f(tag, "width") * 0.5).min(attr_f(tag, "height") * 0.5));
            if rx > 0.1 {
                let d = format!("M{} {} H{} A{} {} 0 0 1 {} {} V{} A{} {} 0 0 1 {} {} H{} A{} {} 0 0 1 {} {} V{} A{} {} 0 0 1 {} {} Z",
                    x + rx, y, x + w - rx, rx, rx, x + w, y + rx, y + h - rx, rx, rx, x + w - rx, y + h, x + rx, rx, rx, x, y + h - rx, y + rx, rx, rx, x + rx, y);
                parse_path(&d, &mut out);
            } else {
                out.extend([((x, y), (x + w, y)), ((x + w, y), (x + w, y + h)), ((x + w, y + h), (x, y + h)), ((x, y + h), (x, y))]);
            }
        }
    }
    out
}

pub fn rasterize(svg: &str, sz: usize, fg: u32, bg: u32) -> Vec<u32> {
    let segs = segments(svg);
    let scale = sz as f32 / 24.0;
    let half_w = 1.15 * scale;
    let (fr, fg_c, fb) = ((fg & 0xff) as f32, ((fg >> 8) & 0xff) as f32, ((fg >> 16) & 0xff) as f32);
    let (br, bg_c, bb) = ((bg & 0xff) as f32, ((bg >> 8) & 0xff) as f32, ((bg >> 16) & 0xff) as f32);
    let mut px = vec![0u32; sz * sz];
    for py in 0..sz {
        for px_i in 0..sz {
            let (qx, qy) = (px_i as f32 + 0.5, py as f32 + 0.5);
            let mut min_d = 1e9f32;
            for &((x0, y0), (x1, y1)) in &segs {
                let (ax, ay, bx, by) = (x0 * scale, y0 * scale, x1 * scale, y1 * scale);
                let (vx, vy) = (bx - ax, by - ay);
                let l2 = vx * vx + vy * vy;
                let t = if l2 < 1e-6 { 0.0 } else { (((qx - ax) * vx + (qy - ay) * vy) / l2).clamp(0.0, 1.0) };
                let (dx, dy) = (qx - (ax + t * vx), qy - (ay + t * vy));
                let d = (dx * dx + dy * dy).sqrt();
                if d < min_d { min_d = d; }
            }
            let a = (half_w + 0.65 - min_d).clamp(0.0, 1.0);
            let r = (br + (fr - br) * a).round() as u32;
            let g = (bg_c + (fg_c - bg_c) * a).round() as u32;
            let b = (bb + (fb - bb) * a).round() as u32;
            px[py * sz + px_i] = 0xff00_0000 | (r << 16) | (g << 8) | b;
        }
    }
    px
}

pub unsafe fn draw(dc: H, id: usize, cx: i32, cy: i32, sz: i32, fg: u32, bg: u32) {
    static CACHE: std::sync::OnceLock<Mutex<HashMap<(usize, i32, u32, u32), Vec<u32>>>> = std::sync::OnceLock::new();
    let sz = sz.clamp(10, 48);
    let key = (id, sz, fg, bg);
    let mut map = CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap();
    let px = map.entry(key).or_insert_with(|| rasterize(ICONS[id], sz as usize, fg, bg));
    let mem = CreateCompatibleDC(dc);
    let bmi = Bmi { size: 40, w: sz, h: -sz, planes: 1, bits: 32, comp: 0, image: 0, xp: 0, yp: 0, used: 0, imp: 0, mask: [0; 3] };
    let mut dst = 0usize;
    let bmp = CreateDIBSection(mem, &bmi, 0, &mut dst, 0, 0);
    if bmp != 0 && dst != 0 {
        std::ptr::copy_nonoverlapping(px.as_ptr(), dst as *mut u32, (sz * sz) as usize);
        let old = SelectObject(mem, bmp);
        BitBlt(dc, cx - sz / 2, cy - sz / 2, sz, sz, mem, 0, 0, 0x00cc_0020);
        SelectObject(mem, old);
    }
    if bmp != 0 { DeleteObject(bmp); }
    DeleteDC(mem);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_lucide_icons_parse_and_render() {
        for (i, svg) in ICONS.iter().enumerate() {
            let segs = segments(svg);
            assert!(!segs.is_empty(), "icon {i} produced no segments");
            let px = rasterize(svg, 20, 0xffe7db, 0x1c0f0a);
            let bg_rgb = 0xff00_0000 | (0x0a << 16) | (0x0f << 8) | 0x1c;
            assert!(px.iter().any(|&p| p != bg_rgb), "icon {i} rendered blank");
        }
    }
}
