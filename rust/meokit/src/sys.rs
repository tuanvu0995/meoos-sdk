//! Bindings to the C library for apps (user/lib, which makes the system calls): memory, console, tasks and
//! the window system.
//! Everything `unsafe` about talking to the kernel lives in this file and in gfx.rs / fs.rs.

use alloc::string::String;
use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};
use core::ffi::{c_char, c_int, c_void};
use core::fmt::{self, Write};

extern "C" {
    fn kmalloc(n: usize) -> *mut c_void;
    fn kfree(p: *mut c_void);
    fn kprintf(fmt: *const c_char, ...);
    fn console_write(text: *const u8, n: usize);
    #[link_name = "exit"]
    fn c_exit(code: c_int) -> !;
    fn task_sleep(ms: u32);
    fn millis() -> u32;
    fn getuid() -> c_int;
    fn build_date() -> *const c_char;
    fn task_kill(id: c_int) -> c_int;
    fn task_kill_serial(id: c_int, serial: u32) -> c_int;
    fn task_kill_strerror(err: c_int) -> *const c_char;
    fn win_take_open(out: *mut u8, max: c_int) -> c_int;
    fn win_app_exists(name: *const c_char) -> c_int;
    fn win_launch(line: *const c_char) -> c_int;
    fn win_show_in_files(fd: c_int) -> c_int;
    fn svc_switch(name: *const c_char, on: c_int) -> c_int;
    fn win_clip_set(text: *const u8, bytes: c_int) -> c_int;
    fn win_clip_set_secret(text: *const u8, bytes: c_int, ttl_ms: u32) -> c_int;
    fn win_clip_clear_own() -> c_int;
    fn win_clip_get(out: *mut u8, max: c_int) -> c_int;
    fn win_clip_size() -> c_int;
    fn win_clip_has() -> c_int;
    fn utf8_width(cp: u32) -> c_int;
    fn session_state() -> c_int;
    fn session_lock() -> c_int;
    fn session_logout() -> c_int;
    fn session_lock_count() -> u32;
    fn session_idle_inhibit(window: c_int, on: bool) -> c_int;
    fn session_verify(user: *const c_char, password: *const c_char, wait_s: *mut c_int) -> c_int;
    fn session_admin_request(action: *const c_char, target: *const c_char) -> c_int;
    fn session_change_password(user: *const c_char, old: *const c_char, new: *const c_char, wait_s: *mut c_int) -> c_int;
}

/// Kernel heap. Memory is owned by the calling task and released when the app ends.
struct KernelAlloc;

unsafe impl GlobalAlloc for KernelAlloc {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if l.align() > 16 {
            return core::ptr::null_mut();
        }
        kmalloc(l.size()) as *mut u8
    }
    unsafe fn dealloc(&self, p: *mut u8, _l: Layout) {
        kfree(p as *mut c_void)
    }
}

#[global_allocator]
static ALLOC: KernelAlloc = KernelAlloc;

/// A panic ends only the app that panicked (its window disappears with it); the system keeps running.
#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    let mut s = StackStr::new();
    let _ = write!(s, "{}", info);
    unsafe {
        kprintf(b"[rust] app panicked: %s\n\0".as_ptr() as *const c_char, s.as_cstr());
        c_exit(101)             // the kernel counts this as a crash (proc/exec.c)
    }
}

/// Small fixed buffer so a panic message can be formatted without the allocator.
struct StackStr {
    b: [u8; 200],
    n: usize,
}
impl StackStr {
    fn new() -> Self {
        StackStr { b: [0; 200], n: 0 }
    }
    fn as_cstr(&self) -> *const c_char {
        self.b.as_ptr() as *const c_char
    }
}
impl Write for StackStr {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for &c in s.as_bytes() {
            if self.n + 1 < self.b.len() {
                self.b[self.n] = c;
                self.n += 1;
            }
        }
        Ok(())
    }
}

