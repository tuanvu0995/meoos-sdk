//! Files and directories (the kernel's VFS: the disk's file system on / and the virtual /proc and /dev).

use crate::pathparts::split_entry;
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int, c_void};

#[repr(C)]
struct VStat {
    size: u64,
    atime: i64,
    mtime: i64,
    ctime: i64,
    atime_ns: u32,
    mtime_ns: u32,
    ctime_ns: u32,
    kind: u8,
    uid: u16,
    gid: u16,
    mode: u16,
    nlink: u32,
}

#[repr(C)]
struct VDirent {
    name: [u8; 256],
    size: u64,
    kind: u8,
    uid: u16,
    gid: u16,
    mode: u16,
}

// struct vstat and struct vdirent of include/vfs.h, which asserts the same sizes. The system writes the whole
// struct into the caller's memory, so these are the only declarations of the two in Rust: everything else goes
// through the functions of this module.
const _: () = assert!(core::mem::size_of::<VStat>() == 56);
const _: () = assert!(core::mem::size_of::<VDirent>() == 272);

extern "C" {
    fn vfs_getcwd(buf: *mut u8, max: core::ffi::c_int) -> core::ffi::c_int;
    fn vfs_open(path: *const c_char, flags: c_int) -> c_int;
    fn vfs_read(fd: c_int, buf: *mut c_void, n: u32) -> c_int;
    fn vfs_write(fd: c_int, buf: *const c_void, n: u32) -> c_int;
    fn vfs_close(fd: c_int) -> c_int;
    fn vfs_stat(path: *const c_char, st: *mut VStat) -> c_int;
    fn vfs_fstat(fd: c_int, st: *mut VStat) -> c_int;
    fn vfs_fstat_ino(fd: c_int, st: *mut VStat, ino: *mut u64) -> c_int;
    fn vfs_opendir(path: *const c_char) -> c_int;
    fn vfs_readdir(fd: c_int, de: *mut VDirent) -> c_int;
    fn vfs_chdir(path: *const c_char) -> c_int;
    fn vfs_mkdir(path: *const c_char) -> c_int;
    fn vfs_remove(path: *const c_char) -> c_int;
    fn vfs_rename(from: *const c_char, to: *const c_char) -> c_int;
    fn vfs_trash(path: *const c_char) -> c_int;
    fn vfs_chmod(path: *const c_char, mode: u16) -> c_int;
    fn vfs_link(from: *const c_char, to: *const c_char) -> c_int;
    fn vfs_symlink(target: *const c_char, path: *const c_char) -> c_int;
    fn vfs_create_new(path: *const c_char) -> c_int;
    fn vfs_fsync(fd: c_int) -> c_int;
    fn vfs_statfs(block_size: *mut u32, blocks: *mut u64, used: *mut u64) -> c_int;
    fn vfs_statfs_at(path: *const u8, block_size: *mut u32, blocks: *mut u64, used: *mut u64) -> c_int;
    fn vfs_strerror(err: c_int) -> *const c_char;
    // symbolic links (user/include/c3os.h)
    fn vfs_stat_follow(path: *const c_char, st: *mut VStat) -> c_int;
    fn vfs_open_nofollow(path: *const c_char, flags: c_int) -> c_int;
    fn vfs_link_text(path: *const c_char, buf: *mut u8, max: c_int) -> c_int;
    fn vfs_real_path(path: *const c_char, out: *mut u8, max: c_int, for_write: c_int) -> c_int;
    fn vfs_fchown(fd: c_int, uid: u16, gid: u16) -> c_int;
    fn vfs_folder_again(dir: c_int) -> c_int;
    fn vfs_fchmod(fd: c_int, mode: u16) -> c_int;
    fn vfs_folder_open(path: *const c_char) -> c_int;
    fn vfs_folder_open_at(dir: c_int, name: *const c_char) -> c_int;
    fn vfs_open_at(dir: c_int, name: *const c_char, flags: c_int) -> c_int;
    fn vfs_stat_at(dir: c_int, name: *const c_char, st: *mut VStat) -> c_int;
    fn vfs_mkdir_at(dir: c_int, name: *const c_char) -> c_int;
    fn vfs_symlink_at(target: *const c_char, dir: c_int, name: *const c_char) -> c_int;
    fn vfs_remove_at(dir: c_int, name: *const c_char, is_dir: c_int) -> c_int;
    fn vfs_rename_at(dir: c_int, name: *const c_char, to_dir: c_int, to_name: *const c_char) -> c_int;
    fn vfs_link_text_at(dir: c_int, name: *const c_char, buf: *mut u8, max: c_int) -> c_int;
    fn vfs_folder_read(dir: c_int, entries: *mut VDirent, max: c_int) -> c_int;
    // POSIX names (user/lib/fs.c): offsets are 64-bit
    fn lseek(fd: c_int, off: i64, whence: c_int) -> i64;
}

const VO_READ: c_int = 1;
const VO_WRITE: c_int = 2;
const VO_CREAT: c_int = 4;
const VO_TRUNC: c_int = 8;
const VO_APPEND: c_int = 16;
const VO_EXCL: c_int = 32;

/// An error from the file system, a negative errno-style code.
///
/// SDK: stable
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Error(pub i32);

impl Error {
    /// Did a call that does not follow symbolic links meet one?
    ///
    /// SDK: experimental
    pub fn is_link(&self) -> bool {
        self.0 == -40
    }

    /// A text for the user.
    ///
    /// SDK: stable
    pub fn message(&self) -> String {
        if *self == Error::TOO_BIG {
            return String::from("File too large");
        }
        unsafe {
            if vfs_strerror(self.0).is_null() {
                return alloc::format!("error {}", self.0);
            }
            let p = vfs_strerror(self.0) as *const u8;
            let mut n = 0;
            while *p.add(n) != 0 {
                n += 1;
            }
            String::from_utf8_lossy(core::slice::from_raw_parts(p, n)).into_owned()
        }
    }
}

impl Error {
    /// The file is larger than the caller accepts.
    pub const TOO_BIG: Error = Error(-27);
    pub const NOT_FOUND: Error = Error(-2);

    /// Refused for lack of permission (also a read-only file system).
    pub fn is_denied(&self) -> bool {
        matches!(self.0, -1 | -13 | -30)
    }

    /// The sentence for the user when something could not be done with `path`: a refusal names what may not
    /// be touched ("No permission to change /etc"), anything else is `doing` and the system's message.
    pub fn explain(&self, verb: &str, path: &str) -> String {
        if self.is_denied() {
            alloc::format!("No permission to {} {}", verb, path)
        } else {
            alloc::format!("Cannot {} {}: {}", verb, path, self.message())
        }
    }
}

/// Bytes moved per read or write call.
const IO_CHUNK: usize = 16384;

/// Longest path the kernel accepts, including the terminating zero (VPATH_MAX).
pub const PATH_MAX: usize = 1024;
/// Longest file name, including the terminating zero (VNAME_MAX).
pub const NAME_MAX: usize = 256;

