//! App permissions (kernel: include/sandbox.h, design: docs/sandbox-design.md).
//!
//! An installed app is sandboxed: it reaches the user's files, the clipboard, other apps and the system
//! settings only if its manifest asks for the permission **and** the user allowed it, in the prompt shown on
//! first use or in System Settings > Privacy. Apps that are part of the system image are not
//! sandboxed. The kernel does the checking at the system call; nothing here can widen what an app may do.
//!
//! ```ignore
//! // 1. declare, once, in the program file (src/bin/<name>.rs); it becomes an ELF note the loader reads:
//! meokit::app_manifest!([Permission::Documents, Permission::Clipboard]);
//!
//! // 2. just use the system: the first call that needs a permission asks the user and then succeeds or
//! //    fails with "Permission denied" like any other error
//! let text = fs::read_to_string(&fs::join(&sandbox::home_dir(), "Documents/notes.txt"));
//!
//! // 3. optional: look before you leap, or ask at a moment that makes sense to the user
//! if sandbox::status(Permission::Clipboard) != Status::Denied && sandbox::request(Permission::Clipboard) { .. }
//!
//! // the app's own folder needs no permission: <home>/.appdata/<app id>
//! let own = sandbox::data_dir();
//! ```

use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int};

/// What an app can ask for, under `permissions` in `package.conf`.
//
// The numbers are fixed by the kernel (enum sbx_perm).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum Permission {
    /// The user's Documents folder.
    Documents = 0,
    /// Every file the Unix permission bits allow.
    FullDisk = 1,
    Network = 2,
    /// Read the clipboard (the app with the focused window may always write to it).
    Clipboard = 3,
    /// Start other apps.
    Launch = 4,
    /// Change system settings.
    Settings = 5,
    Screen = 6,
    Input = 7,
    Notifications = 8,
    Camera = 9,
    Microphone = 10,
    /// Ask the keychain app for a secret that another app stored.
    KeychainOthers = 11,
    /// The user's Downloads folder.
    Downloads = 12,
    /// The user's Desktop folder.
    Desktop = 13,
    /// Keep background tasks registered with the service manager.
    Background = 14,
    /// Accept incoming network connections, asked for one port at a time with `net::allow_inbound`. A third-party
    /// app can be reached from the local network only.
    NetListen = 15,
    /// Install development builds. Restricted: only apps of the OS vendor.
    DevInstall = 16,
    /// Run code created while running (a just-in-time compiler). Not declared in the manifest note but with the
    /// `jit` key of package.conf, which names the programs. `status` is the app's standing; a change applies to
    /// programs started afterwards.
    Jit = 17,
    /// See which windows are open, their apps and places (`win::list`). No titles, no content.
    Windows = 18,
    /// See small pictures of the open windows (`windows::thumbnail`). Needs `Windows` too.
    WindowThumbnails = 19,
    /// Use the graphics processor for 3D work (`/dev/gpu0`). An app that declares it has it until the user
    /// says no.
    Gpu = 20,
    /// Read the user's contacts (`~/.appdata/contacts`, one vCard file per person). Read only.
    Contacts = 21,
}

/// Where an app comes from, as the kernel established it (never from what the app says).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Origin {
    /// Part of the system image: not sandboxed.
    System,
    /// An installed package signed by the OS vendor: sandboxed, may hold restricted permissions.
    FirstParty,
    /// Everything else.
    ThirdParty,
}