/// Columns a character takes on a terminal (include/utf8.h): 0 for combining marks and zero-width
/// characters, 2 for wide East Asian characters and emoji, else 1. Everything below U+0300 is 1 and is
/// answered here; the rest is one call and a search by halving in two short tables.
pub fn char_columns(cp: u32) -> usize {
    if cp < 0x300 {
        return 1;
    }
    unsafe { utf8_width(cp) }.clamp(0, 2) as usize
}

/// Print to the console (the terminal the app was started from).
pub fn print(s: &str) {
    unsafe {
        console_write(s.as_ptr(), s.len());
    }
}

#[macro_export]
macro_rules! println {
    ($($arg:tt)*) => {{
        let mut s = alloc::string::String::new();
        let _ = core::fmt::Write::write_fmt(&mut s, format_args!($($arg)*));
        s.push('\n');
        $crate::sys::print(&s);
    }};
}

/// Milliseconds since boot (wraps after 49 days).
pub fn now_ms() -> u32 {
    unsafe { millis() }
}

/// Id of the user the app runs as.
pub fn uid() -> u32 {
    unsafe { getuid() as u32 }
}

/// The day this system was built, as the compiler writes it (`Dec 24 2026`). A clock that shows an earlier
/// day is wrong.
pub fn build_day() -> &'static str {
    unsafe { core::ffi::CStr::from_ptr(build_date()).to_str().unwrap_or("") }
}

pub fn sleep_ms(ms: u32) {
    unsafe { task_sleep(ms) }
}

/// Start another app (a shell command line such as "editor /notes.txt") in the background.
/// Returns false if it could not be started (a sandboxed app needs the Automation permission; a line
/// of more than `cmdline::LINE_MAX` bytes is refused). The line is read by the shell's interpreter:
/// only pass text of your own. For a file name or anything else from outside use `launch_args`.
pub fn launch(cmdline: &str) -> bool {
    let mut v: Vec<u8> = Vec::from(cmdline.as_bytes());
    v.push(0);
    unsafe { win_launch(v.as_ptr() as *const c_char) >= 0 }
}

/// Open Files at an open folder, or at the folder of an open file with the file selected, as "Show in folder" of a
/// download. For any app, with no permission of its own: open the file or folder with `fs::File::open` and pass it.
/// The system refuses (false) unless this app may read its path now without a question, a window of this app has
/// the focus, the person clicked or pressed a key in it within the last second (one call for each), the screen is
/// unlocked and no question of the system is up. It does not say which of these it was.
pub fn show_in_files(file: &crate::fs::File) -> bool {
    unsafe { win_show_in_files(file.raw()) == 0 }
}

/// Is there a program of this name that `launch` would find: a system app or an installed one? For system apps
/// only: the system refuses others, and the answer is then false.
pub fn app_exists(name: &str) -> bool {
    let mut v: Vec<u8> = Vec::from(name.as_bytes());
    v.push(0);
    unsafe { win_app_exists(v.as_ptr() as *const c_char) != 0 }
}

/// The switch of an app's background task, `<app id>.<task>` as /proc/services lists it: on starts it and lets it
/// start from then on, off ends it and keeps it off. For System Settings (and root); false if refused.
pub fn service_switch(name: &str, on: bool) -> bool {
    let mut v: Vec<u8> = Vec::from(name.as_bytes());
    v.push(0);
    unsafe { svc_switch(v.as_ptr() as *const c_char, on as c_int) == 0 }
}

/// Put text on the system clipboard. Works only while this app's window has the focus; text larger
/// than the clipboard limit (1 MB) is refused. Returns whether it was stored.
pub fn clipboard_set(text: &str) -> bool {
    unsafe { win_clip_set(text.as_ptr(), text.len() as c_int) == 0 }
}

/// Why `clipboard_set_secret` refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipboardRefused;

/// The longest time to live `clipboard_set_secret` accepts: 10 minutes.
pub const CLIPBOARD_TTL_MAX_MS: u32 = 10 * 60 * 1000;

