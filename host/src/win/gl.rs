//! OpenGL ES on Windows: defaults to Google ANGLE over Vulkan (via libEGL.dll + libGLESv2.dll from next to tinydroid.exe,
//! Edge WebView2 / Edge / Chrome, or Android SDK), falling back cleanly to opengl32.dll (WGL) when ANGLE/Vulkan is unavailable
//! or when legacy OpenGL is chosen (Settings -> Use Vulkan (ANGLE) off, or TINYDROID_GL=wgl / desktop).
//! A game that fills the screen gets a window of its own inside of ours, where the card draws without us: nobody waits for the card, and
//! no pixel comes back from it. Drivers differ, so after a moment somebody looks whether that window really shows the picture (`Eye`).
//! If not, pictures go the long way again. TINYDROID_GL=direct: also for programs that only look like a card.
use super::api::*;
use tinydroid_core::gl::host::{Backend, Driver};
use std::ffi::{c_char, CStr};
use std::path::{Path, PathBuf};

#[link(name = "kernel32")]
extern "system" { fn FreeLibrary(m: H) -> i32; }
#[link(name = "advapi32")]
extern "system" { fn RegGetValueW(k: isize, sub: *const u16, v: *const u16, f: u32, t: *mut u32, d: *mut u16, n: *mut u32) -> i32; }

/// Pixel format: size, version, flags, kind, colour bits, then depth and stencil further on
#[repr(C)] struct Pfd { size: u16, ver: u16, flags: u32, kind: u8, colour: u8, rest: [u8; 6], alpha: u8, more: [u8; 6], depth: u8, stencil: u8, aux: u8, layer: u8, res: u8, masks: [u32; 3] }
type Make = unsafe extern "system" fn(H, usize, *const i32) -> usize;
pub struct Wgl { m: H, dc: H, get: unsafe extern "system" fn(*const u8) -> usize, cur: unsafe extern "system" fn(H, usize) -> i32, kill: unsafe extern "system" fn(usize) -> i32, make: Make, es: bool, /* pixel format */ k: i32, /* since when a picture is on its way into the window, and the one before */ since: [std::time::Instant; 2], swap: unsafe extern "system" fn(H) -> i32, set: unsafe extern "system" fn(H, i32, *const Pfd) -> i32 }
// it is as if it was not there: whoever clicks means the window below, and nobody paints it but the card
unsafe extern "system" fn still(w: H, m: u32, a: usize, b: isize) -> isize { match m { 0x84 => -1, 0x14 => 1, _ => DefWindowProcW(w, m, a, b) } }
/// The window inside of ours: itself, its drawing context, where it is, whether it is to be seen
struct Front { wnd: H, dc: H, at: [i32; 4], on: bool }
static mut FRONT: Front = Front { wnd: 0, dc: 0, at: [0; 4], on: false };
/// Somebody else draws again.
pub fn hide() { unsafe { let f = &mut *std::ptr::addr_of_mut!(FRONT); if f.on { ShowWindow(f.wnd, 0); f.on = false; } } }
/// Keep the direct OpenGL child window bounded to the current viewport rect so WS_CLIPCHILDREN never clips the side/bottom bars.
pub fn sync_rect(r: Rect) {
    unsafe {
        let f = &mut *std::ptr::addr_of_mut!(FRONT);
        if f.wnd == 0 { return; }
        let at = [r.l, r.t, (r.r - r.l).max(0), (r.b - r.t).max(0)];
        if f.at != at {
            SetWindowPos(f.wnd, 0, at[0], at[1], at[2], at[3], 0x14);
            f.at = at;
        }
    }
}
fn like() -> Pfd { Pfd { size: std::mem::size_of::<Pfd>() as u16, ver: 1, flags: 0x25, kind: 0, colour: 32, rest: [0; 6], alpha: 8, more: [0; 6], depth: 24, stencil: 8, aux: 0, layer: 0, res: 0, masks: [0; 3] } }
unsafe fn ensure_class() {
    let inst = GetModuleHandleW(std::ptr::null());
    let name = wide("Tinydroid OpenGL");
    // a drawing context of its own (CS_OWNDC): it keeps the pixel format for as long as the window is there
    RegisterClassExW(&WndClass { size: std::mem::size_of::<WndClass>() as u32, style: 0x20, f: still, cx: 0, wx: 0, inst, icon: 0, cursor: LoadCursorW(0, 32512), back: 0, menu: 0, name: name.as_ptr(), small: 0 });
}

