//! The MeoOS App SDK: everything an app needs, under names that stay stable.
//!
//! An app is a `no_std` program with one entry function. It describes its window inside [`ui::run`]:
//!
//! ```ignore
//! #![no_std]
//! #![no_main]
//! use meosdk::prelude::*;
//!
//! fn main(_args: Vec<String>) {
//!     let mut clicks = 0;
//!     ui::run("My App", 320, 200, |ui| {
//!         ui.title("Hello");
//!         if ui.primary_button("Click me") {
//!             clicks += 1;
//!         }
//!         ui.label(&format!("Clicked {} times", clicks));
//!     });
//! }
//!
//! meosdk::app!(main);
//! ```
//!
//! Build and run it with the `meoapp` command (docs/sdk.md). The API reference is docs/sdk-api.md.
//!
//! The toolkit and the bindings are the OS's own (`rust/meokit`), re-exported here, so an SDK app looks and
//! behaves like a system app. Items of `meokit` that this crate does not re-export are not part of the SDK.
#![no_std]

#[doc(hidden)]
pub extern crate alloc as __alloc;
#[doc(hidden)]
pub use meokit as __meokit;

pub mod app;
pub mod clipboard;
pub mod fs;
pub mod permission;
pub mod process;
pub mod theme;
pub mod time;

mod sys;

/// The c3ui toolkit: [`ui::run`] opens a window and calls your closure once per event; inside it you call
/// widget functions on [`ui::Ui`]. Colors and metrics that follow the system (dark mode, accent) are in
/// [`ui::theme`]. Guide: docs/ui-guide.md.
pub use meokit::ui;

/// Drawing for custom widgets: [`gfx::Surface`] (from `Ui::canvas`), colors as `0xAARRGGBB`, fonts.
pub use meokit::gfx;


/// The network: [`net::TcpStream`], [`net::UdpSocket`], [`net::resolve`]. Outgoing connections only; needs the
/// `network` permission. Errors are [`net::NetError`]. Guide: docs/network.md.
pub mod net {
    pub use meokit::net::{allow_inbound, close_inbound, ip_text, resolve, NetError, Protocol, Scope, TcpStream, UdpSocket};
}

/// Notifications: [`notify::notify`] shows a title and a text in the system's notification area. The user can
/// mute an app's notifications in System Settings; `notify` then returns `NotifyError::Muted`.
pub mod notify {
    pub use meokit::notify::{notify, NotifyError, BODY_MAX, TITLE_MAX};
}

/// Random bytes from the system's generator, fit for keys and tokens: [`random::fill`], [`random::bytes`].
/// They report failure while the generator is not seeded yet; never substitute another source.
pub mod random {
    pub use meokit::random::{bytes, fill};
}

/// Reminders the system delivers as notifications at their time, also when the app is not running:
/// [`alarm::set`], [`alarm::list`], [`alarm::cancel`], [`alarm::dismiss`]. An alarm belongs to the app and the
/// user; an app has at most 16. When the user clicks the notification while it is on screen the app is started
/// with `--alarm <key>` in its arguments. Guide: docs/alarms.md.
pub mod alarm {
    pub use meokit::alarm::{cancel, dismiss, list, set, Alarm, Error, Kind, Listed, State};
}

/// The windows that are open: [`windows::list`], [`windows::icon`], with the `windows` permission. No titles
/// and no content. `ui.windows_changed()` says when to ask again.
pub mod windows {
    pub use meokit::windows::{icon, list, thumbnail, NoThumbnail, Thumbnail, Window};
}

/// Time zones: [`tz::Table`] reads a time zone table (IANA names, daylight saving, a city list) and converts
/// between UTC and local time. It works on the bytes of a table; [`tz::system_table`] gives the system's, which
/// every app may read. For the local time in the system's own zone, [`time::format`] needs no table.
///
/// ```ignore
/// let bytes = tz::system_table().unwrap_or_default();
/// if let Some(table) = tz::Table::new(&bytes) {
///     let zone = table.find_zone("Europe/Berlin");
/// }
/// ```
pub mod tz {
    pub use meokit::settings::time_zone_table as system_table;
    pub use meokit::tz::{City, DateTime, Local, Table, ZoneId};
}