/// What the functions of `fs` that can fail return. Paths are absolute, separated by `/`, at most 1023 bytes; names
/// at most 255 bytes.
///
/// SDK: stable
pub type Result<T> = core::result::Result<T, Error>;

fn cstr(s: &str) -> Vec<u8> {
    let mut v = Vec::with_capacity(s.len() + 1);
    v.extend_from_slice(s.as_bytes());
    v.push(0);
    v
}

fn check(r: c_int) -> Result<c_int> {
    if r < 0 {
        Err(Error(r))
    } else {
        Ok(r)
    }
}

/// One entry of `read_dir`.
///
/// SDK: stable
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
    /// A symbolic link: the entry describes the link itself, whether or not what it names exists.
    pub is_link: bool,
    /// Unix permission bits.
    pub mode: u16,
}

/// The entries of a folder: folders first, then names in order, ignoring case.
///
/// SDK: stable
pub fn read_dir(path: &str) -> Result<Vec<Entry>> {
    let p = cstr(path);
    let fd = check(unsafe { vfs_opendir(p.as_ptr() as *const c_char) })?;
    let mut out = Vec::new();
    let err = loop {
        let mut de: VDirent = unsafe { core::mem::zeroed() };
        let r = unsafe { vfs_readdir(fd, &mut de) };
        if r <= 0 {
            break r;
        }
        out.extend(entry_of(&de));
    };
    unsafe { vfs_close(fd) };
    if err < 0 && out.is_empty() {
        return Err(Error(err));
    }
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| lower(&a.name).cmp(&lower(&b.name))));
    Ok(out)
}

/// Lower-case copy of a name, for sorting and comparing without case.
pub fn lower(s: &str) -> String {
    s.chars().flat_map(|c| c.to_lowercase()).collect()
}

/// What the file system knows of a file, without its dates.
///
/// SDK: stable
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metadata {
    pub size: u64,
    pub is_dir: bool,
    /// Is it a device rather than a file or folder?
    pub is_device: bool,
    /// Is it a symbolic link? Then `is_dir` and `is_device` are false, whatever it leads to.
    pub is_link: bool,
    /// The owner's user and group id and the Unix permission bits.
    pub uid: u16,
    pub gid: u16,
    pub mode: u16,
}

/// When the content last changed, as (seconds, nanoseconds); for a folder, when an entry was added, renamed or
/// removed. (0, 0) where the file system keeps no dates.
pub fn modified(path: &str) -> Result<(i64, u32)> {
    let p = cstr(path);
    let mut st: VStat = unsafe { core::mem::zeroed() };
    check(unsafe { vfs_stat(p.as_ptr() as *const c_char, &mut st) })?;
    Ok((st.mtime, st.mtime_ns))
}

/// `modified` of what the path leads to: a symbolic link at its end is followed.
///
/// SDK: experimental
pub fn followed_modified(path: &str) -> Result<(i64, u32)> {
    let p = cstr(path);
    let mut st: VStat = unsafe { core::mem::zeroed() };
    check(unsafe { vfs_stat_follow(p.as_ptr() as *const c_char, &mut st) })?;
    Ok((st.mtime, st.mtime_ns))
}

/// What the file system knows of a file, without its dates; a symbolic link is not followed (unlike Rust's `std`).
///
/// SDK: stable
pub fn metadata(path: &str) -> Result<Metadata> {
    let p = cstr(path);
    let mut st: VStat = unsafe { core::mem::zeroed() };
    check(unsafe { vfs_stat(p.as_ptr() as *const c_char, &mut st) })?;
    Ok(metadata_of(&st))
}

fn metadata_of(st: &VStat) -> Metadata {
    let kind = crate::filekind::flags(st.kind);
    Metadata {
        size: st.size,
        is_dir: kind.is_dir,
        is_device: kind.is_device,
        is_link: kind.is_link,
        uid: st.uid,
        gid: st.gid,
        mode: st.mode,
    }
}

/// What the path leads to: a symbolic link at its end is followed, as an open would follow it. (`std` calls this
/// `metadata`; here that name describes the link itself.)
///
/// SDK: experimental
pub fn followed_metadata(path: &str) -> Result<Metadata> {
    let p = cstr(path);
    let mut st: VStat = unsafe { core::mem::zeroed() };
    check(unsafe { vfs_stat_follow(p.as_ptr() as *const c_char, &mut st) })?;
    Ok(metadata_of(&st))
}

// longer than any path or link text of this system
const PATH_ROOM: usize = 1024;

/// What a symbolic link says; an error for anything that is no link.
///
/// SDK: experimental
pub fn read_link(path: &str) -> Result<String> {
    let p = cstr(path);
    let mut buf = [0u8; PATH_ROOM];
    let n = check(unsafe { vfs_link_text(p.as_ptr() as *const c_char, buf.as_mut_ptr(), buf.len() as c_int) })?;
    Ok(String::from_utf8_lossy(&buf[..n as usize]).into_owned())
}

fn real_path(path: &str, for_write: bool) -> Result<String> {
    let p = cstr(path);
    let mut buf = [0u8; PATH_ROOM];
    let out = buf.as_mut_ptr();
    let n = check(unsafe { vfs_real_path(p.as_ptr() as *const c_char, out, buf.len() as c_int, for_write as c_int) })?;
    Ok(String::from_utf8_lossy(&buf[..(n as usize).saturating_sub(1)]).into_owned())
}

/// The absolute path of something that exists with no symbolic link, `.` or `..` in it. It is checked as an open
/// for reading would be; a sandboxed app may be asked.
///
/// SDK: experimental
pub fn canonicalize(path: &str) -> Result<String> {
    real_path(path, false)
}

/// [`canonicalize`] for a file that is going to be written: the check, and the question, are for writing.
///
/// SDK: experimental
pub fn canonicalize_for_write(path: &str) -> Result<String> {
    real_path(path, true)
}

/// A folder held open, reached without any symbolic link. Each call takes one name of an entry and never follows
/// a link there, so work done through it stays inside the folder, also when somebody renames or swaps things in
/// the meantime. For walks that delete, copy or unpack.
///
/// A name is that of one entry: an empty one, `.`, `..` or one with a `/` in it is refused before the system is
/// asked (`Error(-22)`).
///
/// SDK: experimental
pub struct Folder(c_int);

impl Folder {
    /// An error for which [`Error::is_link`] is true when any part of the path is a symbolic link; pass
    /// [`canonicalize`]'s answer for a path that a person chose.
    pub fn open(path: &str) -> Result<Folder> {
        let p = cstr(path);
        check(unsafe { vfs_folder_open(p.as_ptr() as *const c_char) }).map(Folder)
    }

    /// The folder `name` in this one; an error for anything else, a link to a folder included.
    pub fn open_dir(&self, name: &str) -> Result<Folder> {
        let n = entry_name(name)?;
        check(unsafe { vfs_folder_open_at(self.0, n.as_ptr() as *const c_char) }).map(Folder)
    }

