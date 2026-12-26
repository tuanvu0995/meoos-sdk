//! Network: interface status (include/netinfo.h), name resolution, TCP and UDP sockets.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{c_int, c_void};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Counters {
    pub rx_packets: u64,
    pub rx_bytes: u64,
    pub tx_packets: u64,
    pub tx_bytes: u64,
    pub rx_dropped: u32,
    pub tx_dropped: u32,
}

/// Mirrors `struct net_info`. Addresses are IPv4 in network byte order.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct RawInfo {
    name: [u8; 8],
    driver: [u8; 24],
    kind: u32,
    flags: u32,
    mtu: u32,
    mac: [u8; 6],
    pad: [u8; 2],
    ip: u32,
    netmask: u32,
    gateway: u32,
    dns: [u32; 2],
    counters: Counters,
    ssid: [u8; 33],
    rssi: i8,
    channel: u8,
    security: u8,
    link_mbps: u32,
}

// struct net_info of include/netinfo.h, which asserts the same size. The system writes the whole struct.
const _: () = assert!(core::mem::size_of::<RawInfo>() == 152);

extern "C" {
    fn net_info(index: c_int, out: *mut RawInfo) -> c_int;
    fn c3_inbound_allow(port: u16, proto: c_int, scope: c_int) -> c_int;
    fn c3_inbound_close(port: u16, proto: c_int) -> c_int;
    fn net_status_flags() -> u32;
}

const NET_UP: u32 = 1;
const NET_LINK: u32 = 2;
const NET_DHCP: u32 = 4;
const NET_DEFAULT: u32 = 16;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Other,
    Ethernet,
    Wifi,
}

#[derive(Clone)]
pub struct Interface {
    pub name: String,
    pub driver: String,
    pub kind: Kind,
    pub up: bool,
    /// Carrier: cable plugged in, or associated with an access point.
    pub link: bool,
    pub dhcp: bool,
    /// The default route goes through this interface.
    pub default_route: bool,
    pub mtu: u32,
    pub mac: [u8; 6],
    pub ip: [u8; 4],
    pub netmask: [u8; 4],
    pub gateway: [u8; 4],
    /// System-wide DNS servers (the same for every interface).
    pub dns: Vec<[u8; 4]>,
    pub counters: Counters,
    /// Wi-Fi only: empty / 0 otherwise.
    pub ssid: String,
    pub rssi: i32,
    pub channel: u32,
    pub security: u32,
    /// 0 = unknown
    pub link_mbps: u32,
}

fn cstr(b: &[u8]) -> String {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..n]).into_owned()
}

impl Interface {
    pub fn has_address(&self) -> bool {
        self.ip != [0; 4]
    }
    pub fn mac_text(&self) -> String {
        let m = self.mac;
        format!("{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", m[0], m[1], m[2], m[3], m[4], m[5])
    }
}

/// An IPv4 address as text, for example `10.0.2.15`.
pub fn ip_text(a: [u8; 4]) -> String {
    format!("{}.{}.{}.{}", a[0], a[1], a[2], a[3])
}

/// All network interfaces, in the order they were registered.
pub fn interfaces() -> Vec<Interface> {
    let mut v = Vec::new();
    for i in 0..8 {
        let mut r: RawInfo = unsafe { core::mem::zeroed() };
        if unsafe { net_info(i, &mut r) } != 0 {
            break;
        }
        v.push(Interface {
            name: cstr(&r.name),
            driver: cstr(&r.driver),
            kind: match r.kind {
                1 => Kind::Ethernet,
                2 => Kind::Wifi,
                _ => Kind::Other,
            },
            up: r.flags & NET_UP != 0,
            link: r.flags & NET_LINK != 0,
            dhcp: r.flags & NET_DHCP != 0,
            default_route: r.flags & NET_DEFAULT != 0,
            mtu: r.mtu,
            mac: r.mac,
            ip: r.ip.to_ne_bytes(),
            netmask: r.netmask.to_ne_bytes(),
            gateway: r.gateway.to_ne_bytes(),
            dns: r.dns.iter().filter(|&&d| d != 0).map(|d| d.to_ne_bytes()).collect(),
            counters: r.counters,
            ssid: cstr(&r.ssid),
            rssi: r.rssi as i32,
            channel: r.channel as u32,
            security: r.security as u32,
            link_mbps: r.link_mbps,
        });
    }
    v
}