impl Permission {
    /// In the order Settings shows them.
    pub const ALL: [Permission; 22] = [
        Permission::Documents,
        Permission::Downloads,
        Permission::Desktop,
        Permission::FullDisk,
        Permission::Network,
        Permission::Clipboard,
        Permission::Launch,
        Permission::Settings,
        Permission::Screen,
        Permission::Input,
        Permission::Notifications,
        Permission::Camera,
        Permission::Microphone,
        Permission::KeychainOthers,
        Permission::Background,
        Permission::NetListen,
        Permission::DevInstall,
        Permission::Jit,
        Permission::Windows,
        Permission::WindowThumbnails,
        Permission::Gpu,
        Permission::Contacts,
    ];
    /// The permission with that kernel number.
    ///
    /// SDK: hidden
    pub fn from_number(n: i32) -> Option<Permission> {
        Permission::ALL.iter().copied().find(|p| *p as i32 == n)
    }
    /// SDK: hidden
    pub const fn bit(self) -> u32 {
        1 << self as u32
    }
    fn desc(self) -> &'static RawDesc {
        unsafe { &*sbx_describe(self as c_int) }
    }
    /// The stable name used by the `sandbox` command: "documents", "disk", ...
    ///
    /// SDK: hidden
    pub fn key(self) -> &'static str {
        unsafe { cstr(self.desc().key) }
    }
    /// "Documents", "Full Disk Access", ...
    ///
    /// SDK: hidden
    pub fn title(self) -> &'static str {
        unsafe { cstr(self.desc().title) }
    }
    /// What it lets an app do, as the end of a sentence: "read and change files in your Documents folder".
    ///
    /// SDK: hidden
    pub fn detail(self) -> &'static str {
        unsafe { cstr(self.desc().detail) }
    }
    /// False for permissions that are reserved: nothing on this system is guarded by them yet.
    ///
    /// SDK: hidden
    pub fn enforced(self) -> bool {
        self.desc().live != 0
    }
}

pub const fn mask(perms: &[Permission]) -> u32 {
    let mut m = 0;
    let mut i = 0;
    while i < perms.len() {
        m |= perms[i].bit();
        i += 1;
    }
    m
}

/// Where a permission stands for an app (docs/sandbox-design.md).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Allowed,
    Denied,
    /// The user has not decided yet: the first use (or `request`) shows the prompt.
    NotAsked,
}

#[repr(C)]
struct RawDesc {
    key: *const c_char,
    title: *const c_char,
    detail: *const c_char,
    live: u8,
}

#[repr(C)]
struct RawInfo {
    id: [u8; 32],
    name: [u8; 32],
    cmd: [u8; 32],
    request: u32,
    granted: u32,
    decided: u32,
    system: u8,
    installed: u8,
    origin: u8,
}

#[repr(C)]
struct RawPrompt {
    serial: u32,
    perm: i32,
    app_name: [u8; 32],
    app_id: [u8; 32],
    detail: u32,
}

// user/lib/sandbox.c (system calls 0x1050-0x105F) and kernel/sandbox_core.c (the permission names)
extern "C" {
    fn sbx_describe(perm: c_int) -> *const RawDesc;
    fn sbx_current() -> c_int;
    fn sbx_status(perm: c_int) -> c_int;
    fn sbx_ask(perm: c_int) -> bool;
    fn sbx_app_dir(out: *mut u8, max: c_int) -> c_int;
    fn sbx_home(out: *mut u8, max: c_int) -> c_int;
    fn sbx_version() -> u32;
    fn sbx_apps(out: *mut RawInfo, max: c_int) -> c_int;
    fn sbx_set_id(app_id: *const c_char, perm: c_int, state: c_int) -> c_int;
    fn sbx_reset_all() -> c_int;
    fn sbx_developer() -> c_int;
    fn sbx_developer_set(on: bool) -> c_int;
    fn sbx_reset_id(app_id: *const c_char) -> c_int;
    fn sbx_query(app_id: *const c_char, perm: c_int) -> c_int;
    fn sbx_request_for(app_id: *const c_char, perm: c_int) -> c_int;
    fn sbx_prompt_wait(out: *mut RawPrompt, timeout_ms: u32) -> c_int;
    fn sbx_prompt_pending(serial: u32) -> bool;
    fn sbx_prompt_answer(serial: u32, allow: c_int);
}

unsafe fn cstr(p: *const c_char) -> &'static str {
    let p = p as *const u8;
    let mut n = 0;
    while *p.add(n) != 0 {
        n += 1;
    }
    core::str::from_utf8_unchecked(core::slice::from_raw_parts(p, n))
}