/// Put a secret (a password) on the system clipboard. The system removes it by itself after `ttl_ms`
/// milliseconds, whatever window has the focus then and even if this app has ended, and overwrites the
/// memory that held it. `ttl_ms` = 0 means no expiry; more than `CLIPBOARD_TTL_MAX_MS` is refused.
/// Like `clipboard_set` it works only while this app's window has the focus. The item is marked as a
/// secret, so tools that show or keep clipboard content skip it.
pub fn clipboard_set_secret(text: &str, ttl_ms: u32) -> Result<(), ClipboardRefused> {
    if unsafe { win_clip_set_secret(text.as_ptr(), text.len() as c_int, ttl_ms) } == 0 { Ok(()) } else { Err(ClipboardRefused) }
}

/// Take back the secret this app put with `clipboard_set_secret`. Works without the focus (call it when
/// the app locks or exits). It removes the item only if it is still that secret: after it expired, or
/// after anything else was copied (in any app, this one included), it does nothing and returns false.
pub fn clipboard_clear_own() -> bool {
    unsafe { win_clip_clear_own() == 1 }
}

/// The text on the system clipboard, or `None` if there is none, this app's window is not focused or the app
/// may not read it. Just after the user pasted (Ctrl+V, Shift+Insert, the history, the menu bar's "Paste") it may, once,
/// without the `clipboard` permission; any other time it needs the permission.
pub fn clipboard_text() -> Option<String> {
    let size = unsafe { win_clip_size() };
    if size <= 0 {
        return None;
    }
    let mut buf = alloc::vec![0u8; size as usize];
    let n = unsafe { win_clip_get(buf.as_mut_ptr(), size) };
    buf.truncate(n.max(0) as usize);
    String::from_utf8(buf).ok().filter(|s| !s.is_empty())
}

/// Is there text to paste? Without reading it, so it asks for no permission.
pub(crate) fn clipboard_has_text() -> bool {
    unsafe { win_clip_has() > 0 }
}

/// Like `clipboard_text`, with an empty string for "nothing".
pub fn clipboard_get() -> String {
    clipboard_text().unwrap_or_default()
}

pub use crate::cmdline::{quote_arg, LineError};

/// The arguments of the oldest launch that was handed to this running app (`WIN_EV_OPEN`), if one waits, and
/// the caller's directory if the first argument is a relative path (else empty).
pub(crate) fn take_open() -> Option<(Vec<String>, String)> {
    let mut buf = alloc::vec![0u8; OPEN_MAX];
    let n = unsafe { win_take_open(buf.as_mut_ptr(), buf.len() as c_int) };
    let mut parts = buf.split(|&c| c == 0);
    let (line, dir) = (parts.next()?, parts.next()?);
    if n <= 0 {
        return None;
    }
    let args = crate::cmdline::words(core::str::from_utf8(line).ok()?);
    if args.is_empty() {
        return None;
    }
    Some((args, String::from(core::str::from_utf8(dir).ok()?)))
}

/// The size of the display server's buffer for one handed-over argument (gui/instances.h, `INST_ARG_MAX`).
const OPEN_MAX: usize = 2112;

/// Start `program` with exactly these arguments, whatever characters they hold: the way to open a
/// file whose name comes from outside. `Err(Some(_))`: no safe command line exists for them (too long
/// for the launch call, or a NUL); `Err(None)`: the system refused to start it.
pub fn launch_args(program: &str, args: &[&str]) -> Result<(), Option<LineError>> {
    let line = crate::cmdline::build(program, args).map_err(Some)?;
    if launch(&line) {
        Ok(())
    } else {
        Err(None)
    }
}

/// End the program with an exit code (0 = success), as the shell sees it.
pub fn exit(code: i32) -> ! {
    unsafe { c_exit(code) }
}