fn gdi(n: &CStr) -> Result<usize, String> { match far("gdi32.dll", n) { 0 => Err(format!("gdi32.dll has no {n:?}")), p => Ok(p) } }
fn vsync_interval() -> i32 { if std::env::var("TINYDROID_VSYNC").as_deref() == Ok("0") { 0 } else { 1 } }

/// Open the requested host graphics backend (ANGLE Vulkan/D3D11 with automatic WGL fallback, or explicit WGL/Desktop).
pub fn open(backend: Backend) -> Result<Box<dyn Driver>, String> {
    match backend {
        Backend::Vulkan => match Angle::open(0x3450 /* EGL_PLATFORM_ANGLE_TYPE_VULKAN_ANGLE */) {
            Ok(d) => Ok(d),
            Err(e) => { eprintln!("gl: ANGLE Vulkan unavailable ({e}), falling back to OpenGL"); open_wgl(false) }
        },
        Backend::D3d11 => match Angle::open(0x3208 /* EGL_PLATFORM_ANGLE_TYPE_D3D11_ANGLE */) {
            Ok(d) => Ok(d),
            Err(e) => { eprintln!("gl: ANGLE D3D11 unavailable ({e}), falling back to OpenGL"); open_wgl(false) }
        },
        Backend::Wgl => open_wgl(false),
        Backend::Desktop => open_wgl(true),
    }
}

// ---- ANGLE (OpenGL ES over Vulkan / D3D11 via libEGL.dll + libGLESv2.dll) ----
fn parse_ver(s: &str) -> Option<Vec<u32>> {
    let mut v = vec![];
    for p in s.split('.') { v.push(p.parse::<u32>().ok()?); }
    (!v.is_empty()).then_some(v)
}
fn newest_version_dir(base: &Path) -> Option<PathBuf> {
    let mut best: Option<(Vec<u32>, PathBuf)> = None;
    for e in std::fs::read_dir(base).ok()?.flatten() {
        let p = e.path();
        if !p.is_dir() || !has_angle_dlls(&p) { continue; }
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else { continue };
        let Some(ver) = parse_ver(name) else { continue };
        if best.as_ref().map_or(true, |b| ver > b.0) { best = Some((ver, p)); }
    }
    best.map(|b| b.1)
}
fn has_angle_dlls(dir: &Path) -> bool { dir.join("libEGL.dll").is_file() && dir.join("libGLESv2.dll").is_file() }
fn reg_string(root: isize, sub: &str, v: &str) -> Option<String> {
    let mut b = vec![0u16; 1024];
    let mut n = 2048u32;
    if unsafe { RegGetValueW(root, wide(sub).as_ptr(), wide(v).as_ptr(), 2, std::ptr::null_mut(), b.as_mut_ptr(), &mut n) } != 0 { return None; }
    let s = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]);
    (!s.is_empty()).then_some(s)
}
fn find_angle_dirs() -> Vec<PathBuf> {
    let mut out = vec![];
    let mut push = |p: PathBuf| { if has_angle_dlls(&p) && !out.contains(&p) { out.push(p); } };
    if let Ok(d) = std::env::var("TINYDROID_ANGLE") {
        if !d.is_empty() { push(PathBuf::from(d)); return out; }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            push(dir.to_path_buf());
            push(dir.join("angle"));
        }
    }
    // WebView2 runtime (present on every Windows 10/11 via registry or default paths)
    const MACHINE: isize = 0x8000_0002u32 as i32 as isize;
    const USER: isize = 0x8000_0001u32 as i32 as isize;
    let wv_id = "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    for r in [MACHINE, USER] {
        for k in ["SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate", "SOFTWARE\\Microsoft\\EdgeUpdate"] {
            if let Some(d) = reg_string(r, &format!("{k}\\ClientState\\{wv_id}"), "EBWebView") { push(PathBuf::from(d)); }
            if let (Some(d), Some(v)) = (reg_string(r, &format!("{k}\\Clients\\{wv_id}"), "location"), reg_string(r, &format!("{k}\\Clients\\{wv_id}"), "pv")) {
                push(PathBuf::from(format!("{d}\\{v}")));
            }
        }
    }
    for base in [
        r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application",
        r"C:\Program Files\Microsoft\EdgeWebView\Application",
        r"C:\Program Files (x86)\Microsoft\Edge\Application",
        r"C:\Program Files\Microsoft\Edge\Application",
        r"C:\Program Files\Google\Chrome\Application",
        r"C:\Program Files (x86)\Google\Chrome\Application",
    ] {
        if let Some(p) = newest_version_dir(Path::new(base)) { push(p); }
    }
    if let Ok(sdk) = std::env::var("ANDROID_HOME").or_else(|_| std::env::var("ANDROID_SDK_ROOT")) {
        push(PathBuf::from(sdk).join("emulator").join("lib64").join("gles_angle"));
    }
    if let Ok(la) = std::env::var("LOCALAPPDATA") {
        push(PathBuf::from(la).join("Android").join("Sdk").join("emulator").join("lib64").join("gles_angle"));
    }
    out
}

