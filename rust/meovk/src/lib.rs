//! Vulkan for a meokit app: the `ash` bindings on the Vulkan loader of the package meo-vulkan, and a window to
//! copy the frames into. `no_std`, like the app. A program that uses this crate is linked against glibc, with the
//! C layer in glibc.c, by tools/venus/package.py (docs/vulkan-package.md).
//!
//! There is no `VK_KHR_surface` or swapchain: the app draws off screen, reads the image back and copies it into
//! [`Window::frame`].
#![no_std]

pub use ash;
pub use ash::vk;

use core::ffi::{c_char, c_int, CStr};

/// `struct gfx_surface` of include/gfx.h
#[repr(C)]
struct Surface {
    px: *mut u32,
    w: c_int,
    h: c_int,
    stride: c_int,
    clip: [c_int; 4],
}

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
}

/// `WIN_EV_RESIZE` and `WIN_EV_CLOSE` of include/win.h; glibc.c checks the values
const EV_RESIZE: u8 = 10;
const EV_CLOSE: u8 = 7;

extern "system" {
    // of libvulkan.so.1
    fn vkGetInstanceProcAddr(instance: vk::Instance, name: *const c_char) -> vk::PFN_vkVoidFunction;
}

extern "C" {
    // include/win.h, given by glibc.c
    fn win_create(title: *const c_char, w: c_int, h: c_int) -> c_int;
    fn win_surface(id: c_int, out: *mut Surface) -> c_int;
    fn win_set_resizable(id: c_int);
    fn win_present(id: c_int);
    fn win_wait(id: c_int, ev: *mut RawEvent, timeout_ms: u32) -> c_int;
    fn win_close(id: c_int);
    // glibc.c
    fn meoos_vulkan_setup();
    fn millis() -> u32;
    fn task_sleep(ms: u32);
}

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
    /// The window has another size: [`Window::frame`] gives the new one.
    Resized,
    /// The close button, or the system.
    Close,
}

/// One window (the C layer holds one at a time). It closes when dropped.
pub struct Window {
    id: c_int,
}

/// The pixels of a window: 0xXXRRGGBB, `stride` words a line.
pub struct Frame<'a> {
    pub width: usize,
    pub height: usize,
    stride: usize,
    pixels: &'a mut [u32],
}

impl Frame<'_> {
    /// Copy an image of `width` words a line into the window, as much of it as fits.
    pub fn copy_from(&mut self, image: &[u32], width: usize) {
        let row = width.min(self.width);
        if width == 0 {
            return;
        }
        for (to, from) in self.pixels.chunks_mut(self.stride).zip(image.chunks_exact(width)).take(self.height) {
            to[..row].copy_from_slice(&from[..row]);
        }
    }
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

    /// `None` once the window is gone.
    pub fn frame(&mut self) -> Option<Frame<'_>> {
        let mut s = Surface { px: core::ptr::null_mut(), w: 0, h: 0, stride: 0, clip: [0; 4] };
        if unsafe { win_surface(self.id, &mut s) } < 0 || s.w <= 0 || s.h <= 0 || s.stride < s.w {
            return None;
        }
        let (width, height, stride) = (s.w as usize, s.h as usize, s.stride as usize);
        // SAFETY: the kernel maps stride x height words for the window until the next resize, which the
        // borrow of self keeps the caller from taking while the frame lives
        let pixels = unsafe { core::slice::from_raw_parts_mut(s.px, stride * height) };
        Some(Frame { width, height, stride, pixels })
    }

    pub fn present(&mut self) {
        unsafe { win_present(self.id) }
    }

    /// The next queued event that matters here, without waiting.
    pub fn poll(&mut self) -> Option<Event> {
        let mut event = RawEvent::default();
        while unsafe { win_wait(self.id, &mut event, 0) } == 1 {
            match event.kind {
                EV_RESIZE => return Some(Event::Resized),
                EV_CLOSE => return Some(Event::Close),
                _ => {}
            }
        }
        None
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