/// Turn C's argc/argv into owned strings.
pub unsafe fn args(argc: c_int, argv: *const *const c_char) -> Vec<String> {
    let mut v = Vec::new();
    for i in 0..argc.max(0) as usize {
        let p = *argv.add(i) as *const u8;
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        v.push(String::from_utf8_lossy(core::slice::from_raw_parts(p, n)).into_owned());
    }
    v
}

/// End a task (an app). Returns false if the kernel refused or there is no such task.
pub fn kill_task(pid: i32) -> bool {
    unsafe { task_kill(pid) == 0 }
}

/// End exactly the task that had this serial (/proc/tasks): not a later one that got its PID.
pub fn kill_task_serial(pid: i32, serial: u32) -> bool {
    unsafe { task_kill_serial(pid, serial) == 0 }
}

/// End a task; on refusal the kernel's reason ("essential system task, cannot be ended", ...). With the serial
/// of `/proc/tasks` only that very task is ended, never another that was given its PID in the meantime.
pub fn end_task(pid: i32, serial: Option<u32>) -> Result<(), &'static str> {
    let r = unsafe {
        match serial {
            Some(serial) => task_kill_serial(pid, serial),
            None => task_kill(pid),
        }
    };
    if r == 0 {
        return Ok(());
    }
    let p = unsafe { task_kill_strerror(r) } as *const u8;
    let mut n = 0;
    unsafe {
        while *p.add(n) != 0 {
            n += 1;
        }
        Err(core::str::from_utf8_unchecked(core::slice::from_raw_parts(p, n)))
    }
}

/// The graphical session (docs/login-lock.md).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Session {
    /// Nobody is signed in: the login screen is shown.
    None,
    Active,
    Locked,
}

pub fn session_status() -> Session {
    match unsafe { session_state() } {
        1 => Session::Active,
        2 => Session::Locked,
        _ => Session::None,
    }
}

/// Show the lock screen. The display server keeps all input until the user signs in again.
pub fn lock_screen() -> bool {
    unsafe { session_lock() == 0 }
}

/// End the session: every app (this one too) is asked to close, then the login screen is shown.
pub fn log_out() -> bool {
    unsafe { session_logout() == 0 }
}

/// How often the screen was locked since boot. An app that holds secrets remembers the value and compares
/// it after every wake-up: when it has changed the screen was locked meanwhile (the app may have missed
/// the `WIN_EV_SESSION` event, or slept through a lock and unlock), and the secrets are to be wiped.
pub fn lock_count() -> u32 {
    unsafe { session_lock_count() }
}

/// Hold off the idle lock for a window of this program (`Ui::window_id`) or of a direct child, or let it run
/// again. For system apps: a film that is playing. It ends by itself when the window is minimised or closed.
pub fn idle_inhibit(window: i32, on: bool) -> bool {
    unsafe { session_idle_inhibit(window as c_int, on) == 0 }
}

/// Window event type `WIN_EV_SESSION` (include/win.h): the screen was locked or unlocked; `key` holds the
/// new state (1 active, 2 locked). A hint that may be lost: see [`lock_count`].
pub const WIN_EV_SESSION: u8 = 12;

/// The longest password in bytes of UTF-8 (`USER_PASSWORD_MAX` in include/users.h). A longer one is
/// refused when it is set and is never correct when it is checked.
/// tools/session-test.py checks that the two values agree.
pub const USER_PASSWORD_MAX: usize = 63;
/// The shortest password a user may choose, in bytes (`USER_PASSWORD_MIN` in include/users.h).
pub const USER_PASSWORD_MIN: usize = 6;

/// A NUL-terminated copy of a secret for a C call. Sized up front: growing it would leave a copy of the
/// secret behind in freed memory. Hand it to [`wipe`] after the call.
pub fn secret_z(secret: &str) -> Vec<u8> {
    let mut v: Vec<u8> = Vec::with_capacity(secret.len() + 1);
    v.extend_from_slice(secret.as_bytes());
    v.push(0);
    v
}

