//! Folders shared on the local network (include/share.h, docs/sharing.md): what System Settings and Files call to
//! manage the list, what the sharing server calls to serve it, and the server's sockets. The system answers
//! these calls to those three programs only.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int, c_void};

use crate::poll::Pollable;

pub const MAX: usize = 8;
pub const PASSWORD_MIN: usize = 8;
pub const PASSWORD_MAX: usize = 63;
const PATH: usize = 128;
const NAME: usize = 64;
const VISITORS: usize = 8;

#[repr(C)]
#[derive(Clone, Copy)]
struct RawShare {
    path: [u8; PATH],
    name: [u8; NAME],
    write: u8,
    pad: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RawVisitor {
    addr: u32,
    seconds_ago: u32,
    name: [u8; NAME],
}

#[repr(C)]
struct RawView {
    on: u8,
    count: u8,
    pad: [u8; 2],
    port: u16,
    pad2: u16,
    user: [u8; 24],
    share: [RawShare; MAX],
    visitor: [RawVisitor; VISITORS],
}

#[repr(C)]
struct RawConfig {
    uid: u16,
    gid: u16,
    count: u8,
    pad: [u8; 3],
    user: [u8; 24],
    share: [RawShare; MAX],
    hash: [[u8; 33]; MAX],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RawRoot {
    path: [u8; PATH],
    write: u32,
}

#[repr(C)]
struct RawConfine {
    uid: u16,
    gid: u16,
    count: u32,
    root: [RawRoot; MAX],
}

// The sizes of the structs in include/share.h.
const _: () = assert!(core::mem::size_of::<RawShare>() == 196);
const _: () = assert!(core::mem::size_of::<RawVisitor>() == 72);

extern "C" {
    fn c3_share_get(out: *mut RawView) -> c_int;
    fn c3_share_put(path: *const c_char, write: c_int, password: *const c_char) -> c_int;
    fn c3_share_remove(path: *const c_char) -> c_int;
    fn c3_share_enable(on: c_int) -> c_int;
    fn c3_share_config(out: *mut RawConfig) -> c_int;
    fn c3_share_ready(port: c_int) -> c_int;
    fn c3_share_visit(addr: u32, share: c_int) -> c_int;
    fn c3_confine(c: *const RawConfine) -> c_int;
    fn c3_socket(kind: c_int) -> c_int;
    fn c3_bind(fd: c_int, ip: u32, port: u16) -> c_int;
    fn c3_listen(fd: c_int, backlog: c_int) -> c_int;
    fn c3_accept(fd: c_int, ip: *mut u32, port: *mut u16) -> c_int;
    fn c3_send(fd: c_int, data: *const c_void, n: usize) -> c_int;
    fn c3_recv(fd: c_int, buf: *mut c_void, n: usize) -> c_int;
    fn c3_sock_nonblock(fd: c_int, on: c_int) -> c_int;
    fn c3_sock_reuse(fd: c_int) -> c_int;
    fn c3_sock_close(fd: c_int) -> c_int;
    fn md5_hex(data: *const c_void, n: usize, out: *mut u8);
}

const EAGAIN: c_int = 11;

fn text(b: &[u8]) -> String {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..n]).into_owned()
}

fn ctext(s: &str) -> Vec<u8> {
    let mut v = Vec::from(s.as_bytes());
    v.push(0);
    v
}

