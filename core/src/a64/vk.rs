//! Native Android Vulkan (`libvulkan.so`) ARM64-to-host passthrough bridge.
//!
//! Because Tinydroid runs ARM64 guest code in the host's 64-bit address space and Vulkan's C ABI
//! uses only fixed-width scalar types and 64-bit handles/pointers, structs and handles share the
//! exact same layout across ARM64 Android (LP64) and x86_64 Windows/Linux. This bridge translates:
//! - ARM64 AAPCS64 register/stack arguments -> host calling convention (`f32` masks + 16 args),
//! - `VkAllocationCallbacks*` -> `NULL` (preventing host execution of guest ARM64 callbacks),
//! - `VK_KHR_android_surface` <-> host WSI surface (`VK_KHR_win32_surface`),
//! - Discrete GPU priority in `vkEnumeratePhysicalDevices` (preferring dGPU over iGPU on laptops),
//! - `vkGetInstanceProcAddr` / `vkGetDeviceProcAddr` -> dynamically allocated ARM64 `hlt` stubs.
use super::hle::*;
use super::proc::*;
use crate::vm::*;
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::sync::{Mutex, OnceLock};

/// HLE ID range for Vulkan symbols (`15000..NAMED`).
pub const FIRST: u16 = 15000;
const LIMIT: usize = (NAMED - FIRST) as usize;

/// Platform host Vulkan loader and window-surface provider.
pub trait Driver {
    /// Host `vkGetInstanceProcAddr(instance, name)` (`instance == 0` for global loader procs).
    fn instance_proc(&mut self, instance: u64, name: &CStr) -> usize;
    /// Host `vkGetDeviceProcAddr(device, name)`.
    fn device_proc(&mut self, device: u64, name: &CStr) -> usize;
    /// Host WSI instance extension name that backs `VK_KHR_android_surface` (e.g. `"VK_KHR_win32_surface"`).
    fn surface_ext(&self) -> &'static str;
    /// Create a host `VkSurfaceKHR` bound to Tinydroid's direct child window.
    fn create_surface(&mut self, instance: u64, width: i32, height: i32) -> (i32, u64);
    /// Destroy a host `VkSurfaceKHR` created via `create_surface`.
    fn destroy_surface(&mut self, instance: u64, surface: u64);
    /// Sync the child window rect with Tinydroid's main window. Returns `(resized, Some((w, h)))`.
    fn sync_window(&mut self) -> (bool, Option<(i32, i32)>);
    /// Notify the host window that a frame was presented via `vkQueuePresentKHR`.
    fn presented(&mut self);
}

struct NameTable {
    list: Vec<&'static str>,
    map: HashMap<&'static str, u16>,
}

fn names() -> &'static Mutex<NameTable> {
    static T: OnceLock<Mutex<NameTable>> = OnceLock::new();
    T.get_or_init(|| Mutex::new(NameTable { list: vec![], map: HashMap::new() }))
}

/// Assign or look up an HLE ID in `FIRST..NAMED` for a Vulkan symbol name.
pub fn id(n: &str) -> Option<u16> {
    if !n.starts_with("vk") { return None; }
    let mut t = names().lock().unwrap();
    if let Some(&k) = t.map.get(n) { return Some(k); }
    if t.list.len() >= LIMIT { return None; }
    let leaked: &'static str = Box::leak(n.to_string().into_boxed_str());
    let k = FIRST + t.list.len() as u16;
    t.list.push(leaked);
    t.map.insert(leaked, k);
    Some(k)
}

/// Reverse-lookup a Vulkan symbol name from its HLE ID (for logs/profiler).
pub fn name(n: u16) -> &'static str {
    let idx = n.wrapping_sub(FIRST) as usize;
    names().lock().unwrap().list.get(idx).copied().unwrap_or("vk?")
}