fn status_of(r: c_int) -> Status {
    match r {
        1 => Status::Allowed,
        2 => Status::NotAsked,
        _ => Status::Denied,
    }
}

/// An app id as a C string (ids are at most 31 bytes).
fn c_id(id: &str) -> [u8; 32] {
    let mut b = [0u8; 32];
    let n = id.len().min(31);
    b[..n].copy_from_slice(&id.as_bytes()[..n]);
    b
}

fn field(b: &[u8]) -> String {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..n]).into_owned()
}

// ---------------------------------------------------------------- for every app

/// Is this app sandboxed? (System apps are not.)
pub fn is_sandboxed() -> bool {
    unsafe { sbx_current() >= 0 }
}

/// Where a permission stands for this app, without asking the user.
pub fn status(p: Permission) -> Status {
    status_of(unsafe { sbx_status(p as c_int) })
}

/// Ask for a permission now. Shows the prompt if the user has not decided yet (and waits for the answer);
/// otherwise returns the stored decision at once. Always false for a permission the app does not declare (in
/// its manifest; `Jit` with the `jit` key of package.conf).
pub fn request(p: Permission) -> bool {
    unsafe { sbx_ask(p as c_int) }
}

/// The app's own data folder, `<home>/.appdata/<app id>`: private to this app and this user, always readable
/// and writable, created on first use. `None` for system apps, which are not sandboxed.
pub fn data_dir() -> Option<String> {
    let mut b = [0u8; 128];
    let n = unsafe { sbx_app_dir(b.as_mut_ptr(), b.len() as c_int) };
    if n < 0 {
        None
    } else {
        Some(field(&b))
    }
}

/// The home folder of the user running the app. The Documents, Downloads and Desktop permissions each open
/// the folder of that name in it.
pub fn home_dir() -> String {
    let mut b = [0u8; 64];
    unsafe { sbx_home(b.as_mut_ptr(), b.len() as c_int) };
    field(&b)
}

// ---------------------------------------------------------------- declaring permissions

/// The manifest, as the kernel reads it (struct sbx_manifest).
#[repr(C)]
pub struct Manifest {
    pub version: u16,
    pub size: u16,
    /// What the app may hold: its manifest, without restricted permissions unless it is first-party.
    pub request: u32,
    pub flags: u32,
    pub reserved: u32,
}

/// `Manifest::flags`: the app may run more than once per user (include/sandbox.h, `SBX_FLAG_MULTI_INSTANCE`).
pub const MULTI_INSTANCE: u32 = 1;

pub const fn manifest(perms: &[Permission], flags: u32) -> Manifest {
    Manifest { version: 1, size: 16, request: mask(perms), flags, reserved: 0 }
}

/// The manifest as an ELF note: owner "c3os", type 1, 16-byte descriptor.
#[repr(C, align(4))]
pub struct Note {
    pub namesz: u32,
    pub descsz: u32,
    pub kind: u32,
    pub name: [u8; 8],
    pub manifest: Manifest,
}

pub const fn note(perms: &[Permission], flags: u32) -> Note {
    Note { namesz: 5, descsz: 16, kind: 1, name: *b"c3os\0\0\0\0", manifest: manifest(perms, flags) }
}

/// Declare the permissions an app may ask for: `meokit::app_manifest!([Permission::Documents]);` once, in the
/// program file (src/bin/<name>.rs), so that only that program carries it. It becomes an ELF note that the
/// loader hands to the kernel. An app without a manifest may ask for nothing.
///
/// One instance of an app runs per user: launching it again brings it forward (`Ui::open_requested`). An app
/// that must run several times says so: `meokit::app_manifest!([], multiple_instances);`
#[macro_export]
macro_rules! app_manifest {
    ([$($perm:expr),* $(,)?]) => {
        $crate::app_manifest!(@note [$($perm),*], 0);
    };
    ([$($perm:expr),* $(,)?], multiple_instances) => {
        $crate::app_manifest!(@note [$($perm),*], $crate::sandbox::MULTI_INSTANCE);
    };
    (@note [$($perm:expr),*], $flags:expr) => {
        #[used]
        #[link_section = ".note.c3os"]
        static C3OS_MANIFEST: $crate::sandbox::Note = $crate::sandbox::note(&[$($perm),*], $flags);
    };
}

