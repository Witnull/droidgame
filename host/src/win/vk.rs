//! Windows host Vulkan loader (`vulkan-1.dll`) and `VK_KHR_win32_surface` child-window provider
//! for Tinydroid's native Android Vulkan (`libvulkan.so`) passthrough.
use super::api::*;
use std::ffi::CStr;
use tinydroid_core::a64::vk::Driver;

struct VkFront {
    wnd: H,
    at: [i32; 4],
    on: bool,
}
static mut VK_FRONT: VkFront = VkFront { wnd: 0, at: [0; 4], on: false };

unsafe extern "system" fn still(w: H, m: u32, a: usize, b: isize) -> isize {
    match m {
        0x84 => -1, // HTTRANSPARENT: clicks/touches pass to parent Tinydroid window
        0x14 => 1,  // WM_ERASEBKGND: Vulkan presents directly
        _ => DefWindowProcW(w, m, a, b),
    }
}

unsafe fn ensure_class() {
    let inst = GetModuleHandleW(std::ptr::null());
    let name = wide("Tinydroid Vulkan");
    RegisterClassExW(&WndClass {
        size: std::mem::size_of::<WndClass>() as u32,
        style: 0x20, // CS_OWNDC
        f: still,
        cx: 0,
        wx: 0,
        inst,
        icon: 0,
        cursor: LoadCursorW(0, 32512),
        back: 0,
        menu: 0,
        name: name.as_ptr(),
        small: 0,
    });
}

/// Hide the direct Vulkan child window when Tinydroid switches back to compositor/GDI drawing.
pub fn hide() {
    unsafe {
        let f = &mut *std::ptr::addr_of_mut!(VK_FRONT);
        if f.on && f.wnd != 0 {
            ShowWindow(f.wnd, 0);
            f.on = false;
        }
    }
}

pub struct WinVk {
    _lib: H,
    gipa: unsafe extern "system" fn(u64, *const u8) -> usize,
    gdpa: unsafe extern "system" fn(u64, *const u8) -> usize,
}

#[repr(C)]
struct Win32SurfaceCI {
    s_type: u32,
    _pad: u32,
    p_next: u64,
    flags: u32,
    _pad2: u32,
    hinstance: H,
    hwnd: H,
}

pub fn open() -> Result<Box<dyn Driver>, String> {
    unsafe {
        let lib = LoadLibraryExW(wide("vulkan-1.dll").as_ptr(), 0, 0x800);
        if lib == 0 {
            return Err("vulkan-1.dll not found".into());
        }
        let gipa_p = GetProcAddress(lib, b"vkGetInstanceProcAddr\0".as_ptr());
        let gdpa_p = GetProcAddress(lib, b"vkGetDeviceProcAddr\0".as_ptr());
        if gipa_p == 0 || gdpa_p == 0 {
            return Err("vulkan-1.dll missing vkGetInstanceProcAddr/vkGetDeviceProcAddr".into());
        }
        Ok(Box::new(WinVk {
            _lib: lib,
            gipa: std::mem::transmute(gipa_p),
            gdpa: std::mem::transmute(gdpa_p),
        }))
    }
}

impl Driver for WinVk {
    fn instance_proc(&mut self, instance: u64, name: &CStr) -> usize {
        unsafe { (self.gipa)(instance, name.as_ptr() as *const u8) }
    }

    fn device_proc(&mut self, device: u64, name: &CStr) -> usize {
        unsafe { (self.gdpa)(device, name.as_ptr() as *const u8) }
    }