/// Argument index of `const VkAllocationCallbacks* pAllocator` for Vulkan functions that accept one.
/// Passing guest ARM64 callback pointers into the host Vulkan ICD would crash, so we zero this slot.
pub fn allocator_arg_index(n: &str) -> Option<usize> {
    match n {
        "vkCreateInstance" | "vkDestroyInstance" | "vkDestroyDevice" => Some(1),
        "vkCreateGraphicsPipelines" | "vkCreateComputePipelines" | "vkCreateRayTracingPipelinesKHR" => Some(4),
        "vkCreateSharedSwapchainsKHR" => Some(3),
        "vkAllocateMemory" | "vkFreeMemory" => Some(2),
        _ if n.starts_with("vkCreate") || n.starts_with("vkDestroy") => Some(2),
        _ => None,
    }
}

/// Bitmask of by-value `f32` register arguments for Vulkan functions.
pub fn float_mask(n: &str) -> u16 {
    match n {
        "vkCmdSetLineWidth" => 2,    // (cmd, f32)
        "vkCmdSetDepthBounds" => 6,  // (cmd, f32, f32)
        "vkCmdSetDepthBias" => 14,   // (cmd, f32, f32, f32)
        _ => 0,
    }
}

/// Per-process Vulkan passthrough state.
#[derive(Default)]
pub struct Vk {
    drv: Option<Box<dyn Driver>>,
    failed: bool,
    /// Host function pointer cache indexed by `k - FIRST`.
    procs: Vec<usize>,
    /// Guest executable stub addresses indexed by HLE ID `k`.
    stubs: HashMap<u16, u64>,
    page: (u64, u64),
    instance: u64,
    device: u64,
    /// Surfaces created through `vkCreateAndroidSurfaceKHR`.
    surfaces: HashMap<u64, u64>,
}

fn enabled() -> bool {
    if std::env::var("TINYDROID_VK").as_deref() == Ok("0") { return false; }
    if std::env::var("TINYDROID_VK").as_deref() == Ok("1") { return true; }
    matches!(crate::gl::host::backend(), crate::gl::host::Backend::Vulkan | crate::gl::host::Backend::D3d11)
}

fn ensure_drv(vm: &mut Vm) -> Option<&'static mut dyn Driver> {
    if !enabled() { return None; }
    let vk = &mut vm.proc().vk;
    if vk.drv.is_none() && !vk.failed {
        match vm.host.vk() {
            Ok(d) => {
                vm.log(5, "vk", "native Android Vulkan passthrough enabled");
                vm.proc().vk.drv = Some(d);
            }
            Err(e) => {
                vm.log(5, "vk", &format!("native Vulkan unavailable: {e}"));
                vm.proc().vk.failed = true;
                return None;
            }
        }
    }
    vm.proc().vk.drv.as_deref_mut().map(|d| unsafe { &mut *(d as *mut dyn Driver) })
}

fn stub_for(vm: &mut Vm, k: u16) -> u64 {
    if let Some(&p) = vm.proc().vk.stubs.get(&k) { return p; }
    if vm.proc().vk.page.0 == vm.proc().vk.page.1 {
        let p = mmap(vm, 0, 4096, 3, 0x22, -1, 0).unwrap_or(0);
        if p == 0 { return 0; }
        vm.proc().vk.page = (p, p + 4096);
    }
    let p = vm.proc().vk.page.0;
    vm.proc().vk.page.0 += 8;
    w32(p, hlt(k));
    w32(p + 4, 0xd65f_03c0);
    vm.proc().vk.stubs.insert(k, p);
    p
}

fn set_proc(vm: &mut Vm, k: u16, host_ptr: usize) {
    let idx = (k - FIRST) as usize;
    let procs = &mut vm.proc().vk.procs;
    if procs.len() <= idx { procs.resize(idx + 1, 0); }
    procs[idx] = host_ptr;
}