// ---------------------------------------------------------------- for System Settings and the prompt service
// The kernel refuses these calls from sandboxed apps.

#[derive(Clone, Debug)]
pub struct AppInfo {
    /// Pass it to `set` and `reset`.
    pub id: String,
    pub name: String,
    pub cmd: String,
    pub request: u32,
    pub granted: u32,
    pub decided: u32,
    /// Part of the system: not sandboxed, always allowed.
    pub system: bool,
    /// False for a record of decisions about a program that is not installed (or not running) now.
    pub installed: bool,
    pub origin: Origin,
}

impl AppInfo {
    pub fn asks(&self, p: Permission) -> bool {
        self.request & p.bit() != 0
    }
    pub fn status(&self, p: Permission) -> Status {
        if self.system || self.granted & p.bit() != 0 {
            Status::Allowed
        } else if self.decided & p.bit() != 0 || !self.asks(p) {
            Status::Denied
        } else {
            Status::NotAsked
        }
    }
}

/// Every app the system knows, system apps included, and records of decisions about programs that are gone.
/// Two system calls.
pub fn apps() -> Vec<AppInfo> {
    // The first call only counts the slots; the table may have grown by the second.
    let slots = unsafe { sbx_apps(core::ptr::null_mut(), 0) }.max(0) as usize + 8;
    let mut raw: Vec<RawInfo> = Vec::with_capacity(slots);
    let n = unsafe { sbx_apps(raw.as_mut_ptr(), slots as c_int) }.max(0) as usize;
    unsafe { raw.set_len(n.min(slots)) };      // the kernel filled that many
    raw.iter()
        .filter(|r| r.id[0] != 0 && (r.installed != 0 || r.decided != 0))
        .map(|r| AppInfo { id: field(&r.id), name: field(&r.name), cmd: field(&r.cmd), request: r.request, granted: r.granted, decided: r.decided, system: r.system != 0, installed: r.installed != 0, origin: match r.origin { 2 => Origin::System, 1 => Origin::FirstParty, _ => Origin::ThirdParty } })
        .collect()
}

/// Allow or deny; takes effect at once and is saved. System Settings only.
pub fn set(app_id: &str, p: Permission, allow: bool) -> bool {
    set_state(app_id, p, if allow { Status::Allowed } else { Status::Denied })
}

/// Allow, deny, or (`Status::NotAsked`) forget that one answer so the app asks again. System Settings only.
pub fn set_state(app_id: &str, p: Permission, state: Status) -> bool {
    let n = match state {
        Status::Denied => 0,
        Status::Allowed => 1,
        Status::NotAsked => 2,
    };
    unsafe { sbx_set_id(c_id(app_id).as_ptr() as *const c_char, p as c_int, n) == 0 }
}

/// Forget every answer of the signed-in user, for all apps. System Settings only.
pub fn reset_all() -> bool {
    unsafe { sbx_reset_all() == 0 }
}

/// Forget every decision for the app: it will ask again. System Settings only.
pub fn reset(app_id: &str) -> bool {
    unsafe { sbx_reset_id(c_id(app_id).as_ptr() as *const c_char) == 0 }
}

/// Has the signed-in user turned Developer tools on?
pub fn developer() -> bool {
    unsafe { sbx_developer() == 1 }
}

/// Turn Developer tools on or off. System Settings only; on needs an administrator's consent to "developer-on"
/// for the user's name (`sys::admin_request`) just before.
pub fn set_developer(on: bool) -> bool {
    unsafe { sbx_developer_set(on) == 0 }
}