/// Overwrite a buffer that held a secret with zeros, in a way the compiler may not drop.
pub fn wipe(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        unsafe { core::ptr::write_volatile(b, 0) };
    }
}

/// Result of [`verify_password`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PasswordCheck {
    Ok,
    Wrong,
    /// Too many wrong attempts: try again in this many seconds.
    Wait(u32),
}

/// Result of [`admin_request`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AdminAnswer {
    /// An administrator approved: the next call that does this, to this target, succeeds.
    Granted,
    Cancelled,
    /// Not an action the dialog knows, a dialog is already open, or the session is not active.
    Refused,
}

/// Ask for an administrator's consent to one action on one target (include/session.h). The system shows the
/// dialog and checks the password; the program never sees it. Blocks until the dialog is answered.
pub fn admin_request(action: &str, target: &str) -> AdminAnswer {
    let (mut a, mut t) = (Vec::from(action.as_bytes()), Vec::from(target.as_bytes()));
    a.push(0);
    t.push(0);
    match unsafe { session_admin_request(a.as_ptr() as *const c_char, t.as_ptr() as *const c_char) } {
        0 => AdminAnswer::Granted,
        1 => AdminAnswer::Cancelled,
        _ => AdminAnswer::Refused,
    }
}

/// Result of [`change_password`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PasswordChange {
    Changed,
    /// The old password is wrong.
    Wrong,
    /// Too many wrong attempts: try again in this many seconds.
    Wait(u32),
    /// Not the caller's own account, a locked account, or the caller may not ask.
    Refused,
    /// The new password is shorter than `USER_PASSWORD_MIN` or longer than `USER_PASSWORD_MAX` bytes.
    Invalid,
    Failed,
}

/// Change the password of the account this program runs as; `user` is that account's name. `old` is "" for
/// an account that has no password. Another account's password cannot be changed with this.
pub fn change_password(user: &str, old: &str, new: &str) -> PasswordChange {
    let mut u: Vec<u8> = Vec::from(user.as_bytes());
    u.push(0);
    let (mut o, mut n) = (secret_z(old), secret_z(new));
    let mut wait: c_int = 0;
    let r = unsafe {
        session_change_password(u.as_ptr() as *const c_char, o.as_ptr() as *const c_char, n.as_ptr() as *const c_char, &mut wait)
    };
    wipe(&mut o);
    wipe(&mut n);
    match r {
        0 => PasswordChange::Changed,
        -1 => PasswordChange::Wrong,
        -2 => PasswordChange::Wait(wait.max(0) as u32),
        -3 => PasswordChange::Refused,
        -4 => PasswordChange::Invalid,
        _ => PasswordChange::Failed,
    }
}

/// Is this the account password of `user`? Same check and same retry delays as the login screen.
pub fn verify_password(user: &str, password: &str) -> PasswordCheck {
    let mut u: Vec<u8> = Vec::from(user.as_bytes());
    u.push(0);
    let mut p = secret_z(password);
    let mut wait: c_int = 0;
    let r = unsafe { session_verify(u.as_ptr() as *const c_char, p.as_ptr() as *const c_char, &mut wait) };
    wipe(&mut p);
    match r {
        0 => PasswordCheck::Ok,
        -2 => PasswordCheck::Wait(wait.max(0) as u32),
        _ => PasswordCheck::Wrong,
    }
}

/// The window system (include/win.h) for an app that draws its own window and reads its own events, like
/// the Terminal. Apps built from widgets use `ui::run` instead.
pub mod win {
    use core::ffi::c_int;

