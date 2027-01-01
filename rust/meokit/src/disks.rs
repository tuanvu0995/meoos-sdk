//! The disks of the machine, their partitions, mounting and erasing (include/disk_abi.h). For system programs.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_int;

const MAX_DISKS: usize = 16; // DISKS_MAX of include/disks.h
const MAX_PARTS: usize = 32; // GPT_MAX_PARTS of include/gpt.h
const SYSTEM: u32 = 1;
const EXTERNAL: u32 = 2;
const EJECTED: u32 = 8;
const READONLY_VOLUME: u32 = 1; // C3_VOLUME_READONLY
const MOUNTED: u8 = 1;
const WINDOWS: u8 = 2;
const ENOENT: c_int = -2;

/// struct c3_disk (include/disk_abi.h, which asserts the same size).
#[repr(C)]
#[derive(Clone, Copy)]
struct RawDisk {
    id: u32,
    change: u32,
    sector_size: u32,
    flags: u32,
    size: u64,
    table: u8,
    nparts: u8,
    lock: u8,
    warning: u8,
    bus: u8,
    reserved: [u8; 3],
    serial_tail: [u8; 4],
    name: [u8; 8],
    model: [u8; 48],
}
const _: () = assert!(core::mem::size_of::<RawDisk>() == 96);

/// struct c3_part (include/disk_abi.h).
#[repr(C)]
#[derive(Clone, Copy)]
struct RawPart {
    part: u32,
    fs: u8,
    flags: u8,
    reserved: u16,
    start: u64,
    size: u64,
    kind: [u8; 16],
    name: [u8; 48],
    at: [u8; 48],
}
const _: () = assert!(core::mem::size_of::<RawPart>() == 136);

/// struct c3_disk_job (include/disk_abi.h).
#[repr(C)]
#[derive(Clone, Copy)]
struct RawJob {
    disk: u32,
    running: u8,
    phase: u8,
    reserved: u16,
    error: i32,
    wrote: u32,
}
const _: () = assert!(core::mem::size_of::<RawJob>() == 16);

/// struct c3_volume (include/disk_abi.h).
#[repr(C)]
#[derive(Clone, Copy)]
struct RawVolume {
    disk: u32,
    part: u32,
    flags: u32,
    reserved: u32,
    at: [u8; 48],
}
const _: () = assert!(core::mem::size_of::<RawVolume>() == 64);

/// struct c3_disk_check (include/disk_abi.h).
#[repr(C)]
#[derive(Clone, Copy)]
struct RawCheck {
    state: u8,
    reserved: [u8; 3],
    error: i32,
    nodes: u64,
    blocks: u64,
    bad_nodes: u64,
    bad_blocks: u64,
    at: [u8; 48],
}
const _: () = assert!(core::mem::size_of::<RawCheck>() == 88);

/// struct c3_install (include/disk_abi.h).
#[repr(C)]
#[derive(Clone, Copy)]
struct RawInstall {
    refused: u32,
    change: u32,
    min_bytes: u64,
}
const _: () = assert!(core::mem::size_of::<RawInstall>() == 16);

const REPORT_ROWS: usize = 12;
const REPORT_WIDTH: usize = 64;

/// struct c3_report_row (include/disk_abi.h).
#[repr(C)]
#[derive(Clone, Copy)]
struct RawRow {
    icon: u8,
    label: [u8; 35],
    size: [u8; 12],
}

/// struct c3_disk_report (include/disk_abi.h).
#[repr(C)]
#[derive(Clone, Copy)]
struct RawReport {
    flags: u32,
    nrows: u32,
    warn: [[u8; REPORT_WIDTH]; 2],
    row: [RawRow; REPORT_ROWS],
}
const _: () = assert!(core::mem::size_of::<RawReport>() == 712);
const INSTALL_CHECK: c_int = 0;
const INSTALL_START: c_int = 1;
const INSTALL_RESTART: c_int = 2;
const INSTALL_REPORT: c_int = 3;
const INSTALL_KEEP: c_int = 4;
/// REPORT_KEEP of include/diskreport.h.
const REPORT_KEEP: u32 = 32;

const MAX_VOLUMES: usize = 8; // at least VFS_VOLUMES_MAX of include/vfs.h
const CHECK_START: c_int = 0;
const CHECK_STATE: c_int = 1;
const CHECK_CANCEL: c_int = 2;