    /// Opens the file `name`; an error for a link.
    pub fn open_file(&self, name: &str, mode: Mode) -> Result<File> {
        let n = entry_name(name)?;
        check(unsafe { vfs_open_at(self.0, n.as_ptr() as *const c_char, mode.flags()) }).map(File)
    }

    /// A new file, open for writing; an error when the name is taken, by a link too.
    pub fn create_new(&self, name: &str) -> Result<File> {
        let n = entry_name(name)?;
        let flags = VO_WRITE | VO_CREAT | VO_EXCL;
        check(unsafe { vfs_open_at(self.0, n.as_ptr() as *const c_char, flags) }).map(File)
    }

    /// Is `name` itself a plain file, not a link, a folder, a device or a named pipe?
    pub(crate) fn is_plain_file(&self, name: &str) -> Result<bool> {
        let n = entry_name(name)?;
        let mut st: VStat = unsafe { core::mem::zeroed() };
        check(unsafe { vfs_stat_at(self.0, n.as_ptr() as *const c_char, &mut st) })?;
        Ok(st.kind == crate::filekind::VT_FILE)
    }

    /// What `name` is itself.
    pub fn metadata(&self, name: &str) -> Result<Metadata> {
        let n = entry_name(name)?;
        let mut st: VStat = unsafe { core::mem::zeroed() };
        check(unsafe { vfs_stat_at(self.0, n.as_ptr() as *const c_char, &mut st) })?;
        Ok(metadata_of(&st))
    }

    pub fn read_link(&self, name: &str) -> Result<String> {
        let n = entry_name(name)?;
        let mut buf = [0u8; PATH_ROOM];
        let out = buf.as_mut_ptr();
        let len = check(unsafe { vfs_link_text_at(self.0, n.as_ptr() as *const c_char, out, buf.len() as c_int) })?;
        Ok(String::from_utf8_lossy(&buf[..len as usize]).into_owned())
    }

    pub fn create_dir(&self, name: &str) -> Result<()> {
        let n = entry_name(name)?;
        check(unsafe { vfs_mkdir_at(self.0, n.as_ptr() as *const c_char) }).map(|_| ())
    }

    /// Makes the symbolic link `name` here, with `target` as its text (see [`symlink`]).
    pub fn create_link(&self, target: &str, name: &str) -> Result<()> {
        let (t, n) = (cstr(target), entry_name(name)?);
        check(unsafe { vfs_symlink_at(t.as_ptr() as *const c_char, self.0, n.as_ptr() as *const c_char) }).map(|_| ())
    }

    /// Removes a file or a link (not what it names).
    pub fn remove_file(&self, name: &str) -> Result<()> {
        let n = entry_name(name)?;
        check(unsafe { vfs_remove_at(self.0, n.as_ptr() as *const c_char, 0) }).map(|_| ())
    }

    /// Removes an empty folder.
    pub fn remove_dir(&self, name: &str) -> Result<()> {
        let n = entry_name(name)?;
        check(unsafe { vfs_remove_at(self.0, n.as_ptr() as *const c_char, 1) }).map(|_| ())
    }

    /// Moves `name` to `to_name` in the folder `to`, replacing what is there (a link itself, not its target).
    pub fn rename(&self, name: &str, to: &Folder, to_name: &str) -> Result<()> {
        let (a, b) = (entry_name(name)?, entry_name(to_name)?);
        let (a, b) = (a.as_ptr() as *const c_char, b.as_ptr() as *const c_char);
        check(unsafe { vfs_rename_at(self.0, a, to.0, b) }).map(|_| ())
    }

    /// The entries as they are now, in no particular order.
    pub fn entries(&self) -> Result<Vec<Entry>> {
        // a descriptor reads its folder once: take another of the same folder for each listing
        let fresh = Folder(check(unsafe { vfs_folder_again(self.0) })?);
        let mut out = Vec::new();
        loop {
            // on the heap: 16 records are more than the stack of a kernel task should carry
            let mut batch: Vec<VDirent> = (0..16).map(|_| unsafe { core::mem::zeroed() }).collect();
            let got = check(unsafe { vfs_folder_read(fresh.0, batch.as_mut_ptr(), batch.len() as c_int) })?;
            if got == 0 {
                return Ok(out);
            }
            for de in &batch[..got as usize] {
                if let Some(entry) = entry_of(de) {
                    out.push(entry);
                }
            }
        }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        unsafe { vfs_close(self.0) };
    }
}

fn entry_name(name: &str) -> Result<Vec<u8>> {
    if crate::entryname::is_entry_name(name) {
        Ok(cstr(name))
    } else {
        Err(Error(-22))
    }
}

fn entry_of(de: &VDirent) -> Option<Entry> {
    let n = de.name.iter().position(|&c| c == 0).unwrap_or(de.name.len());
    let name = String::from_utf8_lossy(&de.name[..n]).into_owned();
    if name == "." || name == ".." || name.is_empty() {
        return None;
    }
    let kind = crate::filekind::flags(de.kind);
    Some(Entry { name, size: de.size, is_dir: kind.is_dir, is_link: kind.is_link, mode: de.mode })
}

/// Give the file at `target` the second name `name`: a hard link (docs/links-design.md, section 6).
pub fn hard_link(target: &str, name: &str) -> Result<()> {
    let (a, b) = (cstr(target), cstr(name));
    check(unsafe { vfs_link(a.as_ptr() as *const c_char, b.as_ptr() as *const c_char) }).map(|_| ())
}

/// Make a symbolic link at `name` whose text is `target`, as given: relative to the link's folder or absolute, and
/// it need not exist. The link gives no access of its own: what is opened through it is checked where it leads.
///
/// SDK: experimental
pub fn symlink(target: &str, name: &str) -> Result<()> {
    let (a, b) = (cstr(target), cstr(name));
    check(unsafe { vfs_symlink(a.as_ptr() as *const c_char, b.as_ptr() as *const c_char) }).map(|_| ())
}

/// Set the permission bits; only the owner and root may. A symbolic link at the end of the path is followed.
pub fn set_mode(path: &str, mode: u16) -> Result<()> {
    let p = cstr(path);
    check(unsafe { vfs_chmod(p.as_ptr() as *const c_char, mode) }).map(|_| ())
}

/// Create an empty file; an error when the name is taken.
pub fn create_new(path: &str) -> Result<()> {
    let p = cstr(path);
    check(unsafe { vfs_create_new(p.as_ptr() as *const c_char) }).map(|_| ())
}

/// The size of a file and whether it is a folder.
///
/// SDK: stable
pub fn stat(path: &str) -> Result<(u64, bool)> {
    let p = cstr(path);
    let mut st: VStat = unsafe { core::mem::zeroed() };
    check(unsafe { vfs_stat(p.as_ptr() as *const c_char, &mut st) })?;
    Ok((st.size, st.kind == 2))
}

/// Is there a file or folder at this path?
///
/// SDK: stable
pub fn exists(path: &str) -> bool {
    stat(path).is_ok()
}