pub struct Angle {
    _egl: H,
    gl: H,
    dpy: usize,
    cfg: usize,
    pb: usize,
    wsurf: usize,
    wsurf_wnd: H,
    get_proc: unsafe extern "system" fn(*const u8) -> usize,
    make_ctx: unsafe extern "system" fn(usize, usize, usize, *const i32) -> usize,
    kill_ctx: unsafe extern "system" fn(usize, usize) -> u32,
    make_cur: unsafe extern "system" fn(usize, usize, usize, usize) -> u32,
    mk_win: unsafe extern "system" fn(usize, usize, H, *const i32) -> usize,
    kill_surf: unsafe extern "system" fn(usize, usize) -> u32,
    swap: unsafe extern "system" fn(usize, usize) -> u32,
    interval: unsafe extern "system" fn(usize, i32) -> u32,
    since: [std::time::Instant; 2],
}
impl Angle {
    fn open(platform: i32) -> Result<Box<dyn Driver>, String> {
        let dirs = find_angle_dirs();
        if dirs.is_empty() { return Err("no libEGL.dll/libGLESv2.dll found".into()); }
        let mut last_err = String::from("no usable ANGLE display");
        for dir in dirs {
            match Self::open_in(&dir, platform) {
                Ok(a) => return Ok(Box::new(a)),
                Err(e) => last_err = format!("{}: {e}", dir.display()),
            }
        }
        Err(last_err)
    }
    fn open_in(dir: &Path, platform: i32) -> Result<Self, String> {
        unsafe {
            ensure_class();
            let egl_path = dir.join("libEGL.dll");
            let gl_path = dir.join("libGLESv2.dll");
            // LOAD_WITH_ALTERED_SEARCH_PATH (8) resolves sibling DLLs in the ANGLE folder without mutating global search order
            let egl = LoadLibraryExW(wide(&egl_path.to_string_lossy()).as_ptr(), 0, 8);
            if egl == 0 { return Err(format!("LoadLibraryExW libEGL.dll failed ({})", GetLastError())); }
            let gl = LoadLibraryExW(wide(&gl_path.to_string_lossy()).as_ptr(), 0, 8);
            if gl == 0 { FreeLibrary(egl); return Err(format!("LoadLibraryExW libGLESv2.dll failed ({})", GetLastError())); }
            macro_rules! ef { ($n:literal) => { { let p = GetProcAddress(egl, $n.as_ptr() as *const u8); if p == 0 { FreeLibrary(gl); FreeLibrary(egl); return Err(format!("libEGL.dll has no {:?}", $n)); } std::mem::transmute(p) } } }
            let get_proc: unsafe extern "system" fn(*const u8) -> usize = ef!(c"eglGetProcAddress");
            let init: unsafe extern "system" fn(usize, *mut i32, *mut i32) -> u32 = ef!(c"eglInitialize");
            let choose: unsafe extern "system" fn(usize, *const i32, *mut usize, i32, *mut i32) -> u32 = ef!(c"eglChooseConfig");
            let make_ctx: unsafe extern "system" fn(usize, usize, usize, *const i32) -> usize = ef!(c"eglCreateContext");
            let kill_ctx: unsafe extern "system" fn(usize, usize) -> u32 = ef!(c"eglDestroyContext");
            let make_cur: unsafe extern "system" fn(usize, usize, usize, usize) -> u32 = ef!(c"eglMakeCurrent");
            let mk_pb: unsafe extern "system" fn(usize, usize, *const i32) -> usize = ef!(c"eglCreatePbufferSurface");
            let mk_win: unsafe extern "system" fn(usize, usize, H, *const i32) -> usize = ef!(c"eglCreateWindowSurface");
            let kill_surf: unsafe extern "system" fn(usize, usize) -> u32 = ef!(c"eglDestroySurface");
            let swap: unsafe extern "system" fn(usize, usize) -> u32 = ef!(c"eglSwapBuffers");
            let interval: unsafe extern "system" fn(usize, i32) -> u32 = ef!(c"eglSwapInterval");
            let term: unsafe extern "system" fn(usize) -> u32 = ef!(c"eglTerminate");
            let get_plat_p = get_proc(b"eglGetPlatformDisplayEXT\0".as_ptr());
            if get_plat_p == 0 { FreeLibrary(gl); FreeLibrary(egl); return Err("no eglGetPlatformDisplayEXT".into()); }
            let get_plat: unsafe extern "system" fn(u32, usize, *const i32) -> usize = std::mem::transmute(get_plat_p);
            let bind_p = GetProcAddress(egl, b"eglBindAPI\0".as_ptr());

            let inst = GetModuleHandleW(std::ptr::null());
            let name = wide("Tinydroid OpenGL");
            let wnd = CreateWindowExW(0, name.as_ptr(), name.as_ptr(), 0x8000_0000, 0, 0, 1, 1, 0, 0, inst, 0);
            let dc = GetDC(wnd);
            // Request hardware device on the chosen ANGLE platform (never silently fall back to SwiftShader)
            let attrs = [0x3203 /* TYPE */, platform, 0x3209 /* DEVICE_TYPE */, 0x320A /* HARDWARE */, 0x3038];
            let dpy = get_plat(0x3202 /* EGL_PLATFORM_ANGLE_ANGLE */, dc as usize, attrs.as_ptr());
            let (mut maj, mut min) = (0, 0);
            if dpy == 0 || init(dpy, &mut maj, &mut min) == 0 {
                if dpy != 0 { term(dpy); }
                FreeLibrary(gl); FreeLibrary(egl);
                return Err("eglInitialize failed for hardware ANGLE".into());
            }
            if bind_p != 0 { let bind: unsafe extern "system" fn(u32) -> u32 = std::mem::transmute(bind_p); bind(0x30a0); }
            let want = [0x3033, 5 /* WINDOW | PBUFFER */, 0x3040, 0x40 /* ES3 */, 0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3021, 8, 0x3038];
            let (mut cfg, mut n) = (0usize, 0i32);
            if choose(dpy, want.as_ptr(), &mut cfg, 1, &mut n) == 0 || n < 1 {
                term(dpy); FreeLibrary(gl); FreeLibrary(egl);
                return Err("no ES3 EGLConfig".into());
            }
            let pb = mk_pb(dpy, cfg, [0x3057, 1, 0x3056, 1, 0x3038].as_ptr());
            if pb == 0 {
                term(dpy); FreeLibrary(gl); FreeLibrary(egl);
                return Err("eglCreatePbufferSurface failed".into());
            }
            let a = Angle { _egl: egl, gl, dpy, cfg, pb, wsurf: 0, wsurf_wnd: 0, get_proc, make_ctx, kill_ctx, make_cur, mk_win, kill_surf, swap, interval, since: [std::time::Instant::now(); 2] };
            let probe = a.create_raw(0);
            if probe == 0 || make_cur(dpy, pb, pb, probe) == 0 {
                if probe != 0 { kill_ctx(dpy, probe); }
                kill_surf(dpy, pb); term(dpy); FreeLibrary(gl); FreeLibrary(egl);
                return Err("cannot create ES3 ANGLE context".into());
            }
            let gl_str_p = GetProcAddress(gl, b"glGetString\0".as_ptr());
            let mut soft = false;
            if gl_str_p != 0 {
                let gl_str: unsafe extern "system" fn(u32) -> *const c_char = std::mem::transmute(gl_str_p);
                let p = gl_str(0x1f01);
                if !p.is_null() {
                    let r = CStr::from_ptr(p).to_string_lossy();
                    soft = r.contains("SwiftShader") || r.contains("llvmpipe") || r.contains("Basic Render");
                }
            }
            make_cur(dpy, 0, 0, 0);
            kill_ctx(dpy, probe);
            if soft {
                kill_surf(dpy, pb); term(dpy); FreeLibrary(gl); FreeLibrary(egl);
                return Err("ANGLE resolved only a software renderer".into());
            }
            Ok(a)
        }
    }
    fn create_raw(&self, share: usize) -> usize {
        for a in [[0x3098, 3, 0x30fb, 2, 0x3038], [0x3098, 3, 0x30fb, 1, 0x3038], [0x3098, 3, 0x30fb, 0, 0x3038]] {
            let c = unsafe { (self.make_ctx)(self.dpy, self.cfg, share, a.as_ptr()) };
            if c != 0 { return c; }
        }
        0
    }
}
impl Driver for Angle {
    fn create(&mut self, share: u64) -> u64 { self.create_raw(share as usize) as u64 }
    fn destroy(&mut self, c: u64) { if c != 0 { unsafe { (self.kill_ctx)(self.dpy, c as usize); } } }
    fn current(&mut self, c: u64) -> bool {
        let s = if c == 0 { 0 } else { self.pb };
        unsafe { (self.make_cur)(self.dpy, s, s, c as usize) != 0 }
    }
    fn address(&mut self, n: &CStr) -> usize {
        unsafe {
            let p = GetProcAddress(self.gl, n.as_ptr() as *const u8);
            if p != 0 { p } else { (self.get_proc)(n.as_ptr() as *const u8) }
        }
    }
    fn es(&self) -> bool { true }
    fn begin(&mut self) { self.since = [std::time::Instant::now(), self.since[0]]; }
    fn window(&mut self, c: u64) -> Option<(i32, i32)> {
        if !tinydroid_core::gl::host::direct() { return None; }
        let (up, r) = super::window::place()?;
        let at = [r.l, r.t, r.r - r.l, r.b - r.t];
        unsafe {
            let f = &mut *std::ptr::addr_of_mut!(FRONT);
            if f.wnd == 0 {
                // a child that cannot be clicked on, so that clicks and fingers go to the window it is in
                f.wnd = CreateWindowExW(4, wide("Tinydroid OpenGL").as_ptr(), std::ptr::null(), 0x4c00_0000, at[0], at[1], at[2], at[3], up, 0, GetModuleHandleW(std::ptr::null()), 0);
                if f.wnd == 0 { return None; }
                f.dc = GetDC(f.wnd);
                f.at = at;
            }
            if f.at != at { SetWindowPos(f.wnd, 0, at[0], at[1], at[2], at[3], 0x14); f.at = at; }
            let new_surf = self.wsurf == 0 || self.wsurf_wnd != f.wnd;
            if new_surf {
                if self.wsurf != 0 { (self.kill_surf)(self.dpy, self.wsurf); self.wsurf = 0; }
                self.wsurf = (self.mk_win)(self.dpy, self.cfg, f.wnd, std::ptr::null());
                if self.wsurf == 0 { return None; }
                self.wsurf_wnd = f.wnd;
            }
            if (self.make_cur)(self.dpy, self.wsurf, self.wsurf, c as usize) == 0 { return None; }
            if new_surf { (self.interval)(self.dpy, vsync_interval()); }
        }
        Some((at[2], at[3]))
    }
    fn show(&mut self, look: &dyn Fn(i32, i32) -> u32) -> bool {
        unsafe {
            let f = &mut *std::ptr::addr_of_mut!(FRONT);
            let e = &mut *std::ptr::addr_of_mut!(EYE);
            let t = self.since[0].elapsed();
            let want = e.due(f.at, look);
            let vsync = vsync_interval() != 0;
            let s = std::time::Instant::now();
            (self.swap)(self.dpy, self.wsurf);
            let long = if vsync { false } else { (t + s.elapsed()) * 4 >= self.since[0] - self.since[1] };
            if !f.on { ShowWindow(f.wnd, 8); f.on = true; }
            super::window::drew();
            if let Some(want) = want { e.see(f, want); }
            long
        }
    }
    fn note(&mut self) -> Option<&'static str> { unsafe { (*std::ptr::addr_of_mut!(EYE)).say.take() } }
}