extern "C" {
    fn c3_volumes(out: *mut RawVolume, max: c_int) -> c_int;
    fn c3_disk_check(op: c_int, at: *const u8, out: *mut RawCheck) -> c_int;
    fn c3_disks(out: *mut RawDisk, max: c_int) -> c_int;
    fn c3_disk_parts(id: u32, out: *mut RawPart, max: c_int) -> c_int;
    fn c3_disk_mount(id: u32, part: u32) -> c_int;
    fn c3_disk_unmount(id: u32, part: u32) -> c_int;
    fn c3_disk_erase(id: u32, change: u32, label: *const u8) -> c_int;
    fn c3_disk_job(out: *mut RawJob) -> c_int;
    fn c3_disk_install(op: c_int, id: u32, change: u32, out: *mut core::ffi::c_void) -> c_int;
}

/// What is at the start of a disk. `None` does not mean that the disk is blank.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Table {
    Gpt,
    None,
    Mbr,
    Damaged,
    Unsupported,
    Unreadable,
}

/// Why a disk cannot be erased.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lock {
    None,
    System,
    Internal,
    Unreadable,
    ReadOnly,
    /// Writing is not enabled on a real machine yet.
    Machine,
    /// Internal, and which disk the system runs from is not certain.
    NoSystem,
    /// It carries the disk identifier the system was started from.
    Twin,
}

/// What an erase would destroy.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Warning {
    None,
    /// An operating system or boot files.
    System,
    Unreadable,
    /// Damaged or unsupported partitions.
    NotUnderstood,
}

/// How a disk is attached.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bus {
    Virtio,
    Usb,
    Nvme,
    Sata,
}

#[derive(Clone)]
pub struct Disk {
    pub id: u32,
    /// Moves when the contents may have changed; an erase names the value the user saw.
    pub change: u32,
    pub lock: Lock,
    pub warning: Warning,
    pub name: String,
    pub model: String,
    /// The last four characters of the serial number.
    pub serial_tail: String,
    /// Bytes.
    pub size: u64,
    pub system: bool,
    pub external: bool,
    /// Ejected and still plugged in: not to be offered as a drive.
    pub ejected: bool,
    pub bus: Bus,
    pub table: Table,
}

#[derive(Clone)]
pub struct Part {
    pub number: u32,
    /// The GPT name; empty when it has none.
    pub name: String,
    /// Bytes from the start of the disk.
    pub start: u64,
    pub size: u64,
    /// The file system found in it, in words; empty when none is recognised.
    pub fs: &'static str,
    /// Nothing was found at its start: it starts with zeros.
    pub blank: bool,
    /// Windows' boot files or a Windows installation.
    pub windows: bool,
    /// The folder it is mounted on.
    pub mounted: Option<String>,
    /// A SenFS or FAT volume, or contents the scanner does not know, which the system may try to mount.
    pub mountable: bool,
    type_guid: [u8; 16],
}

impl Part {
    /// The GPT type in words, for the types a user is likely to meet.
    pub fn kind(&self) -> &'static str {
        // the first four bytes of the GUID as it lies on the disk
        match [self.type_guid[0], self.type_guid[1], self.type_guid[2], self.type_guid[3]] {
            [0x28, 0x73, 0x2a, 0xc1] => "EFI system",
            [0x16, 0xe3, 0xc9, 0xe3] => "Microsoft reserved",
            [0xa2, 0xa0, 0xd0, 0xeb] => "Basic data",
            [0xa4, 0xbb, 0x94, 0xde] => "Windows recovery",
            [0xaf, 0x3d, 0xc6, 0x0f] => "Linux",
            [0x6d, 0xfd, 0x57, 0x06] => "Linux swap",
            [0xad, 0xb2, 0xb6, 0x44] => "SenFS",
            // the data and reserve partitions of a MeoOS stick (lib/diskscan.c)
            [0x15, 0x3b, 0x44, 0x18] | [0x00, 0x14, 0xbf, 0xc7] => "System",
            _ => "Other",
        }
    }
}

fn text(bytes: &[u8]) -> String {
    let n = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..n]).into()
}