/// The text editing state used by `Ui::text_area` (`Editor::with_text`, `.text`, `.dirty`).
pub use meokit::editor;

/// System settings (`group.name` keys, docs/settings.md). Reading is always allowed; writing needs the
/// `settings` permission once the sandbox is active.
pub mod settings {
    pub use meokit::settings::{get_bool, get_int, get_string, set_bool, set_int, set_string, version};
}

/// What almost every app imports: `use meosdk::prelude::*;`
pub mod prelude {
    pub use crate::__alloc::format;
    pub use crate::__alloc::string::{String, ToString};
    pub use crate::__alloc::vec;
    pub use crate::__alloc::vec::Vec;
    pub use crate::ui::{self, Icon, ListEvent, ListItem, Menu, Ui, FILL};
    pub use crate::{alarm, app, clipboard, fs, gfx, net, notify, permission, println, process, random, settings, theme, time, tz};
}

/// Permission request mask of the app's manifest: `meoapp build` passes it from `package.conf`.
#[doc(hidden)]
pub const fn __parse_mask(text: Option<&str>) -> u32 {
    let Some(text) = text else { return 0 };
    let b = text.as_bytes();
    let (mut i, mut v) = (0, 0u32);
    while i < b.len() {
        assert!(b[i] >= b'0' && b[i] <= b'9', "MEOSDK_PERMISSIONS must be a decimal number");
        v = v * 10 + (b[i] - b'0') as u32;
        i += 1;
    }
    v
}

/// Makes `fn main(args: Vec<String>)` the entry point of the program and stores the app's manifest in it.
/// Use it once, at the end of `src/main.rs`: `meosdk::app!(main);`
///
/// `args[0]` is the program's name. Returning from `main` ends the app with exit code 0.
#[macro_export]
macro_rules! app {
    ($main:path) => {
        // The manifest: an ELF note with the owner `c3os` and type 1, in the layout the OS defines
        // (docs/syscall-design.md, docs/sandbox-design.md). The loader hands it to the sandbox.
        #[used]
        #[cfg_attr(not(target_os = "macos"), link_section = ".note.c3os")] // Mach-O (meoapp preview) refuses the name
        static __C3OS_MANIFEST: $crate::__meokit::sandbox::Note = $crate::__meokit::sandbox::Note {
            namesz: 5,
            descsz: 16,
            kind: 1,
            name: *b"c3os\0\0\0\0",
            manifest: $crate::__meokit::sandbox::Manifest {
                version: 1,
                size: 16,
                request: $crate::__parse_mask(option_env!("MEOSDK_PERMISSIONS")),
                flags: $crate::__parse_mask(option_env!("MEOSDK_FLAGS")),
                reserved: 0,
            },
        };
        /// The C entry point that the start-up code of the C library for apps calls.
        #[export_name = "main"]
        unsafe extern "C" fn __meosdk_entry(argc: i32, argv: *const *const core::ffi::c_char) -> i32 {
            let entry: fn($crate::__alloc::vec::Vec<$crate::__alloc::string::String>) = $main;
            // SAFETY: argc and argv come unchanged from the system's start-up code.
            entry(unsafe { $crate::__meokit::sys::args(argc, argv) });
            0
        }
    };
}

/// Prints a line to the terminal the app was started from (`meoapp log` shows it). Same syntax as `std`'s.
#[macro_export]
macro_rules! println {
    ($($arg:tt)*) => {{
        let mut s = $crate::__alloc::fmt::format(format_args!($($arg)*));
        s.push('\n');
        $crate::__meokit::sys::print(&s);
    }};
}
