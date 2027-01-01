//! Bluetooth for System Settings: the adapter, the paired devices and the ones nearby, and the requests
//! that change them (include/bt_service.h). Only System Settings may make these calls.

use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_int;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Target {
    /// 0 a public address, 1 a random one
    pub addr_type: u8,
    pub addr: [u8; 6],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RawDevice {
    id: Target,
    kind: u8,
    state: u8,
    name: [u8; 33],
}

#[repr(C)]
struct RawStatus {
    state: u8,
    ndevices: u8,
    nnearby: u8,
    pairing: u8,
    passkey: u32,
    version: u32,
    pair: RawDevice,
    devices: [RawDevice; 8],
    nearby: [RawDevice; 8],
}

// struct c3_bt_device and c3_bt_status of include/bt_service.h, which asserts the same sizes
const _: () = assert!(core::mem::size_of::<RawDevice>() == 42);
const _: () = assert!(core::mem::size_of::<RawStatus>() == 728);

extern "C" {
    fn c3_bt_status(out: *mut RawStatus) -> c_int;
    fn c3_bt_request(op: c_int, t: *const Target) -> c_int;
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Adapter {
    None,
    Off,
    Starting,
    On,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Other,
    Keyboard,
    Mouse,
    Audio,
    Phone,
}

impl Kind {
    /// The word System Settings shows in the Type column.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Other => "Other",
            Kind::Keyboard => "Keyboard",
            Kind::Mouse => "Mouse",
            Kind::Audio => "Audio",
            Kind::Phone => "Phone",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Idle,
    Connecting,
    Connected,
    Unreachable,
}

#[derive(Clone)]
pub struct Device {
    pub id: Target,
    pub kind: Kind,
    pub link: Link,
    pub name: String,
}

#[derive(Clone)]
pub struct Status {
    pub adapter: Adapter,
    pub version: u32,
    pub paired: Vec<Device>,
    pub nearby: Vec<Device>,
    /// The device being paired, and the passkey to type on it once there is one.
    pub pairing: Option<(Device, Option<u32>)>,
}

fn device(r: &RawDevice) -> Device {
    let n = r.name.iter().position(|&c| c == 0).unwrap_or(r.name.len());
    Device {
        id: r.id,
        kind: match r.kind {
            1 => Kind::Keyboard,
            2 => Kind::Mouse,
            3 => Kind::Audio,
            4 => Kind::Phone,
            _ => Kind::Other,
        },
        link: match r.state {
            1 => Link::Connecting,
            2 => Link::Connected,
            3 => Link::Unreachable,
            _ => Link::Idle,
        },
        name: String::from_utf8_lossy(&r.name[..n]).into_owned(),
    }
}

/// The state of Bluetooth now; None when this program may not ask.
pub fn status() -> Option<Status> {
    let mut r: RawStatus = unsafe { core::mem::zeroed() };
    if unsafe { c3_bt_status(&mut r) } != 0 {
        return None;
    }
    let devices = r.ndevices.min(8) as usize;
    let nearby = r.nnearby.min(8) as usize;
    Some(Status {
        adapter: match r.state {
            1 => Adapter::Off,
            2 => Adapter::Starting,
            3 => Adapter::On,
            4 => Adapter::Failed,
            _ => Adapter::None,
        },
        version: r.version,
        paired: r.devices[..devices].iter().map(device).collect(),
        nearby: r.nearby[..nearby].iter().map(device).collect(),
        pairing: match r.pairing {
            0 => None,
            p => Some((device(&r.pair), if p == 2 { Some(r.passkey) } else { None })),
        },
    })
}

fn request(op: c_int, t: Option<&Target>) -> bool {
    unsafe { c3_bt_request(op, t.map_or(core::ptr::null(), |t| t as *const Target)) == 0 }
}

/// Switch Bluetooth on or off; it stays so across restarts.
pub fn set_on(on: bool) -> bool {
    request(if on { 1 } else { 2 }, None)
}
/// Look for devices to pair for a few seconds; asked again every second while they are shown.
pub fn scan() -> bool {
    request(3, None)
}
pub fn connect(t: &Target) -> bool {
    request(4, Some(t))
}
pub fn disconnect(t: &Target) -> bool {
    request(5, Some(t))
}
/// Pair with a device nearby; its passkey, if it needs one, shows in the status.
pub fn pair(t: &Target) -> bool {
    request(6, Some(t))
}
/// End the pairing under way.
pub fn cancel() -> bool {
    request(7, None)
}
/// Delete a paired device and its keys.
pub fn forget(t: &Target) -> bool {
    request(8, Some(t))
}