/// `big`: not OpenGL ES even if there is some, to try out how it goes without
fn open_wgl(big: bool) -> Result<Box<dyn Driver>, String> {
    unsafe {
        let m = LoadLibraryExW(wide("opengl32.dll").as_ptr(), 0, 0x800);
        if m == 0 { return Err("no opengl32.dll here".into()); }
        macro_rules! f { ($n:literal) => { { let p = GetProcAddress(m, $n.as_ptr() as *const u8); if p == 0 { return Err(format!("opengl32.dll has no {:?}", $n)); } std::mem::transmute(p) } } }
        let first: unsafe extern "system" fn(H) -> usize = f!(c"wglCreateContext");
        let mut w = Wgl { m, dc: 0, get: f!(c"wglGetProcAddress"), cur: f!(c"wglMakeCurrent"), kill: f!(c"wglDeleteContext"), make: none, es: !big, k: 0, since: [std::time::Instant::now(); 2], swap: std::mem::transmute(gdi(c"SwapBuffers")?), set: std::mem::transmute(gdi(c"SetPixelFormat")?) };
        let inst = GetModuleHandleW(std::ptr::null());
        let name = wide("Tinydroid OpenGL");
        ensure_class();
        let wnd = CreateWindowExW(0, name.as_ptr(), name.as_ptr(), 0x8000_0000, 0, 0, 1, 1, 0, 0, inst, 0);
        w.dc = GetDC(wnd);
        if w.dc == 0 { return Err("no window for OpenGL".into()); }
        let choose: unsafe extern "system" fn(H, *const Pfd) -> i32 = std::mem::transmute(gdi(c"ChoosePixelFormat")?);
        // into a window, through OpenGL, two buffers; 32 bits, 24 of depth, 8 of stencil
        let p = like();
        w.k = choose(w.dc, &p);
        if w.k == 0 || (w.set)(w.dc, w.k, &p) == 0 { return Err(format!("no pixel format for OpenGL (error {})", GetLastError())); }
        // functions for better contexts can only be asked for within a simple one
        let c = first(w.dc);
        if c == 0 || (w.cur)(w.dc, c) == 0 { return Err(format!("no driver for OpenGL (error {})", GetLastError())); }
        let make = w.address(c"wglCreateContextAttribsARB");
        let ext = w.address(c"wglGetExtensionsStringARB");
        let l = if ext == 0 { String::new() } else { let ext: unsafe extern "system" fn(H) -> *const c_char = std::mem::transmute(ext); let p = ext(w.dc); if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() } };
        (w.cur)(0, 0);
        (w.kill)(c);
        if make == 0 { return Err("the driver is too old for OpenGL ES 3 (without WGL_ARB_create_context)".into()); }
        w.make = std::mem::transmute::<usize, Make>(make);
        w.es = !big && l.contains("WGL_EXT_create_context_es");
        if w.es { let c = w.create(0); if c == 0 { w.es = false; } else { w.destroy(c); } }
        Ok(Box::new(w))
    }
}
unsafe extern "system" fn none(_: H, _: usize, _: *const i32) -> usize { 0 }
impl Driver for Wgl {
    fn create(&mut self, share: u64) -> u64 {
        // the newest first: version, then the kind (4: OpenGL ES, 2: the big one with everything that is old)
        let l: &[[i32; 7]] = if self.es { &[[0x2091, 3, 0x2092, 2, 0x9126, 4, 0], [0x2091, 3, 0x2092, 1, 0x9126, 4, 0], [0x2091, 3, 0x2092, 0, 0x9126, 4, 0]] } else { &[[0x2091, 4, 0x2092, 6, 0x9126, 2, 0], [0x2091, 4, 0x2092, 5, 0x9126, 2, 0], [0x2091, 4, 0x2092, 3, 0x9126, 2, 0], [0; 7]] };
        l.iter().map(|a| unsafe { (self.make)(self.dc, share as usize, a.as_ptr()) }).find(|c| *c != 0).unwrap_or(0) as u64
    }
    fn destroy(&mut self, c: u64) { unsafe { (self.kill)(c as usize); } }
    fn current(&mut self, c: u64) -> bool { unsafe { (self.cur)(if c == 0 { 0 } else { self.dc }, c as usize) != 0 } }
    // the driver knows what came after 1.1, the library what was there before; small numbers mean no
    fn address(&mut self, n: &CStr) -> usize { unsafe { let p = (self.get)(n.as_ptr() as *const u8); if p > 3 && p != usize::MAX { p } else { GetProcAddress(self.m, n.as_ptr() as *const u8) } } }
    fn es(&self) -> bool { self.es }
    fn begin(&mut self) { self.since = [std::time::Instant::now(), self.since[0]]; }
    fn window(&mut self, c: u64) -> Option<(i32, i32)> {
        if !tinydroid_core::gl::host::direct() { return None; }
        let (up, r) = super::window::place()?;
        let at = [r.l, r.t, r.r - r.l, r.b - r.t];
        unsafe {
            let f = &mut *std::ptr::addr_of_mut!(FRONT);
            let new = f.wnd == 0;
            if new {
                // a child that cannot be clicked on, so that clicks and fingers go to the window it is in
                f.wnd = CreateWindowExW(4, wide("Tinydroid OpenGL").as_ptr(), std::ptr::null(), 0x4c00_0000, at[0], at[1], at[2], at[3], up, 0, GetModuleHandleW(std::ptr::null()), 0);
                if f.wnd == 0 { return None; }
                f.dc = GetDC(f.wnd);
                f.at = at;
                if (self.set)(f.dc, self.k, &like()) == 0 { return None; }
            }
            if f.at != at { SetWindowPos(f.wnd, 0, at[0], at[1], at[2], at[3], 0x14); f.at = at; }
            if (self.cur)(f.dc, c as usize) == 0 { return None; }
            // avoid screen tearing on high-Hz monitors; override with TINYDROID_VSYNC=0
            if new { let p = self.address(c"wglSwapIntervalEXT"); if p != 0 { let p: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(p); p(vsync_interval()); } }
        }
        Some((at[2], at[3]))
    }
    fn show(&mut self, look: &dyn Fn(i32, i32) -> u32) -> bool {
        unsafe {
            let f = &mut *std::ptr::addr_of_mut!(FRONT);
            let e = &mut *std::ptr::addr_of_mut!(EYE);
            let t = self.since[0].elapsed();
            let want = e.due(f.at, look);
            let vsync = vsync_interval() != 0;
            let s = std::time::Instant::now();
            (self.swap)(f.dc);
            let long = if vsync { false } else { (t + s.elapsed()) * 4 >= self.since[0] - self.since[1] };
            if !f.on { ShowWindow(f.wnd, 8); f.on = true; }
            super::window::drew();
            if let Some(want) = want { e.see(f, want); }
            long
        }
    }
    fn note(&mut self) -> Option<&'static str> { unsafe { (*std::ptr::addr_of_mut!(EYE)).say.take() } }
}
/// Does the window show what was drawn into it? Looked at now and then, until it is clear.
struct Eye { n: u32, done: bool, bad: u32, say: Option<&'static str> }
static mut EYE: Eye = Eye { n: 0, done: false, bad: 0, say: None };
const EYES: i32 = 5;
impl Eye {
    /// The colours that a few places of the picture have, if it is time to look
    fn due(&mut self, at: [i32; 4], look: &dyn Fn(i32, i32) -> u32) -> Option<Vec<u32>> {
        self.n += 1;
        if self.done || self.n % 40 != 0 { return None; }
        let v: Vec<u32> = (0..EYES * EYES).map(|k| look((k % EYES * 2 + 1) * at[2] / (EYES * 2), (k / EYES * 2 + 1) * at[3] / (EYES * 2))).collect();
        // a picture with one colour says nothing
        let mut u = v.clone();
        u.sort();
        u.dedup();
        if u.len() < 5 { None } else { Some(v) }
    }
    unsafe fn see(&mut self, f: &Front, want: Vec<u32>) {
        // until the desktop has it
        let p = far("dwmapi.dll", c"DwmFlush");
        if p != 0 { let p: unsafe extern "system" fn() -> i32 = std::mem::transmute(p); p(); p(); }
        let (Ok(get), Ok(under)) = (gdi(c"GetPixel"), match far("user32.dll", c"WindowFromPoint") { 0 => Err(()), p => Ok(p) }) else { self.done = true; return };
        let get: unsafe extern "system" fn(H, i32, i32) -> u32 = std::mem::transmute(get);
        let under: unsafe extern "system" fn(u64) -> H = std::mem::transmute(under);
        let mut o = Point { x: 0, y: 0 };
        ClientToScreen(f.wnd, &mut o);
        let dc = GetDC(0);
        let (mut like, mut unlike, mut seen) = (0, 0, vec![]);
        let top = super::window::handle();
        for (k, w) in want.iter().enumerate() {
            let k = k as i32;
            let (x, y) = (o.x + (k % EYES * 2 + 1) * f.at[2] / (EYES * 2), o.y + (k / EYES * 2 + 1) * f.at[3] / (EYES * 2));
            // another window may lie above ours there
            if under((x as u32 as u64) | (y as u32 as u64) << 32) != top { continue; }
            let c = get(dc, x, y);
            if c == u32::MAX { continue; }
            seen.push(c);
            // colours may be a little different: the desktop has its own idea of them
            let far = (0..3).map(|b| ((c >> (b * 8) & 255) as i32 - (w >> (b * 8) & 255) as i32).abs()).max().unwrap();
            if far < 40 { like += 1; } else { unlike += 1; }
        }
        ReleaseDC(0, dc);
        if like + unlike < 8 { return; }
        if like > unlike { self.done = true; self.say = Some("the picture of the graphics card goes straight into the window"); return; }
        // the next picture may have been there already: what counts is a window that has the same colour everywhere
        seen.sort();
        seen.dedup();
        if seen.len() > 2 { self.bad = 0; if self.n > 2000 { self.done = true; } return; }
        self.bad += 1;
        if self.bad > 2 { self.done = true; tinydroid_core::gl::host::alone(false); hide(); self.say = Some("the window for the graphics card stays empty: its pictures go the long way"); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tinydroid_core::gl::host::{parse_backend, select_backend, Backend};

    #[test]
    fn angle_version_order_property() {
        let mut s = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; s };
        for _ in 0..256 {
            let a = [next() as u32 % 200, next() as u32 % 20, next() as u32 % 5000, next() as u32 % 200];
            let b = [next() as u32 % 200, next() as u32 % 20, next() as u32 % 5000, next() as u32 % 200];
            let sa = format!("{}.{}.{}.{}", a[0], a[1], a[2], a[3]);
            let sb = format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3]);
            assert_eq!(parse_ver(&sa).unwrap().cmp(&parse_ver(&sb).unwrap()), a.cmp(&b));
        }
        assert!(parse_ver("143.0.3650.96") > parse_ver("99.9.9999.99"));
        assert_eq!(parse_ver("SetupMetrics"), None);
        assert_eq!(parse_ver(""), None);
    }

