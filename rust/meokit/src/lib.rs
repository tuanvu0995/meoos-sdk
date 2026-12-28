//! meokit: what an app of MeoOS is built from: the entry point, panic handler and allocator, the kernel
//! bindings and the c3ui toolkit. It goes on top of the C library for apps (user/lib, libc3.a), which makes
//! the system calls.
#![no_std]
#![allow(clippy::needless_range_loop)]

extern crate alloc;

pub mod alarm;
pub mod appicon;
pub mod chooser;
pub mod chooserproto;
pub mod cmdline;
pub mod editor;
mod entryname;             // which names fs::Folder takes
pub mod focus;
pub mod filekind;         // what a record type of the file system means
pub mod firewall;
pub mod fs;
pub mod gfx;
pub mod grid_layout;
pub mod handoff;          // hand data or a file to another app
pub mod intake;
pub mod layoutmodel;
pub mod menumodel;
pub mod notify;
pub mod partname;
pub mod pathparts;
pub mod poll;
pub mod net;
pub mod process;
pub mod random;
pub mod repaint;
pub mod sandbox;
pub mod scrollmodel;
pub mod settings;
pub mod size;
pub mod ssh;
pub mod sys;
pub mod theme_tokens;
pub mod titletabs;        // tabs in the title bar; `Ui::title_tabs` shows them
pub mod textmodel;
pub mod theme;
pub mod tz;
pub mod ui;
pub mod ui_extra;
pub mod win;
pub mod windows;          // the list of open windows

/// Turns `fn main(args: Vec<String>)` into the entry point of a program:
/// `meokit::app!(hello::main);`
#[macro_export]
macro_rules! app {
    ($main:path) => {
        #[no_mangle]
        pub unsafe extern "C" fn main(argc: core::ffi::c_int, argv: *const *const core::ffi::c_char) -> core::ffi::c_int {
            $main($crate::sys::args(argc, argv));
            0
        }
    };
}