/// The disks; empty when there is none or the caller may not ask.
pub fn list() -> Vec<Disk> {
    let zero = RawDisk { id: 0, change: 0, sector_size: 0, flags: 0, size: 0, table: 0, nparts: 0, lock: 0, warning: 0, bus: 0, reserved: [0; 3], serial_tail: [0; 4], name: [0; 8], model: [0; 48] };
    let mut raw = [zero; MAX_DISKS];
    let n = unsafe { c3_disks(raw.as_mut_ptr(), MAX_DISKS as c_int) };
    raw.iter()
        .take(n.max(0) as usize)
        .map(|d| Disk {
            id: d.id,
            change: d.change,
            lock: match d.lock {
                0 => Lock::None,
                1 => Lock::System,
                2 => Lock::Internal,
                5 => Lock::ReadOnly,
                6 => Lock::Machine,
                7 => Lock::NoSystem,
                8 => Lock::Twin,
                _ => Lock::Unreadable,
            },
            warning: match d.warning {
                0 => Warning::None,
                1 => Warning::System,
                2 => Warning::Unreadable,
                _ => Warning::NotUnderstood,
            },
            name: text(&d.name),
            model: text(&d.model),
            serial_tail: text(&d.serial_tail),
            size: d.size,
            system: d.flags & SYSTEM != 0,
            external: d.flags & EXTERNAL != 0,
            ejected: d.flags & EJECTED != 0,
            bus: match d.bus {
                1 => Bus::Usb,
                2 => Bus::Nvme,
                3 => Bus::Sata,
                _ => Bus::Virtio,
            },
            table: match d.table {
                0 => Table::Gpt,
                1 => Table::None,
                2 => Table::Mbr,
                3 => Table::Damaged,
                4 => Table::Unsupported,
                _ => Table::Unreadable,
            },
        })
        .collect()
}

const FS_NAMES: [&str; 13] = ["", "", "FAT", "NTFS", "BitLocker", "exFAT", "ext", "LUKS", "XFS", "btrfs", "RAID member", "ReFS", "SenFS"];

/// The partitions of a disk; for a file system over the whole disk one entry numbered 0. `None`: it cannot be
/// read or is gone.
pub fn parts(id: u32) -> Option<Vec<Part>> {
    let zero = RawPart { part: 0, fs: 0, flags: 0, reserved: 0, start: 0, size: 0, kind: [0; 16], name: [0; 48], at: [0; 48] };
    let mut raw = [zero; MAX_PARTS];
    let n = unsafe { c3_disk_parts(id, raw.as_mut_ptr(), MAX_PARTS as c_int) };
    if n < 0 {
        return None;
    }
    Some(
        raw.iter()
            .take(n as usize)
            .map(|p| {
                Part {
                    number: p.part,
                    name: text(&p.name),
                    start: p.start,
                    size: p.size,
                    fs: FS_NAMES.get(p.fs as usize).copied().unwrap_or(""),
                    blank: p.fs == 1,
                    windows: p.flags & WINDOWS != 0,
                    mounted: (p.flags & MOUNTED != 0).then(|| text(&p.at)),
                    mountable: p.fs == 12 || p.fs == 2 || (p.part == 0 && p.fs == 0),
                    type_guid: p.kind,
                }
            })
            .collect(),
    )
}

fn checked(r: c_int) -> Result<(), i32> {
    if r < 0 {
        Err(r)
    } else {
        Ok(())
    }
}

/// Mount the SenFS volume of a partition under /volumes. The error is a negative errno.
pub fn mount(id: u32, part: u32) -> Result<(), i32> {
    checked(unsafe { c3_disk_mount(id, part) })
}

/// Eject a mounted volume; -16 while a file or folder of it is in use.
pub fn unmount(id: u32, part: u32) -> Result<(), i32> {
    checked(unsafe { c3_disk_unmount(id, part) })
}

/// The consent to ask for before [`erase`]: `sys::admin_request(erase_action(disk), &erase_target(disk))`.
pub fn erase_action(disk: &Disk) -> &'static str {
    if disk.external {
        "disk-erase"
    } else {
        "disk-erase-internal"
    }
}

/// The target of that consent.
pub fn erase_target(disk: &Disk) -> String {
    format!("d{}.{}", disk.id, disk.change)
}