    #[test]
    fn backend_selection_property() {
        for pref in [true, false] {
            let expected_default = if pref { Backend::Vulkan } else { Backend::Wgl };
            assert_eq!(select_backend(parse_backend(""), pref), expected_default);
            assert_eq!(select_backend(parse_backend("gpu,direct,errors"), pref), expected_default);
            for (tok, want) in [
                ("vulkan", Backend::Vulkan),
                ("angle", Backend::Vulkan),
                ("angle-vk", Backend::Vulkan),
                ("d3d11", Backend::D3d11),
                ("angle-d3d11", Backend::D3d11),
                ("wgl", Backend::Wgl),
                ("opengl", Backend::Wgl),
                ("desktop", Backend::Desktop),
            ] {
                assert_eq!(select_backend(parse_backend(tok), pref), want);
                assert_eq!(select_backend(parse_backend(&format!("gpu,{tok},direct")), pref), want);
            }
        }
    }

    #[test]
    fn angle_vulkan_live_context_and_readback() {
        if find_angle_dirs().is_empty() { return; }
        let Ok(mut drv) = Angle::open(0x3450) else { return; };
        assert!(drv.es());
        let c1 = drv.create(0);
        assert_ne!(c1, 0, "primary ANGLE Vulkan context must create");
        let c2 = drv.create(c1);
        assert_ne!(c2, 0, "shared ANGLE Vulkan context must create");
        assert!(drv.current(c1));
        unsafe {
            let gl_str: unsafe extern "system" fn(u32) -> *const c_char = std::mem::transmute(drv.address(c"glGetString"));
            let ren = CStr::from_ptr(gl_str(0x1f01)).to_string_lossy();
            assert!(ren.contains("Vulkan"), "expected Vulkan ANGLE renderer, got {ren}");
            assert!(!ren.contains("SwiftShader"), "hardware ANGLE must not resolve SwiftShader: {ren}");
            let gen_fb: unsafe extern "system" fn(i32, *mut u32) = std::mem::transmute(drv.address(c"glGenFramebuffers"));
            let bind_fb: unsafe extern "system" fn(u32, u32) = std::mem::transmute(drv.address(c"glBindFramebuffer"));
            let gen_rb: unsafe extern "system" fn(i32, *mut u32) = std::mem::transmute(drv.address(c"glGenRenderbuffers"));
            let bind_rb: unsafe extern "system" fn(u32, u32) = std::mem::transmute(drv.address(c"glBindRenderbuffer"));
            let rb_store: unsafe extern "system" fn(u32, u32, i32, i32) = std::mem::transmute(drv.address(c"glRenderbufferStorage"));
            let fb_rb: unsafe extern "system" fn(u32, u32, u32, u32) = std::mem::transmute(drv.address(c"glFramebufferRenderbuffer"));
            let clear_c: unsafe extern "system" fn(f32, f32, f32, f32) = std::mem::transmute(drv.address(c"glClearColor"));
            let clear: unsafe extern "system" fn(u32) = std::mem::transmute(drv.address(c"glClear"));
            let read_px: unsafe extern "system" fn(i32, i32, i32, i32, u32, u32, *mut u8) = std::mem::transmute(drv.address(c"glReadPixels"));
            let (mut fb, mut rb) = (0, 0);
            gen_fb(1, &mut fb); bind_fb(0x8d40, fb);
            gen_rb(1, &mut rb); bind_rb(0x8d41, rb);
            rb_store(0x8d41, 0x8058, 16, 16);
            fb_rb(0x8d40, 0x8ce0, 0x8d41, rb);
            clear_c(0.25, 0.5, 0.75, 1.0);
            clear(0x4000);
            let mut px = [0u8; 4];
            read_px(4, 4, 1, 1, 0x1908, 0x1401, px.as_mut_ptr());
            assert!((px[0] as i32 - 64).abs() <= 1 && (px[1] as i32 - 128).abs() <= 1 && (px[2] as i32 - 191).abs() <= 1 && px[3] == 255, "unexpected pixel {px:?}");
        }
        assert!(drv.current(0));
        drv.destroy(c2);
        drv.destroy(c1);
    }
}