/// The whole file, at most 4 MB (a larger one gives an error).
///
/// SDK: stable
pub fn read(path: &str) -> Result<Vec<u8>> {
    read_limited(path, 4 * 1024 * 1024)
}

/// Read a whole file, or fail with `Error::TOO_BIG` if it is longer than `max` bytes. Nothing is ever
/// returned truncated, so saving the result back cannot lose the end of a file.
pub fn read_limited(path: &str, max: usize) -> Result<Vec<u8>> {
    read_with_room(path, max, 1)
}

/// [`read_limited`] into a buffer with room for `room` bytes more than the file has, for a caller that goes
/// on to change the content in place.
pub fn read_with_room(path: &str, max: usize, room: usize) -> Result<Vec<u8>> {
    let p = cstr(path);
    let fd = check(unsafe { vfs_open(p.as_ptr() as *const c_char, VO_READ) })?;
    // of the file that is read, not of a link that may stand under the path
    let mut st: VStat = unsafe { core::mem::zeroed() };
    let r = unsafe { vfs_fstat(fd, &mut st) };
    let m = metadata_of(&st);
    let (size, refused) = (st.size, if r < 0 { Some(Error(r)) } else if m.is_dir { Some(Error(-21)) } else { None });
    let refused = refused.or_else(|| (size as usize > max).then_some(Error::TOO_BIG));
    if let Some(e) = refused {
        unsafe { vfs_close(fd) };
        return Err(e);
    }
    let mut data = Vec::new();
    if data.try_reserve_exact(size as usize + room.max(1)).is_err() {
        unsafe { vfs_close(fd) };
        return Err(Error(-12));
    }
    let mut buf = alloc::vec![0u8; IO_CHUNK];
    loop {
        let n = unsafe { vfs_read(fd, buf.as_mut_ptr() as *mut c_void, buf.len() as u32) };
        if n < 0 {
            unsafe { vfs_close(fd) };
            return Err(Error(n));
        }
        if n == 0 {
            break;
        }
        if data.len() + n as usize > max {
            unsafe { vfs_close(fd) };
            return Err(Error::TOO_BIG);
        }
        data.extend_from_slice(&buf[..(n as usize).min(buf.len())]);
    }
    unsafe { vfs_close(fd) };
    Ok(data)
}

/// The first `max` bytes of a file (the whole file when it is shorter). For callers that must bound memory.
pub fn read_max(path: &str, max: usize) -> Result<Vec<u8>> {
    let p = cstr(path);
    let fd = check(unsafe { vfs_open(p.as_ptr() as *const c_char, VO_READ) })?;
    let mut data = Vec::new();
    let mut buf = [0u8; 512];
    while data.len() < max {
        let want = (max - data.len()).min(buf.len());
        let n = unsafe { vfs_read(fd, buf.as_mut_ptr() as *mut c_void, want as u32) };
        if n < 0 {
            unsafe { vfs_close(fd) };
            return Err(Error(n));
        }
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buf[..n as usize]);
    }
    unsafe { vfs_close(fd) };
    Ok(data)
}

/// The whole file as text, at most 4 MB; bytes that are not UTF-8 are replaced.
///
/// SDK: stable
pub fn read_to_string(path: &str) -> Result<String> {
    read(path).map(|v| String::from_utf8_lossy(&v).into_owned())
}

/// Creates or replaces the file. Nothing is on the disk at once: the system writes a closed file a few seconds
/// later (docs/filesystem.md, "Durability"), so a power cut in that time loses the change. For what must survive,
/// use `save`.
///
/// SDK: stable
pub fn write(path: &str, data: &[u8]) -> Result<()> {
    put(path, data)
}

/// Like `write`, but for what the user asked to save: the file is replaced all at once, and the new content under
/// its name is on stable storage when this returns. The file keeps its owner and mode; where its group is one the
/// user may not give, it gets the user's, and neither group nor others get more than both had. A temporary file is written
/// beside it, so the folder must be writable. On an error (a full disk) the file is as it was; the one exception is
/// an error from the wait after the rename, when the new content has the name already but may not survive a power
/// cut. It waits for the disk twice: do not call it on every key press.
///
/// SDK: stable
pub fn save(path: &str, data: &[u8]) -> Result<()> {
    let mut out = Replacement::new(path)?;
    out.write(data)?;
    out.commit()
}

/// The mode of a file that has to go to another group than it had: the new group gets no more than the others had,
/// and the others, among whom the old group is now, no more than it had.
fn mode_for_another_group(mode: u16) -> u16 {
    let both = (mode >> 3) & mode & 0o7;
    (mode & !0o077) | both << 3 | both
}

/// Gives the new file of a save the owner and mode of the old one. A group the user may not give it is let go, with
/// the mode narrowed; an owner that cannot be kept is an error, and nothing is saved. The mode is never wider than
/// what goes with the group the file has at that moment.
fn keep_owner_and_mode(file: &File, old: &Metadata) -> Result<()> {
    let new = file.metadata()?;
    if (new.uid, new.gid) == (old.uid, old.gid) {
        return file.set_mode(old.mode);
    }
    let narrow = mode_for_another_group(old.mode);
    file.set_mode(narrow)?;
    match file.set_owner(old.uid, old.gid) {
        Ok(()) => file.set_mode(old.mode),
        Err(e) if e.is_denied() && new.uid == old.uid => Ok(()),
        Err(e) => Err(e),
    }
}

/// `save` for content that comes piece by piece: `new`, `write`, `commit`. Dropped without a successful `commit`,
/// the temporary file is removed and the target is as it was.
///
/// SDK: stable
pub struct Replacement {
    target: String,
    /// Empty: the target is written directly, or `commit` has given the file its name.
    temp: String,
    file: Option<File>,
}

impl Replacement {
    /// Starts a new content for the file at `path`.
    ///
    /// SDK: stable
    pub fn new(path: &str) -> Result<Replacement> {
        // A save through a symbolic link goes to the file it leads to, and the link stays. One that leads
        // nowhere is an error: nothing is created somewhere else by saving.
        let real;
        let path = match metadata(path) {
            Ok(m) if m.is_link => {
                real = canonicalize_for_write(path)?;
                real.as_str()
            }
            _ => path,
        };
        let old = match metadata(path) {
            Ok(m) if m.is_dir => return Err(Error(-21)),
            Ok(m) => Some(m),
            Err(e) if e == Error::NOT_FOUND => None,
            Err(e) => return Err(e),
        };
        if old.is_some_and(|m| m.is_device) {
            let file = File::open(path, Mode::Write)?;
            return Ok(Replacement { target: String::from(path), temp: String::new(), file: Some(file) });
        }
        // a file that may not be written is not replaced either, whatever its folder allows
        if old.is_some() {
            File::open(path, Mode::Append)?;
        }
        let (dir, name) = (parent(path), file_name(path));
        let mut n = 0;
        let (temp, file) = loop {
            let temp = join(&dir, &crate::partname::part_name(name, n));
            match File::create_new(&temp) {
                Ok(file) => break (temp, file),
                Err(e) if e.0 == -17 && n < 999 => n += 1,
                Err(e) => return Err(e),
            }
        };
        // from here on dropping `out` removes the temporary file
        let mut out = Replacement { target: String::from(path), temp, file: None };
        if let Some(old) = old {
            // before the content is in it, so that nobody can read what the old mode keeps private; on the
            // open file, so that nothing put under its name meanwhile is changed
            keep_owner_and_mode(&file, &old)?;
        }
        out.file = Some(file);
        Ok(out)
    }