    fn surface_ext(&self) -> &'static str {
        "VK_KHR_win32_surface"
    }

    fn create_surface(&mut self, instance: u64, width: i32, height: i32) -> (i32, u64) {
        let p = self.instance_proc(instance, c"vkCreateWin32SurfaceKHR");
        if p == 0 {
            return (-7, 0); // VK_ERROR_EXTENSION_NOT_PRESENT
        }
        let create_fn: unsafe extern "system" fn(u64, *const Win32SurfaceCI, usize, *mut u64) -> i32 =
            unsafe { std::mem::transmute(p) };
        let (up, at) = match super::window::place() {
            Some((u, r)) if r.r > r.l && r.b > r.t => (u, [r.l, r.t, r.r - r.l, r.b - r.t]),
            _ => (0, [0, 0, width.max(1), height.max(1)]),
        };
        unsafe {
            ensure_class();
            let inst = GetModuleHandleW(std::ptr::null());
            let f = &mut *std::ptr::addr_of_mut!(VK_FRONT);
            if f.wnd == 0 {
                let style = if up != 0 { 0x4c00_0000 } else { 0x8000_0000 };
                f.wnd = CreateWindowExW(
                    if up != 0 { 4 } else { 0 },
                    wide("Tinydroid Vulkan").as_ptr(),
                    std::ptr::null(),
                    style,
                    at[0],
                    at[1],
                    at[2],
                    at[3],
                    up,
                    0,
                    inst,
                    0,
                );
                if f.wnd == 0 {
                    return (-3, 0);
                }
                f.at = at;
            } else if f.at != at && at[2] > 0 && at[3] > 0 {
                SetWindowPos(f.wnd, 0, at[0], at[1], at[2], at[3], 0x14);
                f.at = at;
            }
            let ci = Win32SurfaceCI {
                s_type: 1000009000, // VK_STRUCTURE_TYPE_WIN32_SURFACE_CREATE_INFO_KHR
                _pad: 0,
                p_next: 0,
                flags: 0,
                _pad2: 0,
                hinstance: inst,
                hwnd: f.wnd,
            };
            let mut surf = 0u64;
            let res = create_fn(instance, &ci, 0, &mut surf);
            (res, surf)
        }
    }

    fn destroy_surface(&mut self, instance: u64, surface: u64) {
        let p = self.instance_proc(instance, c"vkDestroySurfaceKHR");
        if p != 0 && surface != 0 {
            let f: unsafe extern "system" fn(u64, u64, usize) = unsafe { std::mem::transmute(p) };
            unsafe { f(instance, surface, 0); }
        }
    }

    fn sync_window(&mut self) -> (bool, Option<(i32, i32)>) {
        let Some((up, r)) = super::window::place() else { return (false, None) };
        let at = [r.l, r.t, r.r - r.l, r.b - r.t];
        if at[2] <= 0 || at[3] <= 0 {
            hide();
            return (false, None);
        }
        unsafe {
            let f = &mut *std::ptr::addr_of_mut!(VK_FRONT);
            if f.wnd == 0 { return (false, Some((at[2], at[3]))); }
            let resized = f.at[2] != at[2] || f.at[3] != at[3];
            if f.at != at {
                SetWindowPos(f.wnd, 0, at[0], at[1], at[2], at[3], 0x14);
                f.at = at;
                InvalidateRect(up, std::ptr::null(), 0);
            }
            (resized, Some((at[2], at[3])))
        }
    }

    fn presented(&mut self) {
        unsafe {
            let f = &mut *std::ptr::addr_of_mut!(VK_FRONT);
            if !f.on && f.wnd != 0 && f.at[2] > 0 && f.at[3] > 0 {
                super::gl::hide();
                ShowWindow(f.wnd, 8);
                f.on = true;
            }
        }
        super::window::drew();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_vulkan_loader_and_instance_extensions() {
        let Ok(mut drv) = open() else { return; };
        assert_eq!(drv.surface_ext(), "VK_KHR_win32_surface");
        let p = drv.instance_proc(0, c"vkEnumerateInstanceExtensionProperties");
        assert_ne!(p, 0, "vulkan-1.dll must expose vkEnumerateInstanceExtensionProperties");
        let c = drv.instance_proc(0, c"vkCreateInstance");
        assert_ne!(c, 0, "vulkan-1.dll must expose vkCreateInstance");
    }
}
