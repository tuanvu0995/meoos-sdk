//! Wi-Fi as System Settings shows and changes it (include/netapi.h, docs/wifi.md). The system answers that app
//! only. Joining takes a while: `join` starts it and `status` tells how it went.
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_int;

const NETWORKS: usize = 32;

#[repr(C)]
struct RawStatus {
    state: u8,
    error: u8,
    scanning: u8,
    ssid_len: u8,
    ssid: [u8; 32],
    rssi: i8,
    pad: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RawNetwork {
    ssid: [u8; 32],
    ssid_len: u8,
    rssi: i8,
    channel: u8,
    security: u8,
    known: u8,
    connected: u8,
    pad: [u8; 2],
}

#[repr(C)]
struct RawJoin {
    ssid: [u8; 32],
    ssid_len: u8,
    pad: [u8; 3],
    password: [u8; 64],
}

// the sizes of include/netapi.h: the system reads and writes whole structs
const _: () = assert!(core::mem::size_of::<RawStatus>() == 40);
const _: () = assert!(core::mem::size_of::<RawNetwork>() == 40);
const _: () = assert!(core::mem::size_of::<RawJoin>() == 100);

extern "C" {
    fn c3_wifi_status(out: *mut RawStatus) -> c_int;
    fn c3_wifi_scan() -> c_int;
    fn c3_wifi_list(out: *mut RawNetwork, max: c_int) -> c_int;
    fn c3_wifi_join(input: *const RawJoin) -> c_int;
    fn c3_wifi_leave() -> c_int;
    fn c3_wifi_forget(ssid: *const u8, len: c_int) -> c_int;
}

#[derive(Clone, Copy, PartialEq)]
pub enum State {
    /// No adapter.
    None,
    Starting,
    /// The adapter did not start.
    Failed,
    /// On, not joined.
    Idle,
    Joining,
    Connected,
    /// Switched off (the setting `wifi.on`).
    Off,
}

/// Why the last join did not work.
#[derive(Clone, Copy, PartialEq)]
pub enum Error {
    None,
    NotFound,
    Unsupported,
    Password,
    Timeout,
    Refused,
    Adapter,
}

pub struct Status {
    pub state: State,
    pub error: Error,
    pub scanning: bool,
    /// The network joined, being joined, or the last that failed.
    pub ssid: String,
    pub rssi: i8,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Security {
    Open,
    Wpa2,
    /// WPA3 (SAE): seen, not joined yet.
    Wpa3,
    /// Anything else this system cannot join.
    Other,
}

#[derive(Clone)]
pub struct Network {
    pub ssid: String,
    pub rssi: i8,
    pub channel: u8,
    pub security: Security,
    /// Its password is remembered.
    pub known: bool,
    pub connected: bool,
}

fn text(b: &[u8], len: u8) -> String {
    String::from_utf8_lossy(&b[..(len as usize).min(b.len())]).into_owned()
}

pub fn status() -> Status {
    let mut raw = unsafe { core::mem::zeroed::<RawStatus>() };
    if unsafe { c3_wifi_status(&mut raw) } != 0 {
        raw.state = 0;
    }
    let state = match raw.state {
        1 => State::Starting,
        2 => State::Failed,
        3 => State::Idle,
        4 => State::Joining,
        5 => State::Connected,
        6 => State::Off,
        _ => State::None,
    };
    let error = match raw.error {
        0 => Error::None,
        1 => Error::NotFound,
        2 => Error::Unsupported,
        3 => Error::Password,
        4 => Error::Timeout,
        5 => Error::Refused,
        _ => Error::Adapter,
    };
    Status { state, error, scanning: raw.scanning != 0, ssid: text(&raw.ssid, raw.ssid_len), rssi: raw.rssi }
}

/// The networks in range, strongest first (named ones only).
pub fn networks() -> Vec<Network> {
    let mut raw = alloc::boxed::Box::new(unsafe { core::mem::zeroed::<[RawNetwork; NETWORKS]>() });
    let n = unsafe { c3_wifi_list(raw.as_mut_ptr(), NETWORKS as c_int) };
    raw[..(n.max(0) as usize).min(NETWORKS)]
        .iter()
        .map(|r| Network {
            ssid: text(&r.ssid, r.ssid_len),
            rssi: r.rssi,
            channel: r.channel,
            security: match r.security {
                0 => Security::Open,
                1 => Security::Wpa2,
                3 => Security::Wpa3,
                _ => Security::Other,
            },
            known: r.known != 0,
            connected: r.connected != 0,
        })
        .collect()
}

/// Look for networks again; the list fills in over a few seconds.
pub fn scan() -> bool {
    unsafe { c3_wifi_scan() == 0 }
}

/// Start joining `ssid`; an empty password: the remembered one, or none for an open network. False: refused at
/// once (no adapter, switched off, a name or password too long).
pub fn join(ssid: &str, password: &str) -> bool {
    if ssid.is_empty() || ssid.len() > 32 || password.len() > 63 {
        return false;
    }
    let mut raw = alloc::boxed::Box::new(unsafe { core::mem::zeroed::<RawJoin>() });
    raw.ssid[..ssid.len()].copy_from_slice(ssid.as_bytes());
    raw.ssid_len = ssid.len() as u8;
    raw.password[..password.len()].copy_from_slice(password.as_bytes());
    let ok = unsafe { c3_wifi_join(&*raw) == 0 };
    for b in raw.password.iter_mut() {
        unsafe { core::ptr::write_volatile(b, 0) };
    }
    ok
}

/// Leave the network joined, and join nothing by itself until the next join.
pub fn leave() -> bool {
    unsafe { c3_wifi_leave() == 0 }
}

/// Forget a remembered network, and leave it if it is joined.
pub fn forget(ssid: &str) -> bool {
    unsafe { c3_wifi_forget(ssid.as_ptr(), ssid.len() as c_int) == 0 }
}