    /// Appends to the new content.
    ///
    /// SDK: stable
    pub fn write(&mut self, data: &[u8]) -> Result<()> {
        match &mut self.file {
            Some(f) => data.chunks(IO_CHUNK).try_for_each(|c| f.write_all(c)),
            None => Err(Error(-9)),
        }
    }

    /// Puts the new content in place of the old, on stable storage.
    ///
    /// SDK: stable
    pub fn commit(mut self) -> Result<()> {
        let Some(mut file) = self.file.take() else { return Err(Error(-9)) };
        if self.temp.is_empty() {
            return Ok(());
        }
        file.sync()?;
        rename(&self.temp, &self.target)?;
        self.temp.clear(); // the file has its name: there is nothing left to remove
        // still open, so this is the same file: for SenFS it commits the rename too
        file.sync()
    }
}

impl Drop for Replacement {
    fn drop(&mut self) {
        self.file = None;
        if !self.temp.is_empty() {
            let _ = remove(&self.temp);
        }
    }
}

fn put(path: &str, data: &[u8]) -> Result<()> {
    let p = cstr(path);
    let fd = check(unsafe { vfs_open(p.as_ptr() as *const c_char, VO_WRITE | VO_CREAT | VO_TRUNC) })?;
    let mut off = 0;
    while off < data.len() {
        let n = (data.len() - off).min(IO_CHUNK);
        let r = unsafe { vfs_write(fd, data[off..].as_ptr() as *const c_void, n as u32) };
        if r <= 0 {
            unsafe { vfs_close(fd) };
            return Err(Error(if r < 0 { r } else { -5 }));
        }
        off += (r as usize).min(n);
    }
    check(unsafe { vfs_close(fd) })?;
    Ok(())
}

/// The descriptor of a copy's destination. A symbolic link there is replaced by the new file, never written
/// through: that would change a file somewhere else.
fn open_destination(to: &str) -> Result<c_int> {
    let p = cstr(to);
    let flags = VO_WRITE | VO_CREAT | VO_TRUNC;
    let open = || check(unsafe { vfs_open_nofollow(p.as_ptr() as *const c_char, flags) });
    match open() {
        Err(e) if e.is_link() => {
            remove(to)?;
            open()
        }
        r => r,
    }
}

/// The number of an open file; `None` where the file system gives none (littlefs): the kernel says 0 then, and a
/// system call 1, which SenFS gives no file (its root is 2).
fn file_number(fd: c_int) -> Option<u64> {
    let mut st: VStat = unsafe { core::mem::zeroed() };
    let mut number = 0;
    (unsafe { vfs_fstat_ino(fd, &mut st, &mut number) } >= 0 && number > 1).then_some(number)
}

/// The number of the file or folder at `path`, which no other on its drive has while it is there. `None`: the
/// file system gives none, it cannot be opened for reading, or it is neither a file nor a folder (a link).
///
/// SDK: hidden
pub fn number(path: &str) -> Option<u64> {
    let meta = metadata(path).ok()?;
    let p = cstr(path);
    let fd = match () {
        _ if meta.is_dir => unsafe { vfs_opendir(p.as_ptr() as *const c_char) },
        _ if meta.is_link || meta.is_device => return None,
        _ => unsafe { vfs_open_nofollow(p.as_ptr() as *const c_char, VO_READ) },
    };
    if fd < 0 {
        return None;
    }
    let number = file_number(fd);
    unsafe { vfs_close(fd) };
    number
}

/// Opens both ends of a copy: (source, destination). The destination is emptied, so it must not be the source: by
/// the same name, or because `from` is a link to it (`Error(-22)`, nothing is touched). A link given as `to` is not
/// looked through: it is replaced by the copy, and what it leads to is left alone.
fn open_copy(from: &str, to: &str) -> Result<(c_int, c_int)> {
    let a = cstr(from);
    let src = check(unsafe { vfs_open(a.as_ptr() as *const c_char, VO_READ) })?;
    let b = cstr(to);
    // a link at the destination is not looked through: it is replaced, not written
    let there = unsafe { vfs_open_nofollow(b.as_ptr() as *const c_char, VO_READ) };
    // without file numbers there is one file behind two names only where the two paths lead to one place
    let same = there >= 0
        && match (file_number(src), file_number(there)) {
            (Some(a), Some(b)) => a == b,
            _ => canonicalize(from).is_ok_and(|a| canonicalize(to).is_ok_and(|b| a == b)),
        };
    if there >= 0 {
        unsafe { vfs_close(there) };
    }
    let dst = if same { Err(Error(-22)) } else { open_destination(to) };
    if dst.is_err() {
        unsafe { vfs_close(src) };
    }
    Ok((src, dst?))
}

/// Copy one file, a block at a time (the file is never held in memory as a whole).
pub fn copy_file(from: &str, to: &str) -> Result<()> {
    let (src, dst) = open_copy(from, to)?;
    let mut buf = alloc::vec![0u8; IO_CHUNK];
    let mut result = Ok(());
    'copy: loop {
        let n = unsafe { vfs_read(src, buf.as_mut_ptr() as *mut c_void, buf.len() as u32) };
        if n < 0 {
            result = Err(Error(n));
            break;
        }
        if n == 0 {
            break;
        }
        let n = (n as usize).min(buf.len());
        let mut off = 0;
        while off < n {
            let r = unsafe { vfs_write(dst, buf[off..].as_ptr() as *const c_void, (n - off) as u32) };
            if r <= 0 {
                result = Err(Error(if r < 0 { r } else { -5 }));
                break 'copy;
            }
            off += r as usize;
        }
    }
    unsafe { vfs_close(src) };
    let closed = check(unsafe { vfs_close(dst) }).map(|_| ());
    if result.is_err() {
        let _ = remove(to); // do not leave half a file behind
        return result;
    }
    closed
}

/// A file copy that is done a block at a time, so the caller can draw progress and stop in between.
/// Dropping it before `step` returned `Ok(true)` closes both files; call `abort` to also remove the
/// unfinished destination.
pub struct FileCopy {
    src: c_int,
    dst: c_int,
    to: String,
    buf: Vec<u8>,
    /// Bytes copied so far.
    pub done: u64,
    finished: bool,
}