    /// One event of a window (`struct win_event`).
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct Event {
        /// One of the `EV_*` constants.
        pub kind: u8,
        pub button: u8,
        /// `MOD_*` bits: on a key or character, and on a mouse press, move, release and wheel step what is held
        /// at that moment.
        pub mods: u8,
        pub down: u8,
        pub x: i32,
        pub y: i32,
        /// A `WK_*` key, or with Ctrl or Alt the key's unshifted ASCII character.
        pub key: u32,
        pub ch: u32,
        pub spare: u32,
        /// When the input that caused it arrived, in microseconds of the monotonic clock (`micros`).
        pub time_us: u64,
    }

    // ui.rs declares win_wait too, with its own name for the same event struct
    #[allow(clashing_extern_declarations)]
    extern "C" {
        fn win_create(title: *const u8, w: c_int, h: c_int) -> c_int;
        fn win_close(id: c_int);
        fn win_present_rect(id: c_int, x: c_int, y: c_int, w: c_int, h: c_int);
        fn win_wait(id: c_int, ev: *mut Event, timeout_ms: u32) -> c_int;
        fn win_set_resizable(id: c_int);
    }

    pub const EV_CHAR: u8 = 1;
    pub const EV_KEY: u8 = 2;
    pub const EV_MOVE: u8 = 3;
    pub const EV_DOWN: u8 = 4;
    pub const EV_UP: u8 = 5;
    pub const EV_SCROLL: u8 = 6;
    pub const EV_CLOSE: u8 = 7;
    pub const EV_FOCUS: u8 = 8;
    pub const EV_RESIZE: u8 = 10;
    pub const MOD_SHIFT: u8 = 1;
    pub const MOD_CTRL: u8 = 2;
    pub const MOD_ALT: u8 = 4;
    /// The Leader key (the logo key, or Alt if the user chose it). With a printable key `MOD_CTRL` is set too.
    pub const MOD_LEADER: u8 = 8;
    pub const WK_BACKSPACE: u32 = 0x100;
    pub const WK_TAB: u32 = 0x101;
    pub const WK_ENTER: u32 = 0x102;
    pub const WK_ESC: u32 = 0x103;
    pub const WK_DELETE: u32 = 0x104;
    pub const WK_LEFT: u32 = 0x105;
    pub const WK_RIGHT: u32 = 0x106;
    pub const WK_UP: u32 = 0x107;
    pub const WK_DOWN: u32 = 0x108;
    pub const WK_HOME: u32 = 0x109;
    pub const WK_END: u32 = 0x10A;
    pub const WK_PGUP: u32 = 0x10B;
    pub const WK_PGDN: u32 = 0x10C;
    pub const WK_INSERT: u32 = 0x10D;
    /// Sent by the system, not by a key: paste the clipboard here.
    pub const WK_PASTE: u32 = 0x130;

    /// Timeout for `Window::wait` that never ends: sleep until an event arrives.
    pub const WAIT_FOREVER: u32 = u32::MAX;

    /// What `Window::wait` found.
    pub enum Wait {
        Event(Event),
        /// Nothing within the time.
        Timeout,
        /// The window is gone.
        Closed,
    }

    /// A window of this app. Dropping it closes the window.
    pub struct Window(c_int);

    impl Window {
        /// A new window with a client area of `w` x `h` pixels. None without a display or a free slot.
        pub fn create(title: &str, w: i32, h: i32) -> Option<Window> {
            let mut name = [0u8; 64]; // the kernel wants a NUL-terminated string
            let n = title.len().min(name.len() - 1);
            name[..n].copy_from_slice(&title.as_bytes()[..n]);
            let id = unsafe { win_create(name.as_ptr(), w, h) };
            if id < 0 { None } else { Some(Window(id)) }
        }
        /// The id to draw with: `Surface::of_window(id)`.
        pub fn id(&self) -> i32 {
            self.0
        }
        /// The next event. `timeout_ms` 0 only looks and returns at once.
        pub fn wait(&self, timeout_ms: u32) -> Wait {
            let mut ev = Event::default();
            match unsafe { win_wait(self.0, &mut ev, timeout_ms) } {
                1 => Wait::Event(ev),
                0 => Wait::Timeout,
                _ => Wait::Closed,
            }
        }
        /// Show a part of the window's pixels on the screen.
        pub fn present_rect(&self, x: i32, y: i32, w: i32, h: i32) {
            unsafe { win_present_rect(self.0, x, y, w, h) }
        }
        /// Allow maximize: the app promises to handle `EV_RESIZE`.
        pub fn set_resizable(&self) {
            unsafe { win_set_resizable(self.0) }
        }
    }

