//! Vulkan for a meokit app: the `ash` bindings on the Vulkan loader of the package meo-vulkan, and a window with
//! a Vulkan surface. `no_std`, like the app. A program that uses this crate is linked against glibc, with the
//! C layer in glibc.c, by tools/venus/package.py (docs/vulkan-package.md).
//!
//! An app enables [`INSTANCE_EXTENSIONS`], makes a surface with [`Window::surface`] and the device extension
//! `VK_KHR_swapchain`, and draws into a swapchain as anywhere else.
#![no_std]

pub use ash;
pub use ash::vk;

use core::ffi::{c_char, c_int, CStr};

/// `struct win_event` of include/win.h
#[repr(C)]
#[derive(Default)]
struct RawEvent {
    kind: u8,
    button: u8,
    mods: u8,
    down: u8,
    x: i32,
    y: i32,
    key: u32,
    ch: u32,
    spare: u32,
    time_us: u64,
}

/// `WIN_EV_RESIZE` and `WIN_EV_CLOSE` of include/win.h; glibc.c checks the values
const EV_RESIZE: u8 = 10;
const EV_CLOSE: u8 = 7;
/// `WIN_EV_RAW_MOTION` and `WIN_EV_POINTER_LOCK` (pointer lock)
const EV_RAW_MOTION: u8 = 26;
const EV_POINTER_LOCK: u8 = 27;

extern "system" {
    // of libvulkan.so.1
    fn vkGetInstanceProcAddr(instance: vk::Instance, name: *const c_char) -> vk::PFN_vkVoidFunction;
}

extern "C" {
    // include/win.h, given by glibc.c
    fn win_create(title: *const c_char, w: c_int, h: c_int) -> c_int;
    fn win_set_resizable(id: c_int);
    fn win_wait(id: c_int, ev: *mut RawEvent, timeout_ms: u32) -> c_int;
    fn win_close(id: c_int);
    fn win_set_pointer_lock(id: c_int, on: c_int) -> c_int;
    // glibc.c
    fn meoos_vulkan_setup();
    fn meoos_surface_create(instance: vk::Instance, window: c_int, out: *mut vk::SurfaceKHR) -> vk::Result;
    fn millis() -> u32;
    fn task_sleep(ms: u32);
}

/// What an instance enables to get a surface of a window.
pub const INSTANCE_EXTENSIONS: [*const c_char; 3] = [
    ash::khr::surface::NAME.as_ptr(),
    ash::ext::headless_surface::NAME.as_ptr(),
    c"VK_MEOOS_surface".as_ptr(),
];

/// The Vulkan entry points. Call before anything else of Vulkan: it tells the loader where the driver is.
pub fn entry() -> ash::Entry {
    // SAFETY: the function is the loader's own, linked for as long as the program runs
    unsafe {
        meoos_vulkan_setup();
        ash::Entry::from_static_fn(ash::StaticFn { get_instance_proc_addr: vkGetInstanceProcAddr })
    }
}

/// Milliseconds of a clock that only goes forward.
pub fn now_ms() -> u32 {
    unsafe { millis() }
}

pub fn sleep_ms(ms: u32) {
    unsafe { task_sleep(ms) }
}

pub enum Event {
    /// The window has another size: the swapchain has to be made again.
    Resized,
    /// The close button, or the system.
    Close,
    /// How far the mouse moved while the pointer is locked ([`Window::pointer_lock`]), in its own counts.
    RawMotion(i32, i32),
    /// The system ended the pointer lock (focus loss, Esc, the Super key, a prompt, the lock screen).
    LockEnded,
}

/// One window (the C layer holds one at a time). It closes when dropped.
pub struct Window {
    id: c_int,
}

impl Window {
    /// A window the user can also maximize; `None` without a display.
    pub fn new(title: &CStr, width: u32, height: u32) -> Option<Window> {
        let id = unsafe { win_create(title.as_ptr(), width as c_int, height as c_int) };
        if id < 0 {
            return None;
        }
        unsafe { win_set_resizable(id) };
        Some(Window { id })
    }

    /// A surface of this window (`VK_MEOOS_surface`). Destroy it, and its swapchains, before the window.
    ///
    /// # Safety
    /// `instance` must be one made through [`entry`] with [`INSTANCE_EXTENSIONS`].
    pub unsafe fn surface(&self, instance: vk::Instance) -> Result<vk::SurfaceKHR, vk::Result> {
        let mut surface = vk::SurfaceKHR::null();
        meoos_surface_create(instance, self.id, &mut surface).result()?;
        Ok(surface)
    }

    /// The next queued event that matters here, without waiting.
    pub fn poll(&mut self) -> Option<Event> {
        let mut event = RawEvent::default();
        while unsafe { win_wait(self.id, &mut event, 0) } == 1 {
            match event.kind {
                EV_RESIZE => return Some(Event::Resized),
                EV_CLOSE => return Some(Event::Close),
                EV_RAW_MOTION => return Some(Event::RawMotion(event.x, event.y)),
                EV_POINTER_LOCK => return Some(Event::LockEnded),
                _ => {}
            }
        }
        None
    }

    /// Locks the pointer to the window (include/win.h, `win_set_pointer_lock`): hidden and still, its moves come
    /// as [`Event::RawMotion`]. Only right after a real click or key press in the focused window. False: refused.
    pub fn pointer_lock(&mut self, on: bool) -> bool {
        unsafe { win_set_pointer_lock(self.id, c_int::from(on)) == 0 }
    }

    /// A minimized window is not seen: there is no need to draw.
    pub fn minimized(&self) -> bool {
        meokit::win::minimized(self.id)
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        unsafe { win_close(self.id) }
    }
}