impl FileCopy {
    pub fn start(from: &str, to: &str) -> Result<FileCopy> {
        let (src, dst) = open_copy(from, to)?;
        Ok(FileCopy { src, dst, to: String::from(to), buf: alloc::vec![0u8; IO_CHUNK], done: 0, finished: false })
    }
    /// Copy one block. `Ok(true)` when the whole file has been copied (the files are closed then).
    pub fn step(&mut self) -> Result<bool> {
        if self.finished {
            return Ok(true);
        }
        let n = unsafe { vfs_read(self.src, self.buf.as_mut_ptr() as *mut c_void, self.buf.len() as u32) };
        if n < 0 {
            return Err(Error(n));
        }
        if n == 0 {
            self.finished = true;
            unsafe { vfs_close(self.src) };
            self.src = -1;
            let r = unsafe { vfs_close(self.dst) };
            self.dst = -1;
            return check(r).map(|_| true);
        }
        let n = (n as usize).min(self.buf.len());
        let mut off = 0;
        while off < n {
            let r = unsafe { vfs_write(self.dst, self.buf[off..].as_ptr() as *const c_void, (n - off) as u32) };
            if r <= 0 {
                return Err(Error(if r < 0 { r } else { -5 }));
            }
            off += r as usize;
        }
        self.done += n as u64;
        Ok(false)
    }
    /// Stop and remove the unfinished destination file.
    pub fn abort(mut self) {
        self.close();
        let _ = remove(&self.to);
    }
    fn close(&mut self) {
        if self.src >= 0 {
            unsafe { vfs_close(self.src) };
            self.src = -1;
        }
        if self.dst >= 0 {
            unsafe { vfs_close(self.dst) };
            self.dst = -1;
        }
    }
}

impl Drop for FileCopy {
    fn drop(&mut self) {
        self.close();
    }
}

/// Folders nested deeper than this are not followed by `copy_all`, `tree_size` and `TreeCopy`.
pub const MAX_DEPTH: u32 = 16;

/// Copy a file, or a folder with everything in it. Symbolic links are not copied, and not followed: the rest
/// is copied and the answer is then an error for which [`Error::is_link`] is true.
pub fn copy_all(from: &str, to: &str) -> Result<()> {
    let mut links = false;
    copy_tree(from, to, 0, &mut links)?;
    if links {
        Err(Error(-40))
    } else {
        Ok(())
    }
}

fn copy_tree(from: &str, to: &str, depth: u32, links: &mut bool) -> Result<()> {
    let m = metadata(from)?;
    if m.is_link {
        *links = true;
        return Ok(());
    }
    if !m.is_dir {
        return copy_file(from, to);
    }
    if depth >= MAX_DEPTH {
        return Err(Error(-36));
    }
    let list = read_dir(from)?; // read before creating, so copying a folder into itself ends
    create_dir(to)?;
    for e in list {
        copy_tree(&join(from, &e.name), &join(to, &e.name), depth + 1, links)?;
    }
    Ok(())
}

/// A copy of any number of files and folders that is done a piece per `step`, so the caller can draw
/// progress and stop in between (see `Ui::progress_dialog`). It first measures what there is to copy,
/// then copies it; `percent` is exact once measuring is over.
///
///     let mut job = TreeCopy::new();
///     job.add("/root/a", "/root/b")?;
///     loop { if job.step()? { break; } }      // or: one or more steps per frame
#[derive(Default)]
pub struct TreeCopy {
    /// Folders still to measure: (path, depth).
    scan: Vec<(String, u32)>,
    /// Still to copy, the next one last: (from, to, depth).
    todo: Vec<(String, String, u32)>,
    cur: Option<FileCopy>,
    /// Name of the file or folder being copied.
    pub current: String,
    pub total_bytes: u64,
    pub total_files: u32,
    pub bytes_done: u64,
    pub files_done: u32,
    /// Symbolic links that were left out: they are not copied, and not followed.
    pub links_skipped: u32,
}

impl TreeCopy {
    pub fn new() -> TreeCopy {
        TreeCopy::default()
    }

    /// Add a file or folder to copy to the new path `to` (which must not exist yet).
    pub fn add(&mut self, from: &str, to: &str) -> Result<()> {
        let m = metadata(from)?;
        let (size, is_dir) = (m.size, m.is_dir);
        if m.is_link {
            self.links_skipped += 1;
            return Ok(());
        }
        if is_dir {
            self.scan.push((String::from(from), 0));
        } else {
            self.total_bytes += size as u64;
            self.total_files += 1;
        }
        self.todo.insert(0, (String::from(from), String::from(to), 0));
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        // with a link left out there is still the end to be told (`step`)
        self.todo.is_empty() && self.cur.is_none() && self.links_skipped == 0
    }

    /// Still measuring (the totals are not final yet)?
    pub fn measuring(&self) -> bool {
        !self.scan.is_empty()
    }

    /// Progress in percent, by bytes (by files when there are only empty files).
    pub fn percent(&self) -> i32 {
        if self.measuring() {
            0
        } else if self.total_bytes > 0 {
            (self.bytes_done.min(self.total_bytes) * 100 / self.total_bytes) as i32
        } else if self.total_files > 0 {
            (self.files_done.min(self.total_files) * 100 / self.total_files) as i32
        } else {
            0
        }
    }

    /// Do one piece of work: measure one folder, start one file or folder, or copy one block.
    /// `Ok(true)` when everything has been copied. Symbolic links are not copied: after everything else the answer
    /// is then an error for which [`Error::is_link`] is true. After an error call `abort`.
    pub fn step(&mut self) -> Result<bool> {
        if let Some((dir, depth)) = self.scan.pop() {
            if depth >= MAX_DEPTH {
                return Err(Error(-36));
            }
            for e in read_dir(&dir)? {
                if e.is_dir {
                    self.scan.push((join(&dir, &e.name), depth + 1));
                } else if !e.is_link {
                    self.total_bytes += e.size as u64;
                    self.total_files += 1;
                }
            }
            return Ok(false);
        }
        if let Some(copy) = self.cur.as_mut() {
            let before = copy.done;
            let finished = copy.step()?;
            self.bytes_done += copy.done - before;
            if finished {
                self.cur = None;
                self.files_done += 1;
            }
            return Ok(false);
        }
        let (from, to, depth) = match self.todo.pop() {
            Some(t) => t,
            // all the rest is copied. An error and not `true`: whoever moves must not remove the source now.
            None if self.links_skipped > 0 => return Err(Error(-40)),
            None => return Ok(true),
        };
        self.current = String::from(file_name(&from));
        let m = metadata(&from)?;
        if m.is_link {
            self.links_skipped += 1;
        } else if m.is_dir {
            let list = read_dir(&from)?; // read before creating, so copying a folder into itself ends
            create_dir(&to)?;
            for e in list.iter().rev() {
                self.todo.push((join(&from, &e.name), join(&to, &e.name), depth + 1));
            }
        } else {
            self.cur = Some(FileCopy::start(&from, &to)?);
        }
        Ok(false)
    }

    /// Stop. The file that was being copied is removed; what was copied completely stays.
    pub fn abort(mut self) {
        if let Some(copy) = self.cur.take() {
            copy.abort();
        }
    }
}