/// Changes whenever a grant or the list of apps changes.
pub fn version() -> u32 {
    unsafe { sbx_version() }
}

/// For a system service that guards something of its own (the keychain app): where another app stands.
/// An unknown app is `Denied`.
pub fn query(app_id: &str, p: Permission) -> Status {
    status_of(unsafe { sbx_query(c_id(app_id).as_ptr() as *const c_char, p as c_int) })
}

/// Like `query`, but an undecided permission is put to the user first (the usual prompt, in that app's name).
/// False if the user said no or cannot be asked right now (locked screen, no display).
pub fn request_for(app_id: &str, p: Permission) -> bool {
    unsafe { sbx_request_for(c_id(app_id).as_ptr() as *const c_char, p as c_int) == 1 }
}

pub struct Prompt {
    pub serial: u32,
    pub permission: Permission,
    pub app_name: String,
    pub app_id: String,
    /// The question is about this port only.
    pub port: Option<PromptPort>,
}

/// The port an app asks to open, as the kernel holds it.
pub struct PromptPort {
    pub port: u16,
    pub udp: bool,
    /// Connections from anywhere, not only from the local network.
    pub any_source: bool,
}

/// Prompt service: wait for an app that needs an answer from the user.
pub fn prompt_wait(timeout_ms: u32) -> Option<Prompt> {
    let mut r: RawPrompt = unsafe { core::mem::zeroed() };
    if unsafe { sbx_prompt_wait(&mut r, timeout_ms) } != 1 {
        return None;
    }
    let permission = Permission::from_number(r.perm)?;
    let port = (r.detail != 0).then(|| PromptPort {
        port: r.detail as u16,
        udp: (r.detail >> 16) as u8 == 17,
        any_source: r.detail >> 24 & 1 != 0,
    });
    Some(Prompt { serial: r.serial, permission, app_name: field(&r.app_name), app_id: field(&r.app_id), port })
}

/// Is that question still open? False once the asking app gave up or ended, or the screen was locked.
pub fn prompt_pending(serial: u32) -> bool {
    unsafe { sbx_prompt_pending(serial) }
}

/// `Some(true)` allow, `Some(false)` deny, `None` dismissed (the app is refused now and asks again next time).
pub fn prompt_answer(serial: u32, answer: Option<bool>) {
    unsafe { sbx_prompt_answer(serial, answer.map(|a| a as c_int).unwrap_or(-1)) }
}

/// Give up, for good, everything but what is already open: the way a program that reads untrusted data (a media
/// player) makes sure that a flaw in its decoder reaches nothing else. No prompt, no permission, no way back.
/// Afterwards the process can draw in the windows it has (the user may still resize and minimize them), take
/// their events, play through a `/dev/dsp` it opened for writing only, read and seek the files it opened for
/// reading only, use its pipes, manage memory, read the clock and exit. Everything else fails with
/// "Operation not permitted" (the full list: docs/sandbox-design.md, "Restricted processes").
///
/// Open first, restrict, and only then read the first byte:
///
/// ```ignore
/// // inside the first frame of ui::run: the window exists and the toolkit has set it up
/// let audio = open_dsp_write_only()?;              // never read and write: that could record
/// let file = open_read_only(path)?;                // nothing may be open for writing
/// ui.set_title(name);                              // titles and menus are fixed from here on
/// sandbox::restrict_player()?;                     // Err: something is still open that may not be
/// let header = read(&file)?;                       // the first byte, with nothing left to lose
/// ```
///
/// A terminal the program was started on is closed by the call (input reads as empty, output is discarded);
/// lines for the system log still arrive. `Err` holds the errno: 16 (busy) when a folder, a socket, a file open
/// for writing, a mixer or a recording stream is open; nothing has changed then.
pub fn restrict_player() -> Result<(), i32> {
    extern "C" {
        fn sbx_restrict_player() -> c_int;
    }
    crate::theme::keep();
    match unsafe { sbx_restrict_player() } {
        0 => Ok(()),
        e => Err(-e),
    }
}