fn get_proc(vm: &mut Vm, k: u16, sym: &str) -> usize {
    let idx = (k - FIRST) as usize;
    if let Some(&p) = vm.proc().vk.procs.get(idx) {
        if p != 0 { return p; }
    }
    let inst = vm.proc().vk.instance;
    let dev = vm.proc().vk.device;
    let Some(drv) = ensure_drv(vm) else { return 0 };
    let Ok(cs) = CString::new(sym) else { return 0 };
    let mut p = 0usize;
    if dev != 0 { p = drv.device_proc(dev, &cs); }
    if p == 0 && inst != 0 { p = drv.instance_proc(inst, &cs); }
    if p == 0 { p = drv.instance_proc(0, &cs); }
    if p != 0 { set_proc(vm, k, p); }
    p
}

#[derive(Default, Clone, Copy)]
struct Args {
    i: [u64; 16],
    f: [f32; 8],
}

#[cfg(windows)]
trait Slot { fn of(v: u64) -> Self; }
#[cfg(windows)]
impl Slot for u64 { fn of(v: u64) -> u64 { v } }
#[cfg(windows)]
impl Slot for f32 { fn of(v: u64) -> f32 { f32::from_bits(v as u32) } }

#[cfg(windows)]
unsafe fn raw_vk(ptr: usize, fl: u16, a: &Args) -> u64 {
    let mut v = a.i;
    if fl != 0 {
        let (mut i, mut f) = (0, 0);
        for (k, slot) in v.iter_mut().enumerate() {
            if (fl >> k) & 1 != 0 { *slot = a.f[f].to_bits() as u64; f += 1; }
            else { *slot = a.i[i]; i += 1; }
        }
    }
    macro_rules! go { ($a:ty, $b:ty, $c:ty, $d:ty) => {
        std::mem::transmute::<usize, unsafe extern "system" fn($a, $b, $c, $d, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64) -> u64>(ptr)(
            <$a as Slot>::of(v[0]), <$b as Slot>::of(v[1]), <$c as Slot>::of(v[2]), <$d as Slot>::of(v[3]),
            v[4], v[5], v[6], v[7], v[8], v[9], v[10], v[11], v[12], v[13], v[14], v[15]
        )
    } }
    match fl & 15 {
        0 => go!(u64, u64, u64, u64),
        2 => go!(u64, f32, u64, u64),
        6 => go!(u64, f32, f32, u64),
        14 => go!(u64, f32, f32, f32),
        _ => go!(u64, u64, u64, u64),
    }
}

#[cfg(not(windows))]
unsafe fn raw_vk(ptr: usize, _fl: u16, a: &Args) -> u64 {
    let (i, f) = (&a.i, &a.f);
    std::mem::transmute::<usize, unsafe extern "C" fn(u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, f32, f32, f32, f32, f32, f32, f32, f32) -> u64>(ptr)(
        i[0], i[1], i[2], i[3], i[4], i[5], i[6], i[7], i[8], i[9], i[10], i[11], i[12], i[13], i[14], i[15],
        f[0], f[1], f[2], f[3], f[4], f[5], f[6], f[7],
    )
}

/// Priority rank for `VkPhysicalDeviceType` so discrete GPUs always come before integrated GPUs.
pub fn device_type_rank(dev_type: u32) -> u8 {
    match dev_type {
        2 => 0, // VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU
        1 => 1, // VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU
        3 => 2, // VK_PHYSICAL_DEVICE_TYPE_VIRTUAL_GPU
        4 => 3, // VK_PHYSICAL_DEVICE_TYPE_CPU
        _ => 4, // VK_PHYSICAL_DEVICE_TYPE_OTHER
    }
}

/// Rewrite `VK_KHR_android_surface` <-> host WSI surface extension name.
pub fn translate_instance_ext<'a>(ext: &'a str, host_surface_ext: &'a str) -> &'a str {
    if ext == "VK_KHR_android_surface" { host_surface_ext } else { ext }
}