/// Would the kernel take this as the name of a new volume? The same rule as include/volname.h; the kernel's
/// answer is the one that counts.
pub fn name_ok(name: &str) -> bool {
    (1..=31).contains(&name.len()) && name != "." && name != ".." && !name.chars().any(|c| c == '/' || c.is_control())
}

/// Start erasing a disk into one SenFS volume. For an internal disk the kernel also asks at the machine, and the
/// call returns after the answer. Follow it with [`job`].
pub fn erase(disk: &Disk, label: &str) -> Result<(), i32> {
    let mut l = Vec::from(label.as_bytes());
    l.push(0);
    checked(unsafe { c3_disk_erase(disk.id, disk.change, l.as_ptr()) })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Job {
    pub disk: u32,
    pub running: bool,
    pub phase: u8,
    /// 0 or a negative errno, once it stopped.
    pub error: i32,
    /// Something of the disk was written.
    pub wrote: bool,
}

/// The running or last erase; `None` when there was none.
pub fn job() -> Option<Job> {
    let mut j = RawJob { disk: 0, running: 0, phase: 0, reserved: 0, error: 0, wrote: 0 };
    let r = unsafe { c3_disk_job(&mut j) };
    if r == ENOENT || r < 0 {
        return None;
    }
    Some(Job { disk: j.disk, running: j.running != 0, phase: j.phase, error: j.error, wrote: j.wrote != 0 })
}

/// A mounted volume of another disk than the system's.
#[derive(Clone, Debug)]
pub struct Volume {
    pub disk: u32,
    pub part: u32,
    /// The folder it is mounted on.
    pub at: String,
    /// It takes no writes.
    pub readonly: bool,
}

impl Volume {
    /// Is the absolute path the volume's top folder or below it?
    pub fn holds(&self, path: &str) -> bool {
        path.strip_prefix(self.at.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }
}

/// The mounted volumes of other disks; the system volume, "/", is not among them.
pub fn volumes() -> Vec<Volume> {
    let zero = RawVolume { disk: 0, part: 0, flags: 0, reserved: 0, at: [0; 48] };
    let mut raw = [zero; MAX_VOLUMES];
    let n = unsafe { c3_volumes(raw.as_mut_ptr(), MAX_VOLUMES as c_int) };
    raw.iter().take(n.max(0) as usize).map(|v| Volume { disk: v.disk, part: v.part, readonly: v.flags & READONLY_VOLUME != 0, at: text(&v.at) }).collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CheckState {
    Running,
    Done,
    Cancelled,
    /// A part could not be verified.
    Failed,
}

/// The running or last check of a volume.
#[derive(Clone, Debug)]
pub struct Check {
    pub at: String,
    pub state: CheckState,
    /// Tree nodes and data blocks verified so far.
    pub verified: u64,
    /// Damaged ones among them; nothing is repaired.
    pub damaged: u64,
}

/// Start checking the volume mounted at `at` ("/" or a mount point). Follow it with [`check_state`].
pub fn check(at: &str) -> Result<(), i32> {
    let mut a = Vec::from(at.as_bytes());
    a.push(0);
    checked(unsafe { c3_disk_check(CHECK_START, a.as_ptr(), core::ptr::null_mut()) })
}

pub fn check_cancel() {
    unsafe { c3_disk_check(CHECK_CANCEL, core::ptr::null(), core::ptr::null_mut()) };
}

/// `None` when nothing was checked.
pub fn check_state() -> Option<Check> {
    let mut c = RawCheck { state: 0, reserved: [0; 3], error: 0, nodes: 0, blocks: 0, bad_nodes: 0, bad_blocks: 0, at: [0; 48] };
    if unsafe { c3_disk_check(CHECK_STATE, core::ptr::null(), &mut c) } < 0 {
        return None;
    }
    let state = match c.state {
        1 => CheckState::Running,
        2 => CheckState::Done,
        3 => CheckState::Cancelled,
        _ => CheckState::Failed,
    };
    Some(Check { at: text(&c.at), state, verified: c.nodes + c.blocks, damaged: c.bad_nodes + c.bad_blocks })
}

fn check_install(disk: &Disk) -> Option<RawInstall> {
    let mut out = RawInstall { refused: 0, change: 0, min_bytes: 0 };
    let r = unsafe { c3_disk_install(INSTALL_CHECK, disk.id, disk.change, core::ptr::from_mut(&mut out).cast()) };
    (r >= 0).then_some(out)
}

/// Why the installer cannot write a disk; `None`: it can. What a disk holds is never a reason. For the installer's
/// program only.
pub fn install_refusal(disk: &Disk) -> Option<&'static str> {
    let Some(out) = check_install(disk) else { return Some("It cannot be asked about") };
    // DISK_NO_* of include/disks.h
    Some(match out.refused {
        0 => return None,
        r if r & 2 != 0 => "In use",
        r if r & 4 != 0 => "Eject its volumes",
        r if r & 64 != 0 => "This build cannot write it",
        r if r & 1 != 0 => "It takes no writes",
        r if r & 8 != 0 => "Sectors are not 512 B",
        r if r & 16 != 0 => "Too small",
        _ => "Same as another disk",
    })
}

/// The smallest disk the installer takes, in bytes; 0 when the caller may not ask. For the installer's program only.
pub fn install_minimum(disk: &Disk) -> u64 {
    check_install(disk).map_or(0, |out| out.min_bytes)
}

/// What a row of a [`Report`] stands for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RowKind {
    /// A system, or a set of disks.
    System,
    Volume,
    Encrypted,
    Unknown,
}

/// One thing found on a disk.
#[derive(Clone)]
pub struct Row {
    pub kind: RowKind,
    pub label: String,
    /// "412G used", or the size of the partition.
    pub size: String,
}

/// What is on a disk that is about to be erased.
pub struct Report {
    /// What follows, at most two lines: what is lost on this disk, then a system elsewhere that may stop starting.
    pub warnings: Vec<String>,
    /// The systems, then the volumes by label, then the boot files.
    pub rows: Vec<Row>,
    /// The disk can be reinstalled with its files kept ([`reinstall`]).
    pub keep: bool,
}

/// What an installation onto the disk would erase (include/diskreport.h); `None`: it cannot be told, the disk is
/// gone. For the installer's program only.
pub fn install_report(disk: &Disk) -> Option<Report> {
    let row = RawRow { icon: 0, label: [0; 35], size: [0; 12] };
    let mut out = RawReport { flags: 0, nrows: 0, warn: [[0; REPORT_WIDTH]; 2], row: [row; REPORT_ROWS] };
    let r = unsafe { c3_disk_install(INSTALL_REPORT, disk.id, disk.change, core::ptr::from_mut(&mut out).cast()) };
    (r >= 0).then(|| Report {
        keep: out.flags & REPORT_KEEP != 0,
        warnings: out.warn.iter().map(|w| text(w)).filter(|w| !w.is_empty()).collect(),
        rows: out
            .row
            .iter()
            .take(out.nrows as usize)
            .map(|row| Row {
                kind: match row.icon {
                    0 => RowKind::System,
                    1 => RowKind::Volume,
                    2 => RowKind::Encrypted,
                    _ => RowKind::Unknown,
                },
                label: text(&row.label),
                size: text(&row.size),
            })
            .collect(),
    })
}

/// Erase the disk and install onto it, after the consent `disk-install` with [`erase_target`]. The kernel asks at
/// the machine; the call returns after the answer. Follow it with [`job`]. The error is a negative errno.
pub fn install(disk: &Disk) -> Result<(), i32> {
    checked(unsafe { c3_disk_install(INSTALL_START, disk.id, disk.change, core::ptr::null_mut()) })
}

/// The consent's target of [`reinstall`].
pub fn reinstall_target(disk: &Disk) -> String {
    let mut target = erase_target(disk);
    target.push('k');
    target
}

/// As [`install`] with the files kept, for a disk whose report says so, after the consent `disk-install` with
/// [`reinstall_target`].
pub fn reinstall(disk: &Disk) -> Result<(), i32> {
    checked(unsafe { c3_disk_install(INSTALL_KEEP, disk.id, disk.change, core::ptr::null_mut()) })
}

/// Restart the machine after an installation. For the installer's program only; does not return when it works.
pub fn restart_after_install() {
    unsafe { c3_disk_install(INSTALL_RESTART, 0, 0, core::ptr::null_mut()) };
}
