//! Binding to the SSH library (C: lib/ssh/, include/ssh.h), client side: a connection that exchanges keys,
//! logs in and carries one session channel, plus the key and known_hosts helpers.
//!
//! The library is C because the kernel's SSH server and other programs share it; this file is the only
//! place where Rust touches it. Everything `unsafe` about that is here: `Session` owns the library's
//! structures on the heap (they must not move: the library keeps pointers into them), hands out no raw
//! pointers, and erases keys and packet buffers when it is dropped. Secrets passed in or out travel in
//! `Secret`, which erases itself too.
//!
//! This file depends only on `core` and `alloc`, so that the host tests (tools/ssh-host/) can compile it
//! unchanged. The structures below mirror include/ssh.h by hand: `layout()` lets a test compare them with
//! the C compiler's view (tools/ssh-host/layout.c), and tools/ssh-host/check-binding.py compares the
//! function list. The server side of the library is not bound here.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int, c_void};
use core::mem::{offset_of, size_of};

// ---- include/ssh.h, mirrored ----
const SSH_IN_MAX: usize = 4096;
const SSH_OUT_MAX: usize = 1400;
const SSH_KEXINIT_MAX: usize = 256;
const SSH_CHANNELS: usize = 4;
pub const CHAN_WRITE: usize = SSH_OUT_MAX - 13;
const SSH_FP_MAX: usize = 52;
const SSH_KEY_LINE_MAX: usize = 200;
pub const PRIVKEY_MAX: usize = 768;
const SSH_CLIENT: u8 = 0;
const SSH_CH_OPENING: u8 = 1;
const SSH_CH_OPEN: u8 = 2;

#[repr(C)]
struct Sha256 {
    h: [u32; 8],
    len: u64,
    buf: [u8; 64],
}

#[repr(C)]
struct Transport {
    fd: c_int,
    role: u8,
    version: *const c_char,
    host_sk: *const u8,
    host_pk: [u8; 32],
    host_key_check: Option<unsafe extern "C" fn(*mut c_void, *const u8) -> c_int>,
    ctx: *mut c_void,
    allow_rekey: bool,
    timed: bool,
    deadline: u32,
    wait_ms: u32,
    closed: bool,
    established: bool,
    strict: bool,
    enc_in: bool,
    enc_out: bool,
    kex_sent: bool,
    seq_in: u32,
    seq_out: u32,
    rekey_bytes: u32,
    rekey_ms: u32,
    bytes: u32,
    kex_at: u32,
    rekeys: u32,
    session_id: [u8; 32],
    payload: *mut u8,
    payload_len: c_int,
    key_in: [u8; 64],
    key_out: [u8; 64],
    vhash: Sha256,
    my_kexinit: [u8; SSH_KEXINIT_MAX],
    my_kexinit_len: c_int,
    held: [u8; 256],
    held_len: c_int,
    in_have: c_int,
    in_need: c_int,
    in_len_known: bool,
    in_: [u8; 4 + SSH_IN_MAX + 16],
    out: [u8; 4 + 1 + SSH_OUT_MAX + 16 + 16],
}

#[repr(C)]
struct Chan {
    state: u8,
    eof_rcvd: bool,
    eof_sent: bool,
    close_rcvd: bool,
    close_sent: bool,
    reply: i8,
    has_exit: bool,
    exit_status: u32,
    remote_id: u32,
    remote_window: u32,
    remote_max: u32,
    window: u32,
    consumed: u32,
    user: *mut c_void,
}

#[repr(C)]
struct Reader {
    p: *const u8,
    left: c_int,
    bad: bool,
}

#[repr(C)]
struct ConnOps {
    open: Option<unsafe extern "C" fn(*mut Conn, c_int) -> bool>,
    request: Option<unsafe extern "C" fn(*mut Conn, c_int, *const c_char, *mut Reader) -> bool>,
    data: Option<unsafe extern "C" fn(*mut Conn, c_int, *const u8, c_int, bool)>,
    eof: Option<unsafe extern "C" fn(*mut Conn, c_int)>,
    closed: Option<unsafe extern "C" fn(*mut Conn, c_int)>,
}