    impl Drop for Window {
        fn drop(&mut self) {
            unsafe { win_close(self.0) }
        }
    }
}

/// `struct win_list_item` (include/win.h).
#[repr(C)]
#[derive(Clone, Copy)]
struct RawWindow {
    id: i32,
    active: u8,
    minimized: u8,
    reserved: [u8; 2],
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    app_id: [u8; 32],
    app_name: [u8; 32],
}

extern "C" {
    fn win_list(out: *mut RawWindow, max: c_int) -> c_int;
    fn win_list_icon(id: c_int, out: *mut u8, max: c_int) -> c_int;
    fn win_thumbnail(id: c_int, pixels: *mut u32, max: c_int, w: *mut c_int, h: *mut c_int) -> c_int;
}

/// The text before the first NUL, cut at the last whole character (the system may cut a long name anywhere).
fn fixed_text(b: &[u8]) -> String {
    let b = &b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())];
    let valid = match core::str::from_utf8(b) {
        Ok(s) => s,
        Err(e) => core::str::from_utf8(&b[..e.valid_up_to()]).unwrap_or(""),
    };
    String::from(valid)
}

pub(crate) fn window_list() -> Option<Vec<crate::windows::Window>> {
    let empty = RawWindow { id: 0, active: 0, minimized: 0, reserved: [0; 2], x: 0, y: 0, w: 0, h: 0, app_id: [0; 32], app_name: [0; 32] };
    // with room for none it says how many there are; a few spare, for those opened meanwhile
    let total = unsafe { win_list(core::ptr::null_mut(), 0) };
    if total < 0 {
        return None;
    }
    let max = total as usize + 8;
    let mut raw = alloc::vec![empty; max];
    let n = unsafe { win_list(raw.as_mut_ptr(), max as c_int) };
    if n < 0 {
        return None;
    }
    Some(raw[..(n as usize).min(max)].iter().map(|r| crate::windows::Window {
        id: r.id,
        active: r.active != 0,
        minimized: r.minimized != 0,
        x: r.x,
        y: r.y,
        w: r.w,
        h: r.h,
        app_id: fixed_text(&r.app_id),
        app_name: fixed_text(&r.app_name),
    }).collect())
}

pub(crate) fn window_icon(id: i32) -> Option<Vec<u8>> {
    let mut icon = alloc::vec![0u8; crate::appicon::BYTES];
    let n = unsafe { win_list_icon(id, icon.as_mut_ptr(), icon.len() as c_int) };
    if n <= 0 || n as usize > icon.len() {
        return None;
    }
    icon.truncate(n as usize); // as long as the icon's format
    Some(icon)
}

pub(crate) fn window_thumbnail(id: i32) -> Result<crate::windows::Thumbnail, crate::windows::NoThumbnail> {
    use crate::windows::{NoThumbnail, Thumbnail};
    const SIDE: usize = 240; // WIN_THUMB_SIDE
    let mut pixels = alloc::vec![0u32; SIDE * SIDE];
    let (mut w, mut h) = (0, 0);
    let r = unsafe { win_thumbnail(id, pixels.as_mut_ptr(), (pixels.len() * 4) as c_int, &mut w, &mut h) };
    if r != 0 {
        return Err(if r == -2 { NoThumbnail::Later } else { NoThumbnail::Refused });
    }
    pixels.truncate((w.max(0) as usize * h.max(0) as usize).min(SIDE * SIDE));
    Ok(Thumbnail { w, h, pixels })
}