/// The MD5 of `data` as 32 hexadecimal digits: for HTTP Digest authentication only.
pub fn md5(data: &[u8]) -> String {
    let mut out = [0u8; 33];
    unsafe { md5_hex(data.as_ptr() as *const c_void, data.len(), out.as_mut_ptr()) };
    text(&out)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Share {
    pub path: String,
    /// The name in the address.
    pub name: String,
    pub write: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Visitor {
    pub addr: [u8; 4],
    pub seconds_ago: u32,
    pub name: String,
}

/// The list as System Settings and Files show it.
#[derive(Clone, Default, PartialEq)]
pub struct View {
    pub on: bool,
    /// The port while the server listens.
    pub port: Option<u16>,
    /// The name to sign in with.
    pub user: String,
    pub shares: Vec<Share>,
    pub visitors: Vec<Visitor>,
}

fn share_of(s: &RawShare) -> Share {
    Share { path: text(&s.path), name: text(&s.name), write: s.write != 0 }
}

/// `None` if the program may not ask.
pub fn view() -> Option<View> {
    let mut raw: Box<RawView> = Box::new(unsafe { core::mem::zeroed() });
    if unsafe { c3_share_get(&mut *raw) } != 0 {
        return None;
    }
    Some(View {
        on: raw.on != 0,
        port: (raw.port != 0).then_some(raw.port),
        user: text(&raw.user),
        shares: raw.share[..(raw.count as usize).min(MAX)].iter().map(share_of).collect(),
        visitors: raw
            .visitor
            .iter()
            .filter(|v| v.addr != 0)
            .map(|v| Visitor { addr: v.addr.to_ne_bytes(), seconds_ago: v.seconds_ago, name: text(&v.name) })
            .collect(),
    })
}

/// Why a change to the list was refused.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Refused(pub i32);

impl Refused {
    pub fn message(&self) -> &'static str {
        match self.0 {
            1 => "This folder can't be shared.",
            2 => "No such folder.",
            13 => "Only your own folders can be shared.",
            16 => "Another account is sharing folders.",
            17 => "It overlaps a folder that is already shared.",
            22 => "The password needs 8 characters or more.",
            28 => "No room for another shared folder.",
            36 => "The path is too long to share.",
            _ => "Could not save.",
        }
    }
}

fn done(r: c_int) -> Result<(), Refused> {
    if r < 0 {
        Err(Refused(-r))
    } else {
        Ok(())
    }
}

/// Shares a folder, or changes one that is shared. `password` `None` keeps the one it has.
pub fn put(path: &str, write: bool, password: Option<&str>) -> Result<(), Refused> {
    let mut secret = ctext(password.unwrap_or(""));
    let r = unsafe {
        c3_share_put(ctext(path).as_ptr() as *const c_char, write as c_int, secret.as_ptr() as *const c_char)
    };
    crate::sys::wipe(&mut secret);
    done(r)
}

pub fn remove(path: &str) -> Result<(), Refused> {
    done(unsafe { c3_share_remove(ctext(path).as_ptr() as *const c_char) })
}

/// The one switch: off closes the server and keeps the list.
pub fn enable(on: bool) -> Result<(), Refused> {
    done(unsafe { c3_share_enable(on as c_int) })
}

/// A new password: 16 characters that are not mistaken for one another, in groups of four. `None` while the
/// system has no random numbers.
pub fn generate_password() -> Option<String> {
    const ALPHABET: &[u8; 32] = b"abcdefghjkmnpqrstuvwxyz23456789x";
    let raw = crate::random::bytes::<12>()?;
    let mut s = String::new();
    for (i, b) in raw.iter().enumerate() {
        if i % 4 == 0 && i > 0 {
            s.push('-');
        }
        s.push(ALPHABET[(b & 31) as usize] as char);
    }
    Some(s)
}

/* ---- the server ---- */

pub struct Config {
    pub uid: u16,
    pub gid: u16,
    pub user: String,
    /// Each share and the MD5 of `user:realm:password`.
    pub shares: Vec<(Share, String)>,
}

/// What to serve. Root only, before [`confine`]. Empty while there is nothing to share.
pub fn config() -> Option<Config> {
    let mut raw: Box<RawConfig> = Box::new(unsafe { core::mem::zeroed() });
    if unsafe { c3_share_config(&mut *raw) } != 0 {
        return None;
    }
    Some(Config {
        uid: raw.uid,
        gid: raw.gid,
        user: text(&raw.user),
        shares: (0..(raw.count as usize).min(MAX)).map(|i| (share_of(&raw.share[i]), text(&raw.hash[i]))).collect(),
    })
}

/// Becomes `uid` for good and keeps only the calls of a file server, on files below the shared folders
/// (docs/sandbox-design.md, "The server level"). False: nothing changed, and the server must not go on.
#[must_use]
pub fn confine(c: &Config) -> bool {
    let mut raw: Box<RawConfine> = Box::new(unsafe { core::mem::zeroed() });
    raw.uid = c.uid;
    raw.gid = c.gid;
    raw.count = c.shares.len().min(MAX) as u32;
    for (root, (share, _)) in raw.root.iter_mut().zip(&c.shares) {
        let n = share.path.len().min(PATH - 1);
        root.path[..n].copy_from_slice(&share.path.as_bytes()[..n]);
        root.write = share.write as u32;
    }
    unsafe { c3_confine(&*raw) == 0 }
}

/// Tells the system the port the server listens on: the firewall opens it for the local network.
pub fn ready(port: u16) -> bool {
    unsafe { c3_share_ready(port as c_int) == 0 }
}

/// Records that `addr` signed in to share number `share`.
pub fn visit(addr: [u8; 4], share: usize) {
    unsafe { c3_share_visit(u32::from_ne_bytes(addr), share as c_int) };
}

/// A listening socket that never waits. Closed when dropped.
pub struct Listener(c_int);

impl Listener {
    pub fn open(port: u16) -> Option<Listener> {
        let fd = unsafe { c3_socket(1) };
        if fd < 0 {
            return None;
        }
        let l = Listener(fd);
        let ok = unsafe {
            c3_sock_reuse(fd) == 0 && c3_bind(fd, 0, port) == 0 && c3_listen(fd, 4) == 0 && c3_sock_nonblock(fd, 1) == 0
        };
        ok.then_some(l)
    }

    /// A connection that waits, with the address it comes from.
    pub fn accept(&self) -> Option<(Socket, [u8; 4])> {
        let mut ip = 0u32;
        let fd = unsafe { c3_accept(self.0, &mut ip, core::ptr::null_mut()) };
        if fd < 0 {
            return None;
        }
        let s = Socket(fd);
        (unsafe { c3_sock_nonblock(fd, 1) } == 0).then_some((s, ip.to_ne_bytes()))
    }
}

/// A connection that never waits. Closed when dropped.
pub struct Socket(c_int);

/// Nothing to read, or no room to write, right now.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stall {
    Later,
    Broken,
}