#[repr(C)]
struct Conn {
    t: *mut Transport,
    ops: *const ConnOps,
    ctx: *mut c_void,
    window: u32,
    ch: [Chan; SSH_CHANNELS],
    last_rx: u32,
    unanswered: u8,
}

// include/ssh.h asserts the same sizes. The library works inside memory that Rust allocates by these.
const _: () = assert!(size_of::<Transport>() == 6488 && size_of::<Conn>() == 200 && size_of::<Chan>() == 40);
const _: () = assert!(size_of::<Reader>() == 16 && size_of::<ConnOps>() == 40);

extern "C" {
    fn ssh_handshake(t: *mut Transport) -> bool;
    fn ssh_disconnect(t: *mut Transport, reason: u32, text: *const c_char);
    fn ssh_wipe(t: *mut Transport);
    fn ssh_auth_start(t: *mut Transport) -> bool;
    fn ssh_auth_none(t: *mut Transport, user: *const c_char, methods: *mut c_char, max: c_int) -> c_int;
    fn ssh_auth_password(t: *mut Transport, user: *const c_char, password: *const c_char) -> c_int;
    fn ssh_auth_pubkey(t: *mut Transport, user: *const c_char, sk: *const u8, pk: *const u8) -> c_int;
    fn ssh_conn_init(c: *mut Conn, t: *mut Transport, ops: *const ConnOps, ctx: *mut c_void, window: u32);
    fn ssh_conn_poll(c: *mut Conn, wait: bool) -> c_int;
    fn ssh_conn_alive(c: *mut Conn, idle_ms: u32, max: c_int) -> bool;
    fn ssh_chan_open(c: *mut Conn) -> c_int;
    fn ssh_chan_request(c: *mut Conn, ch: c_int, kind: *const c_char, want_reply: bool, extra: *const c_void, extra_len: c_int) -> bool;
    fn ssh_chan_write(c: *mut Conn, ch: c_int, data: *const c_void, n: c_int, err: bool) -> c_int;
    fn ssh_chan_consumed(c: *mut Conn, ch: c_int, n: u32);
    fn ssh_chan_eof(c: *mut Conn, ch: c_int) -> bool;
    fn ssh_key_fingerprint(pk: *const u8, out: *mut c_char);
    fn ssh_key_format_line(pk: *const u8, out: *mut c_char, max: c_int) -> c_int;
    fn ssh_privkey_parse(text: *const c_char, len: c_int, sk: *mut u8, pk: *mut u8) -> c_int;
    fn ssh_privkey_format(seed: *const u8, check: *const u8, comment: *const c_char, out: *mut c_char, max: c_int) -> c_int;
    fn ssh_known_hosts_check(text: *const c_char, len: c_int, host: *const c_char, port: u16, pk: *const u8) -> c_int;
    fn ssh_known_hosts_line(host: *const c_char, port: u16, pk: *const u8, out: *mut c_char, max: c_int) -> c_int;
    fn crypto_wipe(secret: *mut c_void, size: usize); // Monocypher: not optimised away
}

/// Sizes and offsets of the mirrored structures, in the order of tools/ssh-host/layout.c.
pub fn layout() -> [usize; 12] {
    [
        size_of::<Transport>(),
        offset_of!(Transport, ctx),
        offset_of!(Transport, closed),
        offset_of!(Transport, rekeys),
        offset_of!(Transport, payload),
        offset_of!(Transport, in_),
        size_of::<Conn>(),
        offset_of!(Conn, ch),
        offset_of!(Conn, last_rx),
        size_of::<Chan>(),
        offset_of!(Chan, exit_status),
        offset_of!(Chan, consumed),
    ]
}