/// What a file or folder holds: (bytes in all its files, number of files and folders inside it).
pub fn tree_size(path: &str) -> Result<(u64, u32)> {
    fn walk(path: &str, depth: u32, total: &mut (u64, u32)) -> Result<()> {
        let (size, is_dir) = stat(path)?;
        if !is_dir {
            total.0 += size as u64;
            return Ok(());
        }
        if depth >= MAX_DEPTH {
            return Err(Error(-36));
        }
        for e in read_dir(path)? {
            total.1 += 1;
            walk(&join(path, &e.name), depth + 1, total)?;
        }
        Ok(())
    }
    let mut total = (0, 0);
    walk(path, 0, &mut total)?;
    Ok(total)
}

/// Remove a file, or a folder with everything in it, however deep it goes. A symbolic link is removed itself.
/// The walk holds folders open, so that a folder swapped for a link while it runs cannot lead it elsewhere.
pub fn remove_all(path: &str) -> Result<()> {
    // "." and ".." name no entry, and behind a link they would be another tree
    let (folder, name) = split_entry(path).ok_or(Error(-22))?;
    let plain = join(folder, name); // without a "/" at the end, which would follow a link there
    if !metadata(&plain)?.is_dir {
        return remove(&plain);
    }
    let top = Folder::open(&canonicalize(folder)?)?;
    empty_and_remove(&top, name)
}

/// Folders of one removal that are open at a time: a tree of full path length is some 500 folders deep, more
/// than a program may have open.
const HELD_MAX: usize = 32;

/// Open the folders `names` lead to, one in the other from `top`, and keep the last `HELD_MAX` of them.
fn reopen(top: &Folder, names: &[String]) -> Result<VecDeque<Folder>> {
    let mut held: VecDeque<Folder> = VecDeque::new();
    for name in names {
        let next = held.back().unwrap_or(top).open_dir(name)?;
        if held.len() == HELD_MAX {
            held.pop_front();
        }
        held.push_back(next);
    }
    Ok(held)
}

/// No recursion: kernel stacks and deep trees. What is gone already counts as removed.
fn empty_and_remove(top: &Folder, name: &str) -> Result<()> {
    let gone = |r: Result<()>| match r {
        Err(e) if e == Error::NOT_FOUND => Ok(()),
        r => r,
    };
    // the folders from `top` down to the one being emptied, and the last of them, open
    let mut names = Vec::from([String::from(name)]);
    let mut held = reopen(top, &names)?;
    while let Some(folder) = held.back() {
        let mut deeper = None;
        for e in folder.entries()? {
            if e.is_dir {
                deeper = Some((folder.open_dir(&e.name)?, e.name));
                break;
            }
            gone(folder.remove_file(&e.name))?;
        }
        if let Some((sub, name)) = deeper {
            if held.len() == HELD_MAX {
                held.pop_front();
            }
            held.push_back(sub);
            names.push(name);
            continue;
        }
        held.pop_back();
        let Some(name) = names.pop() else { break };
        if held.is_empty() && !names.is_empty() {
            held = reopen(top, &names)?;
        }
        gone(held.back().unwrap_or(top).remove_dir(&name))?;
    }
    Ok(())
}

/// Number of files and folders inside a folder, at any depth (stops counting at `limit`).
pub fn count_inside(path: &str, limit: usize) -> usize {
    fn walk(path: &str, depth: u32, n: &mut usize, limit: usize) {
        if depth >= MAX_DEPTH || *n >= limit {
            return;
        }
        if let Ok(list) = read_dir(path) {
            for e in list {
                *n += 1;
                if *n >= limit {
                    return;
                }
                if e.is_dir {
                    walk(&join(path, &e.name), depth + 1, n, limit);
                }
            }
        }
    }
    let mut n = 0;
    walk(path, 0, &mut n, limit);
    n
}

/// How `File::open` opens a file.
///
/// SDK: stable
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// Read an existing file.
    Read,
    /// Write from the start: the file is created or emptied.
    Write,
    /// Every write goes to the end; the file is created if it is missing (a log).
    Append,
    /// Read and write an existing file in place, or a new one.
    ReadWrite,
}

impl Mode {
    fn flags(self) -> c_int {
        match self {
            Mode::Read => VO_READ,
            Mode::Write => VO_WRITE | VO_CREAT | VO_TRUNC,
            Mode::Append => VO_WRITE | VO_CREAT | VO_APPEND,
            Mode::ReadWrite => VO_READ | VO_WRITE | VO_CREAT,
        }
    }
}

/// Where `File::seek` counts from.
///
/// SDK: stable
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seek {
    Start(u64),
    Current(i64),
    End(i64),
}

/// An open file, closed when dropped.
///
/// SDK: stable
pub struct File(c_int);

impl File {
    /// The descriptor, for `process::Stdio::File`.
    pub(crate) fn raw(&self) -> c_int {
        self.0
    }

    /// The file that the program which started this one passed as descriptor `number`
    /// (`process::Command::pass`). Take each number once: dropping the `File` closes it.
    pub fn inherited(number: i32) -> File {
        File(number)
    }

    /// A descriptor a system call gave, if it gave one.
    pub(crate) fn from_fd(fd: c_int) -> Option<File> {
        (fd >= 0).then_some(File(fd))
    }

    /// Opens a file.
    ///
    /// SDK: stable
    pub fn open(path: &str, mode: Mode) -> Result<File> {
        let p = cstr(path);
        check(unsafe { vfs_open(p.as_ptr() as *const c_char, mode.flags()) }).map(File)
    }

    /// Opens a file; an error for which [`Error::is_link`] is true when the last name is a symbolic link.
    ///
    /// SDK: experimental
    pub fn open_no_follow(path: &str, mode: Mode) -> Result<File> {
        let p = cstr(path);
        check(unsafe { vfs_open_nofollow(p.as_ptr() as *const c_char, mode.flags()) }).map(File)
    }

    /// Creates a file that must not exist yet and opens it for writing; a link at the name, dangling or not, is
    /// an existing name. Use it for temporary files: nothing planted there is written through.
    ///
    /// SDK: experimental
    pub fn create_new(path: &str) -> Result<File> {
        let p = cstr(path);
        check(unsafe { vfs_open(p.as_ptr() as *const c_char, VO_WRITE | VO_CREAT | VO_EXCL) }).map(File)
    }

    /// Sets the permission bits of the open file itself, whatever its name has become.
    ///
    /// SDK: experimental
    pub fn set_mode(&self, mode: u16) -> Result<()> {
        check(unsafe { vfs_fchmod(self.0, mode) }).map(|_| ())
    }

    /// Gives the open file itself to another owner, for a file opened for writing. Only root may change the user;
    /// the owner may set the group.
    ///
    /// SDK: experimental
    pub fn set_owner(&self, uid: u16, gid: u16) -> Result<()> {
        check(unsafe { vfs_fchown(self.0, uid, gid) }).map(|_| ())
    }

    /// What the file system knows of the open file, also after it was renamed or removed.
    ///
    /// SDK: stable
    pub fn metadata(&self) -> Result<Metadata> {
        let mut st: VStat = unsafe { core::mem::zeroed() };
        check(unsafe { vfs_fstat(self.0, &mut st) })?;
        Ok(metadata_of(&st))
    }