/// Clamp Android-only swapchain compositeAlpha (`INHERIT_BIT_KHR`) to `OPAQUE_BIT_KHR` on desktop WSI.
pub fn sanitize_swapchain_composite_alpha(alpha: u32) -> u32 {
    if alpha == 0x8 || alpha == 0 { 0x1 } else { alpha }
}

/// Dispatch a guest ARM64 call into `libvulkan.so`.
pub fn call(vm: &mut Vm, c: &mut Ctx) -> NRes {
    let k = (unsafe { *((c.cpu.pc - 4) as usize as *const u32) } >> 5 & 0xffff) as u16;
    let sym = name(k);
    let mut a = Args::default();
    a.i[..8].copy_from_slice(&c.cpu.x[..8]);
    let sp = c.cpu.sp;
    for i in 0..8 { a.i[8 + i] = r64(sp + i as u64 * 8); }
    for i in 0..8 { a.f[i] = f32::from_bits(c.cpu.v[i][0] as u32); }

    // Special loader & WSI functions
    match sym {
        "vkGetInstanceProcAddr" => {
            let Some(drv) = ensure_drv(vm) else { return Ok(0) };
            let req = unsafe { cstr(a.i[1]) };
            if req.is_empty() { return Ok(0); }
            // Intercepted Android WSI entrypoints
            if req == "vkCreateAndroidSurfaceKHR" {
                let Some(id_k) = id(&req) else { return Ok(0) };
                return Ok(stub_for(vm, id_k));
            }
            // Don't expose host debug callbacks that expect x86_64 function pointers
            if req.starts_with("vkCreateDebug") || req.starts_with("vkDestroyDebug") { return Ok(0); }
            let Ok(cs) = CString::new(req.as_str()) else { return Ok(0) };
            let p = drv.instance_proc(a.i[0], &cs);
            if p == 0 { return Ok(0); }
            let Some(id_k) = id(&req) else { return Ok(0) };
            set_proc(vm, id_k, p);
            return Ok(stub_for(vm, id_k));
        }
        "vkGetDeviceProcAddr" => {
            let Some(drv) = ensure_drv(vm) else { return Ok(0) };
            let req = unsafe { cstr(a.i[1]) };
            if req.is_empty() { return Ok(0); }
            let Ok(cs) = CString::new(req.as_str()) else { return Ok(0) };
            let p = drv.device_proc(a.i[0], &cs);
            if p == 0 { return Ok(0); }
            let Some(id_k) = id(&req) else { return Ok(0) };
            set_proc(vm, id_k, p);
            return Ok(stub_for(vm, id_k));
        }
        "vkEnumerateInstanceExtensionProperties" => {
            let Some(drv) = ensure_drv(vm) else { return Ok((-3i32) as u32 as u64) };
            let host_ext = drv.surface_ext();
            let ptr = get_proc(vm, k, sym);
            if ptr == 0 { return Ok((-3i32) as u32 as u64); }
            let r = unsafe { raw_vk(ptr, 0, &a) };
            let code = r as i32;
            if (code == 0 || code == 5) && a.i[1] >= 4096 && a.i[2] >= 4096 {
                let count = r32(a.i[1]) as usize;
                for idx in 0..count {
                    let base = a.i[2] as usize + idx * 260;
                    let name_ptr = base as *mut u8;
                    let cur = unsafe { CStr::from_ptr(name_ptr as *const std::ffi::c_char) }.to_string_lossy();
                    if cur == host_ext {
                        let repl = b"VK_KHR_android_surface\0";
                        unsafe {
                            std::ptr::write_bytes(name_ptr, 0, 256);
                            std::ptr::copy_nonoverlapping(repl.as_ptr(), name_ptr, repl.len());
                            *((base + 256) as *mut u32) = 6;
                        }
                    }
                }
            }
            return Ok(r);
        }
        "vkCreateInstance" => {
            let Some(drv) = ensure_drv(vm) else { return Ok((-3i32) as u32 as u64) };
            let host_ext = drv.surface_ext();
            let ptr = get_proc(vm, k, sym);
            if ptr == 0 { return Ok((-3i32) as u32 as u64); }
            if a.i[0] < 4096 { return Ok((-3i32) as u32 as u64); }
            // Copy VkInstanceCreateInfo (64 bytes), strip Android layers, translate VK_KHR_android_surface
            let mut ci = [0u8; 64];
            unsafe { std::ptr::copy_nonoverlapping(a.i[0] as usize as *const u8, ci.as_mut_ptr(), 64); }
            // enabledLayerCount = 0, ppEnabledLayerNames = NULL
            ci[32..36].copy_from_slice(&0u32.to_ne_bytes());
            ci[40..48].copy_from_slice(&0u64.to_ne_bytes());
            let ext_count = u32::from_ne_bytes(ci[48..52].try_into().unwrap()) as usize;
            let ext_arr = u64::from_ne_bytes(ci[56..64].try_into().unwrap());
            let mut owned_exts: Vec<CString> = Vec::with_capacity(ext_count);
            let mut ext_ptrs: Vec<*const u8> = Vec::with_capacity(ext_count);
            if ext_count > 0 && ext_arr >= 4096 {
                for i in 0..ext_count {
                    let p = r64(ext_arr + i as u64 * 8);
                    let s = if p >= 4096 { unsafe { cstr(p) } } else { String::new() };
                    let mapped = translate_instance_ext(&s, host_ext);
                    if let Ok(cs) = CString::new(mapped) {
                        ext_ptrs.push(cs.as_ptr() as *const u8);
                        owned_exts.push(cs);
                    }
                }
            }
            ci[48..52].copy_from_slice(&(ext_ptrs.len() as u32).to_ne_bytes());
            ci[56..64].copy_from_slice(&(if ext_ptrs.is_empty() { 0u64 } else { ext_ptrs.as_ptr() as usize as u64 }).to_ne_bytes());
            let mut call_a = a;
            call_a.i[0] = ci.as_ptr() as usize as u64;
            call_a.i[1] = 0; // pAllocator = NULL
            let r = unsafe { raw_vk(ptr, 0, &call_a) };
            if r as i32 == 0 && a.i[2] >= 4096 {
                let inst = r64(a.i[2]);
                vm.proc().vk.instance = inst;
                vm.log(5, "vk", &format!("Vulkan instance created ({inst:#x})"));
            } else {
                let exts: Vec<&str> = owned_exts.iter().filter_map(|c| c.to_str().ok()).collect();
                vm.log(5, "vk", &format!("vkCreateInstance failed: {} exts={exts:?}", r as i32));
            }
            return Ok(r);
        }
        "vkDestroyInstance" => {
            if a.i[0] == 0 { return Ok(0); }
            let ptr = get_proc(vm, k, sym);
            if ptr == 0 { return Ok(0); }
            a.i[1] = 0;
            unsafe { raw_vk(ptr, 0, &a) };
            return Ok(0);
        }
        "vkCreateDevice" => {
            let ptr = get_proc(vm, k, sym);
            if ptr == 0 { return Ok((-3i32) as u32 as u64); }
            a.i[2] = 0; // pAllocator = NULL
            let r = unsafe { raw_vk(ptr, 0, &a) };
            if r as i32 == 0 && a.i[3] >= 4096 {
                let dev = r64(a.i[3]);
                vm.proc().vk.device = dev;
                vm.log(5, "vk", &format!("Vulkan logical device created ({dev:#x})"));
            }
            return Ok(r);
        }
        "vkEnumeratePhysicalDevices" => {
            let ptr = get_proc(vm, k, sym);
            if ptr == 0 { return Ok((-3i32) as u32 as u64); }
            let r = unsafe { raw_vk(ptr, 0, &a) };
            let code = r as i32;
            if (code == 0 || code == 5) && a.i[1] >= 4096 && a.i[2] >= 4096 {
                let count = r32(a.i[1]) as usize;
                if count > 1 {
                    let gp_k = id("vkGetPhysicalDeviceProperties").unwrap();
                    let gp_ptr = get_proc(vm, gp_k, "vkGetPhysicalDeviceProperties");
                    if gp_ptr != 0 {
                        let gp: unsafe extern "system" fn(u64, *mut u8) = unsafe { std::mem::transmute(gp_ptr) };
                        let mut devs: Vec<(u8, usize, u64)> = (0..count).map(|i| {
                            let d = r64(a.i[2] + i as u64 * 8);
                            let mut props = [0u8; 824];
                            unsafe { gp(d, props.as_mut_ptr()); }
                            let ty = u32::from_ne_bytes(props[16..20].try_into().unwrap());
                            (device_type_rank(ty), i, d)
                        }).collect();
                        devs.sort_by_key(|&(rank, idx, _)| (rank, idx));
                        for (i, (_, _, d)) in devs.into_iter().enumerate() {
                            w64(a.i[2] + i as u64 * 8, d);
                        }
                    }
                }
            }
            return Ok(r);
        }
        "vkCreateAndroidSurfaceKHR" => {
            let Some(drv) = ensure_drv(vm) else { return Ok((-3i32) as u32 as u64) };
            let inst = a.i[0];
            let nat = if a.i[1] >= 4096 { r64(a.i[1] + 24) } else { 0 };
            let (w, h) = if nat >= 4096 { super::ndk::window_size(nat) } else { (854, 480) };
            let (res, surf) = drv.create_surface(inst, w, h);
            if res == 0 && a.i[3] >= 4096 {
                w64(a.i[3], surf);
                vm.proc().vk.surfaces.insert(surf, inst);
                vm.log(5, "vk", &format!("Vulkan surface created ({surf:#x}, {w}x{h})"));
            }
            return Ok(res as u32 as u64);
        }
        "vkDestroySurfaceKHR" => {
            let inst = a.i[0];
            let surf = a.i[1];
            vm.proc().vk.surfaces.remove(&surf);
            if let Some(drv) = ensure_drv(vm) {
                drv.destroy_surface(inst, surf);
            }
            return Ok(0);
        }
        "vkGetPhysicalDeviceSurfaceCapabilitiesKHR" => {
            if let Some(drv) = ensure_drv(vm) { let _ = drv.sync_window(); }
            let ptr = get_proc(vm, k, sym);
            if ptr == 0 { return Ok((-3i32) as u32 as u64); }
            return Ok(unsafe { raw_vk(ptr, 0, &a) });
        }
        "vkCreateSwapchainKHR" => {
            if let Some(drv) = ensure_drv(vm) { let _ = drv.sync_window(); }
            let ptr = get_proc(vm, k, sym);
            if ptr == 0 { return Ok((-3i32) as u32 as u64); }
            if a.i[1] < 4096 { return Ok((-3i32) as u32 as u64); }
            let mut ci = [0u8; 104];
            unsafe { std::ptr::copy_nonoverlapping(a.i[1] as usize as *const u8, ci.as_mut_ptr(), 104); }
            let pre = u32::from_ne_bytes(ci[80..84].try_into().unwrap());
            if pre == 0 { ci[80..84].copy_from_slice(&1u32.to_ne_bytes()); }
            let alpha = u32::from_ne_bytes(ci[84..88].try_into().unwrap());
            ci[84..88].copy_from_slice(&sanitize_swapchain_composite_alpha(alpha).to_ne_bytes());
            let mut call_a = a;
            call_a.i[1] = ci.as_ptr() as usize as u64;
            call_a.i[2] = 0; // pAllocator = NULL
            let r = unsafe { raw_vk(ptr, 0, &call_a) };
            if r as i32 == 0 {
                let ew = u32::from_ne_bytes(ci[44..48].try_into().unwrap());
                let eh = u32::from_ne_bytes(ci[48..52].try_into().unwrap());
                vm.log(5, "vk", &format!("Vulkan swapchain created ({ew}x{eh})"));
            }
            return Ok(r);
        }
        "vkQueuePresentKHR" => {
            let ptr = get_proc(vm, k, sym);
            if ptr == 0 { return Ok((-3i32) as u32 as u64); }
            let r = unsafe { raw_vk(ptr, 0, &a) };
            vm.proc().gl.frames += 1;
            if let Some(drv) = ensure_drv(vm) {
                drv.presented();
                let (resized, _) = drv.sync_window();
                if resized && r as i32 == 0 {
                    // Prompt guest swapchain recreation on the next frame after window resize.
                    return Ok(1000001003u64); // VK_SUBOPTIMAL_KHR
                }
            }
            return Ok(r);
        }
        _ => {}
    }

    // Generic fast path for all other Vulkan 1.0-1.4 / KHR / EXT functions
    let ptr = get_proc(vm, k, sym);
    if ptr == 0 {
        vm.log(5, "vk", &format!("missing Vulkan proc: {sym}"));
        return Ok((-7i32) as u32 as u64); // VK_ERROR_EXTENSION_NOT_PRESENT
    }
    if let Some(idx) = allocator_arg_index(sym) {
        a.i[idx] = 0;
    }
    Ok(unsafe { raw_vk(ptr, float_mask(sym), &a) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vk_allocator_and_float_metadata_property() {
        assert_eq!(allocator_arg_index("vkCreateInstance"), Some(1));
        assert_eq!(allocator_arg_index("vkDestroyInstance"), Some(1));
        assert_eq!(allocator_arg_index("vkDestroyDevice"), Some(1));
        assert_eq!(allocator_arg_index("vkCreateDevice"), Some(2));
        assert_eq!(allocator_arg_index("vkCreateBuffer"), Some(2));
        assert_eq!(allocator_arg_index("vkDestroyBuffer"), Some(2));
        assert_eq!(allocator_arg_index("vkAllocateMemory"), Some(2));
        assert_eq!(allocator_arg_index("vkFreeMemory"), Some(2));
        assert_eq!(allocator_arg_index("vkCreateGraphicsPipelines"), Some(4));
        assert_eq!(allocator_arg_index("vkCreateComputePipelines"), Some(4));
        assert_eq!(allocator_arg_index("vkCmdDraw"), None);
        assert_eq!(allocator_arg_index("vkQueueSubmit"), None);

        assert_eq!(float_mask("vkCmdSetLineWidth"), 2);
        assert_eq!(float_mask("vkCmdSetDepthBounds"), 6);
        assert_eq!(float_mask("vkCmdSetDepthBias"), 14);
        assert_eq!(float_mask("vkCmdSetBlendConstants"), 0);
        assert_eq!(float_mask("vkCmdDraw"), 0);
    }

    #[test]
    fn vk_device_priority_and_wsi_translation_property() {
        // Discrete GPU must always outrank integrated, virtual, CPU, and unknown devices.
        assert!(device_type_rank(2) < device_type_rank(1));
        assert!(device_type_rank(1) < device_type_rank(3));
        assert!(device_type_rank(3) < device_type_rank(4));
        assert!(device_type_rank(4) < device_type_rank(0));

        assert_eq!(translate_instance_ext("VK_KHR_android_surface", "VK_KHR_win32_surface"), "VK_KHR_win32_surface");
        assert_eq!(translate_instance_ext("VK_KHR_surface", "VK_KHR_win32_surface"), "VK_KHR_surface");

        // Android INHERIT_BIT_KHR (0x8) and 0 must clamp to OPAQUE_BIT_KHR (0x1); other flags pass through.
        assert_eq!(sanitize_swapchain_composite_alpha(0x8), 0x1);
        assert_eq!(sanitize_swapchain_composite_alpha(0x0), 0x1);
        assert_eq!(sanitize_swapchain_composite_alpha(0x1), 0x1);
        assert_eq!(sanitize_swapchain_composite_alpha(0x2), 0x2);
    }
}