impl Socket {
    /// The bytes read; 0: the other side has closed.
    pub fn recv(&self, buf: &mut [u8]) -> Result<usize, Stall> {
        let r = unsafe { c3_recv(self.0, buf.as_mut_ptr() as *mut c_void, buf.len()) };
        moved(r)
    }

    pub fn send(&self, data: &[u8]) -> Result<usize, Stall> {
        let r = unsafe { c3_send(self.0, data.as_ptr() as *const c_void, data.len()) };
        moved(r)
    }
}

fn moved(r: c_int) -> Result<usize, Stall> {
    match r {
        n if n >= 0 => Ok(n as usize),
        e if e == -EAGAIN => Err(Stall::Later),
        _ => Err(Stall::Broken),
    }
}

impl Pollable for Listener {
    fn poll_fd(&self) -> c_int {
        self.0
    }
}

impl Pollable for Socket {
    fn poll_fd(&self) -> c_int {
        self.0
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        unsafe { c3_sock_close(self.0) };
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        unsafe { c3_sock_close(self.0) };
    }
}

/* ---- the address ---- */

/// The address of this machine on the local network with the server's port, "http://192.0.2.20". `None`
/// without a network.
pub fn address(port: Option<u16>) -> Option<String> {
    let all = crate::net::interfaces();
    let i = all.iter().filter(|i| i.has_address()).max_by_key(|i| i.default_route)?;
    let mut s = String::from("http://");
    s.push_str(&crate::net::ip_text(i.ip));
    if let Some(p) = port.filter(|&p| p != 80) {
        s.push_str(&alloc::format!(":{}", p));
    }
    Some(s)
}

/// The address of one share: [`address`] with the share's name as it stands in a URL.
pub fn url(port: Option<u16>, name: &str) -> Option<String> {
    let mut s = address(port)?;
    s.push('/');
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            s.push(b as char);
        } else {
            s.push_str(&alloc::format!("%{:02X}", b));
        }
    }
    Some(s)
}