/// Same as `crate::random::fill` (kept here for callers that already use it).
pub use crate::random::fill as random;

// ---------------------------------------------------------------------------------------------
// Sockets (IPv4): name resolution, TCP streams and UDP sockets on the kernel's TCP/IP stack.
// ---------------------------------------------------------------------------------------------

// include/netapi.h: the same functions whether the app is linked into the kernel or runs as a process.
// Results are 0 / a count or a negative errno; addresses are in network byte order, ports in host order.
extern "C" {
    fn c3_socket(kind: c_int) -> c_int;
    fn c3_connect(fd: c_int, ip: u32, port: u16) -> c_int;
    fn c3_bind(fd: c_int, ip: u32, port: u16) -> c_int;
    fn c3_send(fd: c_int, data: *const c_void, n: usize) -> c_int;
    fn c3_recv(fd: c_int, buf: *mut c_void, n: usize) -> c_int;
    fn c3_sendto(fd: c_int, data: *const c_void, n: usize, ip: u32, port: u16) -> c_int;
    fn c3_recvfrom(fd: c_int, buf: *mut c_void, n: usize, ip: *mut u32, port: *mut u16) -> c_int;
    fn c3_sock_timeout(fd: c_int, ms: u32) -> c_int;
    fn c3_shutdown(fd: c_int, how: c_int) -> c_int;
    fn c3_sock_close(fd: c_int) -> c_int;
    fn c3_resolve(host: *const core::ffi::c_char, ip: *mut u32) -> c_int;
    #[cfg(not(feature = "kernel-apps"))]
    fn c3_sock_nonblock(fd: c_int, on: c_int) -> c_int;
}

const SOCK_STREAM: c_int = 1;
const SOCK_DGRAM: c_int = 2;
const EAGAIN: c_int = 11;
const EADDRINUSE: c_int = 98;
const EINPROGRESS: c_int = 115;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetError {
    /// The host name could not be resolved (no DNS answer, or no network).
    Resolve,
    /// No socket could be opened (too many open, or out of memory).
    NoSocket,
    /// The other side refused, did not answer, or is unreachable.
    Connect,
    /// Nothing arrived / nothing could be sent within the timeout set with `set_timeout`.
    Timeout,
    /// The port is taken by another program. Ask for a free one.
    PortInUse,
    /// Any other failure; the value is the kernel's errno.
    Io(i32),
}

fn error(code: c_int) -> NetError {
    match -code {
        EAGAIN => NetError::Timeout,
        EADDRINUSE => NetError::PortInUse,
        e => NetError::Io(e),
    }
}

fn count(r: c_int) -> Result<usize, NetError> {
    if r < 0 {
        Err(error(r))
    } else {
        Ok(r as usize)
    }
}

/// Bits of `status_flags()` (include/netinfo.h, NET_ST_*).
pub const ST_PRESENT: u32 = 1;
pub const ST_LINK: u32 = 2;
pub const ST_ONLINE: u32 = 4;
pub const ST_ETHERNET: u32 = 8;
pub const ST_WIFI: u32 = 16;
pub const ST_DHCP: u32 = 32;

/// The network at a glance, for status displays: one word the network layer keeps current. Reading it
/// takes no lock and never waits, unlike `interfaces()`, so it is the call for anything drawn every frame
/// or every second. Bits: `ST_*`; bits 8 to 15: the `Kind` number of the interface with the default route.
pub fn status_flags() -> u32 {
    unsafe { net_status_flags() }
}

/// Some interface is up, has a carrier and has an IPv4 address. Not a promise that the Internet answers.
pub fn online() -> bool {
    status_flags() & ST_ONLINE != 0
}

/// IPv4 address of a host: a dotted quad is parsed, anything else is asked from the DNS server the
/// network configuration supplied. Waits for the answer (a few seconds at most).
pub fn resolve(host: &str) -> Option<[u8; 4]> {
    lookup(host).ok()
}

/// [`resolve`], saying why not: `Io(1)` or `Io(13)` when the program may not use the network, else `Resolve`.
pub fn lookup(host: &str) -> Result<[u8; 4], NetError> {
    let mut name = Vec::from(host.as_bytes());
    name.push(0);
    let mut addr = 0u32;
    match -unsafe { c3_resolve(name.as_ptr() as *const core::ffi::c_char, &mut addr) } {
        0 => Ok(addr.to_ne_bytes()),
        e @ (1 | 13) => Err(NetError::Io(e)),
        _ => Err(NetError::Resolve),
    }
}