/// Erase memory that held a secret.
pub fn wipe(data: &mut [u8]) {
    unsafe { crypto_wipe(data.as_mut_ptr() as *mut c_void, data.len()) }
}

/// Bytes that are erased when dropped: a password, a private key, the text of a key file.
pub struct Secret(Vec<u8>);

impl Secret {
    pub fn new(data: Vec<u8>) -> Secret {
        Secret(data)
    }
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
    pub fn bytes_mut(&mut self) -> &mut [u8] {
        &mut self.0
    }
    pub fn push(&mut self, b: u8) {
        if self.0.len() < self.0.capacity() {
            self.0.push(b); // never grows: growing would leave an unerased copy behind
        }
    }
    /// Remove the last byte; false if there was none.
    pub fn pop(&mut self) -> bool {
        self.0.pop().is_some()
    }
    /// Keep the first `n` bytes. The rest stays allocated and is erased with them when this is dropped.
    pub fn truncate(&mut self, n: usize) {
        self.0.truncate(n)
    }
}
impl Drop for Secret {
    fn drop(&mut self) {
        let cap = self.0.capacity();
        unsafe { crypto_wipe(self.0.as_mut_ptr() as *mut c_void, cap) }
    }
}

/// A 0-terminated copy for the C side. A 0 inside `s` would cut it short there, so it is refused.
fn cstr(s: &[u8]) -> Option<Vec<u8>> {
    if s.contains(&0) {
        return None;
    }
    let mut v = Vec::with_capacity(s.len() + 1);
    v.extend_from_slice(s);
    v.push(0);
    Some(v)
}

fn text_of(buf: &[u8]) -> String {
    let n = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..n]).into_owned()
}

// ---- keys and their text formats ----

/// "SHA256:..." as `ssh-keygen -l` prints it.
pub fn fingerprint(pk: &[u8; 32]) -> String {
    let mut out = [0u8; SSH_FP_MAX];
    unsafe { ssh_key_fingerprint(pk.as_ptr(), out.as_mut_ptr() as *mut c_char) };
    text_of(&out)
}

