//! The firewall as System Settings shows and changes it (include/netapi.h). The system answers that app only.
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_int;

const MAX_RULES: usize = 32;
const MAX_PORTS: usize = 32;

#[repr(C)]
#[derive(Clone, Copy)]
struct RawRule {
    allow: u8,
    proto: u8,
    from: u8,
    bits: u8,
    port: u16,
    pad: u16,
    addr: u32,
    name: [u8; 32],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RawPort {
    name: [u8; 32],
    port: u16,
    proto: u8,
    any_source: u8,
    app: u8,
    pad: [u8; 3],
}

#[repr(C)]
struct RawConfig {
    enabled: u8,
    nrules: u8,
    pad: [u8; 2],
    rules: [RawRule; MAX_RULES],
}

#[repr(C)]
struct RawView {
    config: RawConfig,
    dropped: u32,
    nports: u32,
    ports: [RawPort; MAX_PORTS],
}

// the sizes of include/netapi.h: the system reads and writes whole structs
const _: () = assert!(core::mem::size_of::<RawConfig>() == 4 + 44 * MAX_RULES);
const _: () = assert!(core::mem::size_of::<RawView>() == 4 + 44 * MAX_RULES + 8 + 40 * MAX_PORTS);

extern "C" {
    fn c3_fw_get(out: *mut RawView) -> c_int;
    fn c3_fw_set(config: *const RawConfig) -> c_int;
    fn c3_fw_revoke(app: *const u8) -> c_int;
    fn c3_fw_service_alias(word: *const u8) -> *const u8;
}

/// Who a rule is about.
#[derive(Clone, PartialEq)]
pub enum Source {
    Anywhere,
    Local,
    /// An IPv4 address or network: the address with its first number highest, and the prefix length.
    Address(u32, u8),
}

#[derive(Clone, PartialEq)]
pub struct Rule {
    pub allow: bool,
    pub from: Source,
    /// 0: any port, or the port of the service `name`.
    pub port: u16,
    pub name: String,
    /// 0 any, 6 TCP, 17 UDP.
    pub proto: u8,
}

pub struct OpenPort {
    pub name: String,
    pub port: u16,
    pub proto: u8,
    pub any_source: bool,
    /// An app's port, which can be revoked.
    pub app: bool,
}

pub struct View {
    pub enabled: bool,
    pub rules: Vec<Rule>,
    pub dropped: u32,
    pub ports: Vec<OpenPort>,
}

fn text(b: &[u8; 32]) -> String {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..n]).into_owned()
}

/// The switch, the rules, the refused count and the open ports.
pub fn view() -> Option<View> {
    let mut raw = alloc::boxed::Box::new(unsafe { core::mem::zeroed::<RawView>() });
    if unsafe { c3_fw_get(&mut *raw) } != 0 {
        return None;
    }
    let rules = raw.config.rules[..(raw.config.nrules as usize).min(MAX_RULES)]
        .iter()
        .map(|r| Rule {
            allow: r.allow != 0,
            from: match r.from {
                1 => Source::Local,
                2 => Source::Address(r.addr, r.bits),
                _ => Source::Anywhere,
            },
            port: r.port,
            name: text(&r.name),
            proto: r.proto,
        })
        .collect();
    let ports = raw.ports[..(raw.nports as usize).min(MAX_PORTS)]
        .iter()
        .map(|p| OpenPort { name: text(&p.name), port: p.port, proto: p.proto, any_source: p.any_source != 0, app: p.app != 0 })
        .collect();
    Some(View { enabled: raw.config.enabled != 0, rules, dropped: raw.dropped, ports })
}

/// Saves the switch and the rules. An administrator must have agreed just before
/// (`sys::admin_request("firewall", "rules")`). False: not saved.
pub fn apply(enabled: bool, rules: &[Rule]) -> bool {
    if rules.len() > MAX_RULES {
        return false;
    }
    let mut raw = alloc::boxed::Box::new(unsafe { core::mem::zeroed::<RawConfig>() });
    raw.enabled = enabled as u8;
    raw.nrules = rules.len() as u8;
    for (out, r) in raw.rules.iter_mut().zip(rules) {
        out.allow = r.allow as u8;
        out.proto = r.proto;
        out.port = r.port;
        (out.from, out.addr, out.bits) = match r.from {
            Source::Anywhere => (0, 0, 0),
            Source::Local => (1, 0, 0),
            Source::Address(a, bits) => (2, a, bits),
        };
        let n = r.name.len().min(31);
        out.name[..n].copy_from_slice(&r.name.as_bytes()[..n]);
    }
    unsafe { c3_fw_set(&*raw) == 0 }
}

/// The service a typed word stands for ("ssh" is "sshd"), else the word itself.
pub fn service_alias(word: &str) -> String {
    let mut z = Vec::from(word.as_bytes());
    z.push(0);
    // the system answers with a string of its own table or with the one it was given: both end in a NUL
    let name = unsafe { core::ffi::CStr::from_ptr(c3_fw_service_alias(z.as_ptr()).cast()) };
    String::from_utf8_lossy(name.to_bytes()).into_owned()
}

/// Closes the ports of an app and forgets that the user let it open them.
pub fn revoke(app: &str) -> bool {
    let mut id = Vec::from(app.as_bytes());
    id.push(0);
    unsafe { c3_fw_revoke(id.as_ptr()) == 0 }
}

pub const MAX: usize = MAX_RULES;