/// A TCP connection. Closed when dropped.
pub struct TcpStream {
    fd: c_int,
}

impl TcpStream {
    /// Resolve `host` and connect. Blocks until connected or failed (about 36 s if nobody answers).
    pub fn connect(host: &str, port: u16) -> Result<TcpStream, NetError> {
        TcpStream::connect_ip(resolve(host).ok_or(NetError::Resolve)?, port)
    }

    /// `connect` to an address that is already known.
    pub fn connect_ip(ip: [u8; 4], port: u16) -> Result<TcpStream, NetError> {
        TcpStream::connect_within(ip, port, 0)
    }

    /// `connect_ip` that gives up after `ms` with `NetError::Timeout` (0 = the system's limit). The limit stays
    /// on the stream, as after `set_timeout(ms)`.
    pub fn connect_within(ip: [u8; 4], port: u16, ms: u32) -> Result<TcpStream, NetError> {
        let fd = unsafe { c3_socket(SOCK_STREAM) };
        if fd < 0 {
            return Err(NetError::NoSocket);
        }
        let s = TcpStream { fd }; // closes the socket if connecting fails
        if ms > 0 {
            s.set_timeout(ms);
        }
        match unsafe { c3_connect(fd, u32::from_ne_bytes(ip), port) } {
            0 => Ok(s),
            r if r == -EINPROGRESS => Err(NetError::Timeout),
            _ => Err(NetError::Connect),
        }
    }

    /// Connect, waiting at most `ms` milliseconds (`NetError::Timeout`). 0, and any value above the TCP
    /// stack's own limit of about 10 s, waits as long as the stack does. `Io(1)` or `Io(13)` when the program
    /// may not use the network.
    #[cfg(not(feature = "kernel-apps"))]
    pub fn connect_timeout(ip: [u8; 4], port: u16, ms: u32) -> Result<TcpStream, NetError> {
        let fd = unsafe { c3_socket(SOCK_STREAM) };
        if fd < 0 {
            return Err(match -fd {
                e @ (1 | 13) => NetError::Io(e),
                _ => NetError::NoSocket,
            });
        }
        let s = TcpStream { fd }; // closes the socket if connecting fails
        if ms != 0 && unsafe { c3_sock_nonblock(fd, 1) } != 0 {
            return Err(NetError::Connect);
        }
        match unsafe { c3_connect(fd, u32::from_ne_bytes(ip), port) } {
            0 => {}
            r if r == -EINPROGRESS && ms != 0 => {
                let mut poll = crate::poll::Poll::new();
                let i = poll.add(&s, crate::poll::OUT);
                if poll.wait(Some(ms)).map_err(|e| NetError::Io(e.errno()))? == 0 {
                    return Err(NetError::Timeout);
                }
                if poll.ready(i) & (crate::poll::ERR | crate::poll::HUP) != 0 {
                    return Err(NetError::Connect);
                }
            }
            _ => return Err(NetError::Connect),
        }
        if ms != 0 && unsafe { c3_sock_nonblock(fd, 0) } != 0 {
            return Err(NetError::Connect);
        }
        Ok(s)
    }

    /// Longest time `read` and `write` may wait; 0 = wait forever (the default).
    pub fn set_timeout(&self, ms: u32) {
        unsafe { c3_sock_timeout(self.fd, ms) };
    }

    /// Receive up to `buf.len()` bytes; waits for at least one. `Ok(0)` means the other side closed.
    pub fn read(&self, buf: &mut [u8]) -> Result<usize, NetError> {
        count(unsafe { c3_recv(self.fd, buf.as_mut_ptr() as *mut c_void, buf.len()) })
    }

    /// Send some of `data`; returns how many bytes were taken.
    pub fn write(&self, data: &[u8]) -> Result<usize, NetError> {
        count(unsafe { c3_send(self.fd, data.as_ptr() as *const c_void, data.len()) })
    }

    /// Sends all of `data`.
    pub fn write_all(&self, mut data: &[u8]) -> Result<(), NetError> {
        while !data.is_empty() {
            let n = self.write(data)?;
            data = &data[n..];
        }
        Ok(())
    }