/// "ssh-ed25519 AAAA..." without a line end.
pub fn public_key_line(pk: &[u8; 32]) -> String {
    let mut out = [0u8; SSH_KEY_LINE_MAX];
    unsafe { ssh_key_format_line(pk.as_ptr(), out.as_mut_ptr() as *mut c_char, out.len() as c_int) };
    text_of(&out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyError {
    /// Not an OpenSSH private key file, or damaged.
    Bad,
    /// Protected by a passphrase: not supported.
    Encrypted,
    /// A key of another type than ed25519.
    OtherType,
}

/// Read an OpenSSH private key file: the 64-byte secret key and the public key.
pub fn parse_private_key(text: &[u8]) -> Result<(Secret, [u8; 32]), KeyError> {
    let mut sk = Secret::new(alloc::vec![0u8; 64]);
    let mut pk = [0u8; 32];
    let rc = unsafe { ssh_privkey_parse(text.as_ptr() as *const c_char, text.len() as c_int, sk.0.as_mut_ptr(), pk.as_mut_ptr()) };
    match rc {
        0 => Ok((sk, pk)),
        -2 => Err(KeyError::Encrypted),
        -3 => Err(KeyError::OtherType),
        _ => Err(KeyError::Bad),
    }
}

/// The text of a new, unencrypted private key file made from a random 32-byte seed (`check`: 4 more
/// random bytes), and its public key.
pub fn new_private_key(seed: &Secret, check: &[u8; 4], comment: &str) -> Option<(Secret, [u8; 32])> {
    let comment = cstr(comment.as_bytes())?;
    let mut out = Secret::new(alloc::vec![0u8; PRIVKEY_MAX]);
    if seed.0.len() != 32 {
        return None;
    }
    let n = unsafe {
        ssh_privkey_format(seed.0.as_ptr(), check.as_ptr(), comment.as_ptr() as *const c_char, out.0.as_mut_ptr() as *mut c_char, PRIVKEY_MAX as c_int)
    };
    if n <= 0 {
        return None;
    }
    out.truncate(n as usize);
    let (_, pk) = parse_private_key(out.bytes()).ok()?;
    Some((out, pk))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostState {
    /// No line for this host.
    Unknown,
    /// The host is listed with exactly this key.
    Match,
    /// The host is listed with another key.
    Changed,
}

/// Look a host's key up in the text of a known_hosts file.
pub fn known_hosts_check(text: &[u8], host: &str, port: u16, pk: &[u8; 32]) -> HostState {
    let Some(host) = cstr(host.as_bytes()) else {
        return HostState::Unknown;
    };
    match unsafe { ssh_known_hosts_check(text.as_ptr() as *const c_char, text.len() as c_int, host.as_ptr() as *const c_char, port, pk.as_ptr()) } {
        1 => HostState::Match,
        -1 => HostState::Changed,
        _ => HostState::Unknown,
    }
}

/// The known_hosts line for a host, with its line end.
pub fn known_hosts_line(host: &str, port: u16, pk: &[u8; 32]) -> Option<String> {
    let host = cstr(host.as_bytes())?;
    let mut out = [0u8; SSH_KEY_LINE_MAX];
    let n = unsafe { ssh_known_hosts_line(host.as_ptr() as *const c_char, port, pk.as_ptr(), out.as_mut_ptr() as *mut c_char, out.len() as c_int) };
    if n > 0 {
        Some(text_of(&out))
    } else {
        None
    }
}

// ---- a client connection ----

/// Result of a login attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Auth {
    /// Logged in.
    Ok,
    /// Refused; the connection is still usable for another attempt.
    Denied,
    /// The connection is gone.
    Lost,
}

fn auth_of(r: c_int) -> Auth {
    match r {
        1 => Auth::Ok,
        0 => Auth::Denied,
        _ => Auth::Lost,
    }
}

struct Inner {
    t: Transport,
    conn: Conn,
    ch: c_int,
}

/// One SSH connection in the client role, with at most one session channel.
pub struct Session {
    inner: Box<Inner>,
}

type KeyCheck<'a> = &'a mut dyn FnMut(&[u8; 32]) -> bool;
type Sink<'a> = &'a mut dyn FnMut(&[u8], bool);

unsafe extern "C" fn key_check_trampoline(ctx: *mut c_void, pk: *const u8) -> c_int {
    let check = &mut *(ctx as *mut KeyCheck);
    let key = &*(pk as *const [u8; 32]);
    if check(key) {
        0
    } else {
        1
    }
}

unsafe extern "C" fn data_trampoline(c: *mut Conn, ch: c_int, p: *const u8, n: c_int, err: bool) {
    let ctx = (*c).ctx;
    if !ctx.is_null() && n > 0 {
        let sink = &mut *(ctx as *mut Sink);
        sink(core::slice::from_raw_parts(p, n as usize), err);
    }
    ssh_chan_consumed(c, ch, n as u32); // taken (or dropped) right away: nothing is buffered on this side
}

struct SyncOps(ConnOps);
unsafe impl Sync for SyncOps {} // function pointers only, never written
static OPS: SyncOps = SyncOps(ConnOps { open: None, request: None, data: Some(data_trampoline), eof: None, closed: None });

impl Session {
    /// A connection over the connected stream socket `fd`, which the caller keeps open for as long as the
    /// session lives and closes afterwards. `version` is our identification line ("SSH-2.0-...", 0-terminated).
    /// `wait_ms`: how long to wait for an answer of the other side.
    pub fn new(fd: i32, version: &'static core::ffi::CStr, wait_ms: u32) -> Session {
        // zeroed: what the library asks for, and valid for every field (null pointers, None, false)
        let mut inner: Box<Inner> = unsafe { Box::new(core::mem::zeroed()) };
        inner.t.fd = fd;
        inner.t.role = SSH_CLIENT;
        inner.t.version = version.as_ptr();
        inner.t.allow_rekey = true;
        inner.t.wait_ms = wait_ms;
        inner.ch = -1;
        Session { inner }
    }

    /// New keys after this many bytes instead of the library's default (for tests).
    pub fn set_rekey_bytes(&mut self, n: u32) {
        self.inner.t.rekey_bytes = n;
    }

    /// Exchange versions and keys. `check` is asked once, with the host's key, after the host has proved
    /// that it holds it: true to go on. False: there is no connection.
    pub fn handshake(&mut self, check: KeyCheck) -> bool {
        let mut check = check;
        let t = &mut self.inner.t;
        t.host_key_check = Some(key_check_trampoline);
        t.ctx = &mut check as *mut KeyCheck as *mut c_void;
        let ok = unsafe { ssh_handshake(t) };
        t.host_key_check = None; // later key exchanges compare with the stored key and ask nobody
        t.ctx = core::ptr::null_mut();
        ok
    }

    pub fn closed(&self) -> bool {
        self.inner.t.closed
    }

    /// False while a key exchange is running: data has to wait.
    pub fn can_send(&self) -> bool {
        !self.inner.t.closed && !self.inner.t.kex_sent
    }

    /// Key exchanges after the first.
    pub fn rekeys(&self) -> u32 {
        self.inner.t.rekeys
    }

    /// Tell the other side why, and give the connection up.
    pub fn disconnect(&mut self, reason: u32, text: &'static core::ffi::CStr) {
        unsafe { ssh_disconnect(&mut self.inner.t, reason, text.as_ptr()) }
    }

    // ---- login ----

    /// Ask for the login service, then for the methods the server offers this user (comma-separated).
    pub fn auth_methods(&mut self, user: &str) -> Result<String, Auth> {
        let user = cstr(user.as_bytes()).ok_or(Auth::Denied)?;
        let mut methods = [0u8; 128];
        let t = &mut self.inner.t;
        if !unsafe { ssh_auth_start(t) } {
            return Err(Auth::Lost);
        }
        match unsafe { ssh_auth_none(t, user.as_ptr() as *const c_char, methods.as_mut_ptr() as *mut c_char, methods.len() as c_int) } {
            0 => Ok(text_of(&methods)),
            1 => Err(Auth::Ok), // a server that lets everybody in
            _ => Err(Auth::Lost),
        }
    }

    pub fn auth_password(&mut self, user: &str, password: &Secret) -> Auth {
        let (Some(user), Some(pw)) = (cstr(user.as_bytes()), cstr(password.bytes()).map(Secret::new)) else {
            return Auth::Denied;
        };
        auth_of(unsafe { ssh_auth_password(&mut self.inner.t, user.as_ptr() as *const c_char, pw.0.as_ptr() as *const c_char) })
    }

    /// `sk`: the 64-byte secret key from `parse_private_key`.
    pub fn auth_key(&mut self, user: &str, sk: &Secret, pk: &[u8; 32]) -> Auth {
        let Some(user) = cstr(user.as_bytes()) else {
            return Auth::Denied;
        };
        if sk.0.len() != 64 {
            return Auth::Denied;
        }
        auth_of(unsafe { ssh_auth_pubkey(&mut self.inner.t, user.as_ptr() as *const c_char, sk.0.as_ptr(), pk.as_ptr()) })
    }

    // ---- the session channel ----

    /// Receive and handle at most one packet; channel data goes to `sink` (the flag: it is the other
    /// side's stderr). 1 = a packet was handled, 0 = nothing arrived, -1 = the connection is closed.
    pub fn poll(&mut self, wait: bool, sink: Sink) -> i32 {
        let mut sink = sink;
        let conn = &mut self.inner.conn;
        if conn.t.is_null() {
            return -1;
        }
        conn.ctx = &mut sink as *mut Sink as *mut c_void;
        let r = unsafe { ssh_conn_poll(conn, wait) };
        conn.ctx = core::ptr::null_mut();
        r
    }

    /// Open the session channel (after login). `window`: how much the other side may send ahead.
    pub fn open_channel(&mut self, window: u32, sink: Sink) -> bool {
        let mut sink = sink;
        let inner = &mut *self.inner;
        unsafe {
            ssh_conn_init(&mut inner.conn, &mut inner.t, &OPS.0, core::ptr::null_mut(), window);
            inner.ch = ssh_chan_open(&mut inner.conn);
        }
        if inner.ch < 0 {
            return false;
        }
        while self.chan().state == SSH_CH_OPENING {
            if self.poll(true, &mut sink) < 0 {
                return false;
            }
        }
        self.chan().state == SSH_CH_OPEN
    }

    fn chan(&self) -> &Chan {
        &self.inner.conn.ch[self.inner.ch.max(0) as usize]
    }

    /// Send a channel request ("pty-req", "shell", "exec", "window-change", ...) with its type-specific
    /// part. With `want_reply` it waits for the answer and returns it; without, true means "sent".
    pub fn request(&mut self, kind: &'static core::ffi::CStr, want_reply: bool, extra: &[u8], sink: Sink) -> bool {
        let mut sink = sink;
        let inner = &mut *self.inner;
        if inner.ch < 0
            || !unsafe { ssh_chan_request(&mut inner.conn, inner.ch, kind.as_ptr(), want_reply, extra.as_ptr() as *const c_void, extra.len() as c_int) }
        {
            return false;
        }
        if !want_reply {
            return true;
        }
        while self.chan().state == SSH_CH_OPEN && self.chan().reply == 0 {
            if self.poll(true, &mut sink) < 0 {
                return false;
            }
        }
        self.chan().state == SSH_CH_OPEN && self.chan().reply > 0
    }

    /// The channel exists and is not closed.
    pub fn channel_open(&self) -> bool {
        self.inner.ch >= 0 && self.chan().state == SSH_CH_OPEN
    }

    /// How many bytes `write` would take now (0: the other side's window is full, or a key exchange runs).
    pub fn write_room(&self) -> usize {
        if !self.channel_open() || !self.can_send() {
            return 0;
        }
        (self.chan().remote_window.min(self.chan().remote_max) as usize).min(CHAN_WRITE)
    }

    /// Send channel data: how many bytes were taken (possibly 0), or None when the channel is gone.
    pub fn write(&mut self, data: &[u8]) -> Option<usize> {
        let inner = &mut *self.inner;
        if inner.ch < 0 {
            return None;
        }
        let n = unsafe { ssh_chan_write(&mut inner.conn, inner.ch, data.as_ptr() as *const c_void, data.len() as c_int, false) };
        if n < 0 {
            None
        } else {
            Some(n as usize)
        }
    }

    /// No more input for the other side's program.
    pub fn send_eof(&mut self) {
        let inner = &mut *self.inner;
        if inner.ch >= 0 {
            unsafe { ssh_chan_eof(&mut inner.conn, inner.ch) };
        }
    }

    /// The exit status the other side reported for its program, if it did.
    pub fn exit_status(&self) -> Option<u32> {
        if self.inner.ch >= 0 && self.chan().has_exit {
            Some(self.chan().exit_status)
        } else {
            None
        }
    }

    /// Dead peer detection, to be called regularly: after `idle_ms` of silence the other side is asked
    /// whether it is there; false when `max` such questions in a row stayed unanswered.
    pub fn alive(&mut self, idle_ms: u32, max: i32) -> bool {
        let conn = &mut self.inner.conn;
        conn.t.is_null() || unsafe { ssh_conn_alive(conn, idle_ms, max) }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe { ssh_wipe(&mut self.inner.t) } // keys and packet buffers
    }
}

/// Pieces of a channel request, in SSH's wire format.
pub fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}
pub fn put_string(out: &mut Vec<u8>, s: &[u8]) {
    put_u32(out, s.len() as u32);
    out.extend_from_slice(s);
}