    /// Reads at the current position; 0 at the end.
    ///
    /// SDK: stable
    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        let n = buf.len().min(0x4000_0000) as u32;
        check(unsafe { vfs_read(self.0, buf.as_mut_ptr() as *mut c_void, n) }).map(|n| n as usize)
    }

    /// Writes all of `buf` at the current position (at the end in `Append` mode).
    ///
    /// SDK: stable
    pub fn write_all(&mut self, data: &[u8]) -> Result<()> {
        let mut off = 0;
        while off < data.len() {
            let n = (data.len() - off).min(0x4000_0000) as u32;
            let r = unsafe { vfs_write(self.0, data[off..].as_ptr() as *const c_void, n) };
            if r <= 0 {
                return Err(Error(if r < 0 { r } else { -5 }));
            }
            off += r as usize;
        }
        Ok(())
    }

    /// Moves the position and returns the new one.
    ///
    /// SDK: stable
    pub fn seek(&mut self, to: Seek) -> Result<u64> {
        let (off, whence) = match to {
            Seek::Start(n) => (n as i64, 0),
            Seek::Current(n) => (n, 1),
            Seek::End(n) => (n, 2),
        };
        let r = unsafe { lseek(self.0, off, whence) };
        if r < 0 {
            Err(Error(r as i32))
        } else {
            Ok(r as u64)
        }
    }

    /// Returns when everything written to this file is on the disk.
    ///
    /// SDK: stable
    pub fn sync(&mut self) -> Result<()> {
        check(unsafe { vfs_fsync(self.0) }).map(|_| ())
    }
}

impl Drop for File {
    fn drop(&mut self) {
        unsafe { vfs_close(self.0) };
    }
}

/// Append `first`, keep the file open for `pause_ms`, append `second`, close. For tests of what happens to
/// a file that is renamed or removed while a program has it open (tools/trash-qemu-test.py).
pub fn append_held(path: &str, first: &[u8], pause_ms: u32, second: &[u8]) -> Result<()> {
    let mut file = File::open(path, Mode::Append)?;
    file.write_all(first)?;
    crate::sys::sleep_ms(pause_ms);
    file.write_all(second)
}

/// Change the working directory of the program; what it launches afterwards starts there.
pub fn change_dir(path: &str) -> Result<()> {
    let p = cstr(path);
    check(unsafe { vfs_chdir(p.as_ptr() as *const c_char) }).map(|_| ())
}

/// Creates a folder.
///
/// SDK: stable
pub fn create_dir(path: &str) -> Result<()> {
    let p = cstr(path);
    check(unsafe { vfs_mkdir(p.as_ptr() as *const c_char) }).map(|_| ())
}

/// Deletes a file or an empty folder for good.
///
/// SDK: stable
pub fn remove(path: &str) -> Result<()> {
    let p = cstr(path);
    check(unsafe { vfs_remove(p.as_ptr() as *const c_char) }).map(|_| ())
}

/// Renames or moves.
///
/// SDK: stable
pub fn rename(from: &str, to: &str) -> Result<()> {
    let (a, b) = (cstr(from), cstr(to));
    check(unsafe { vfs_rename(a.as_ptr() as *const c_char, b.as_ptr() as *const c_char) }).map(|_| ())
}

/// Moves a file, or a folder with everything in it, to the Trash, where the user can get it back (docs/trash.md).
/// Use it for what the user asked to delete. Outside the app's data folder it needs the folder's permission.
///
/// SDK: stable
pub fn trash(path: &str) -> Result<()> {
    let p = cstr(path);
    check(unsafe { vfs_trash(p.as_ptr() as *const c_char) }).map(|_| ())
}

/// The working folder of the app: the folder of whoever started it. `None` if the system did not say.
pub fn current_dir() -> Option<String> {
    let mut buf = alloc::vec![0u8; PATH_MAX];
    if unsafe { vfs_getcwd(buf.as_mut_ptr(), buf.len() as core::ffi::c_int) } < 0 {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0)?;
    core::str::from_utf8(&buf[..end]).ok().map(String::from)
}

/// A folder and a name as one path.
///
/// SDK: stable
pub fn join(dir: &str, name: &str) -> String {
    let mut s = String::from(dir);
    if !s.ends_with('/') {
        s.push('/');
    }
    s.push_str(name);
    s
}

/// The folder a path is in; "." for a bare name. "/" is its own folder. What removes, moves or makes the entry
/// a path names uses [`crate::pathparts::split_entry`], which refuses "." and "..".
///
/// SDK: stable
pub fn parent(path: &str) -> String {
    let t = path.trim_end_matches('/');
    match t.rfind('/') {
        None if t.is_empty() => String::from("/"),
        None => String::from("."),
        Some(0) => String::from("/"),
        Some(i) => String::from(&t[..i]),
    }
}

/// The last part of a path.
///
/// SDK: stable
pub fn file_name(path: &str) -> &str {
    let t = path.trim_end_matches('/');
    match t.rfind('/') {
        Some(i) => &t[i + 1..],
        None => t,
    }
}

/// Used and total bytes of the disk.
///
/// SDK: stable
pub fn disk_usage() -> Option<(u64, u64)> {
    let (mut bs, mut blocks, mut used) = (0u32, 0u64, 0u64);
    if unsafe { vfs_statfs(&mut bs, &mut blocks, &mut used) } < 0 {
        return None;
    }
    Some((bs as u64 * blocks, bs as u64 * used))
}

/// Used and total bytes of the volume that `path` is on.
///
/// SDK: experimental
pub fn disk_usage_at(path: &str) -> Option<(u64, u64)> {
    let mut c = alloc::vec::Vec::from(path.as_bytes());
    c.push(0);
    let (mut bs, mut blocks, mut used) = (0u32, 0u64, 0u64);
    if unsafe { vfs_statfs_at(c.as_ptr(), &mut bs, &mut blocks, &mut used) } < 0 {
        return None;
    }
    Some((bs as u64 * blocks, bs as u64 * used))
}

/// Being told that something was made or removed in one folder.
pub struct FolderWatch(core::ffi::c_int);

extern "C" {
    fn c3_watch_folder(path: *const u8) -> core::ffi::c_int;
}

impl FolderWatch {
    /// `None`: the folder cannot be watched.
    pub fn new(path: &str) -> Option<FolderWatch> {
        let mut c = alloc::vec::Vec::from(path.as_bytes());
        c.push(0);
        let fd = unsafe { c3_watch_folder(c.as_ptr()) };
        (fd >= 0).then_some(FolderWatch(fd))
    }

    /// Sleep until something was made or removed; false: the watch is broken. For a thread of its own.
    pub fn wait(&self) -> bool {
        let mut records = [0u8; 512];
        unsafe { vfs_read(self.0, records.as_mut_ptr().cast(), records.len() as u32) > 0 }
    }
}

impl Drop for FolderWatch {
    fn drop(&mut self) {
        unsafe { vfs_close(self.0) };
    }
}