    /// Give up ownership: the socket's number, for code that talks to the C side (the SSH library). The
    /// socket stays open until it is turned back into a `TcpStream` with `from_raw_fd` and dropped.
    ///
    /// SDK: hidden
    pub fn into_raw_fd(self) -> i32 {
        let fd = self.fd;
        core::mem::forget(self);
        fd
    }

    /// # Safety
    /// `fd` must come from `into_raw_fd` and must not be used again afterwards.
    ///
    /// SDK: hidden
    pub unsafe fn from_raw_fd(fd: i32) -> TcpStream {
        TcpStream { fd }
    }

    /// Tell the other side that nothing more will be sent; reading still works.
    pub fn shutdown_write(&self) {
        unsafe { c3_shutdown(self.fd, 1) };
    }
}

#[cfg(not(feature = "kernel-apps"))]
impl crate::poll::Pollable for TcpStream {
    fn poll_fd(&self) -> c_int {
        self.fd
    }
}

impl Drop for TcpStream {
    fn drop(&mut self) {
        unsafe { c3_sock_close(self.fd) };
    }
}

/// A UDP socket. Closed when dropped.
pub struct UdpSocket {
    fd: c_int,
}

impl UdpSocket {
    /// `port` 0 lets the system pick a free port. A chosen port makes a server: the app needs `net-listen`, and a
    /// third-party app must have opened that port with `allow_inbound` first.
    pub fn bind(port: u16) -> Result<UdpSocket, NetError> {
        let fd = unsafe { c3_socket(SOCK_DGRAM) };
        if fd < 0 {
            return Err(NetError::NoSocket);
        }
        let s = UdpSocket { fd };
        let r = unsafe { c3_bind(fd, 0, port) };
        if r != 0 {
            return Err(error(r));
        }
        Ok(s)
    }

    /// Longest time a send or receive may wait; 0 = wait forever.
    pub fn set_timeout(&self, ms: u32) {
        unsafe { c3_sock_timeout(self.fd, ms) };
    }

    /// Sends one datagram and returns how many bytes of it were taken.
    pub fn send_to(&self, data: &[u8], ip: [u8; 4], port: u16) -> Result<usize, NetError> {
        count(unsafe { c3_sendto(self.fd, data.as_ptr() as *const c_void, data.len(), u32::from_ne_bytes(ip), port) })
    }

    /// One datagram: its length (cut to `buf.len()`), the sender's address and port.
    pub fn recv_from(&self, buf: &mut [u8]) -> Result<(usize, [u8; 4], u16), NetError> {
        let (mut ip, mut port) = (0u32, 0u16);
        let n = count(unsafe { c3_recvfrom(self.fd, buf.as_mut_ptr() as *mut c_void, buf.len(), &mut ip, &mut port) })?;
        Ok((n, ip.to_ne_bytes(), port))
    }
}

impl Drop for UdpSocket {
    fn drop(&mut self) {
        unsafe { c3_sock_close(self.fd) };
    }
}

/// What the port carries.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    Tcp = 6,
    Udp = 17,
}

/// Who may connect to an opened port.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Computers on the same local network.
    Lan = 0,
    /// Anyone. Refused for third-party apps.
    Any = 1,
}

/// Asks the firewall to let others connect to `port`, and returns the port. With `port` 0 a free one is chosen
/// (the one opened for this app before, if it is free); listen on the port returned. The first time, the user is
/// asked and the call waits for the answer. The app needs the `net-listen` permission in its manifest. The port
/// stays open until [`close_inbound`], until the last socket listening on it is closed, or until the app ends.
///
/// `Err(NetError::PortInUse)`: another program has the port; nobody was asked. Any other error: refused (by the
/// user, or because the app may not ask for this).
pub fn allow_inbound(port: u16, protocol: Protocol, scope: Scope) -> Result<u16, NetError> {
    let r = unsafe { c3_inbound_allow(port, protocol as c_int, scope as c_int) };
    if r < 0 {
        Err(error(r))
    } else {
        Ok(r as u16)
    }
}

/// Closes a port opened by [`allow_inbound`]. The user's yes is kept for the next time.
pub fn close_inbound(port: u16, protocol: Protocol) {
    unsafe {
        c3_inbound_close(port, protocol as c_int);
    }
}
