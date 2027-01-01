//! Starting a program and talking to it through pipes. System apps only (docs/apps.md, "Starting programs").
//!
//! ```ignore
//! let mut child = Command::new("chello").arg("sum").stdin(Stdio::Piped).stdout(Stdio::Piped).spawn()?;
//! child.stdin.take().unwrap().write_all(b"some data")?;      // dropped here: the child sees the end
//! let mut out = [0u8; 256];
//! let n = child.stdout.as_mut().unwrap().read(&mut out)?;
//! child.wait()?;                                              // every child must be waited for
//! ```
//!
//! **Deadlock.** With both stdin and stdout piped, a parent that writes all its input before it reads any
//! output stops for ever once both pipes (64 KB each) are full: the child waits for the parent to read, the
//! parent for the child. Set both ends non-blocking and alternate, or give the child a file for one of them.

use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{c_int, c_void};

use crate::fs;
use crate::poll::Pollable;

const EAGAIN: i32 = 11;
const EINVAL: i32 = 22;
const WNOHANG: c_int = 1;
const SPAWN_NO_PERMS: u32 = 1;
const SPAWN_NO_FILES: u32 = 2;
const SPAWN_NO_NET: u32 = 4;
const SPAWN_NO_WINDOWS: u32 = 8;
const SPAWN_NO_SPAWN: u32 = 16;

#[repr(C)]
struct SpawnFd {
    parent_fd: i32,
    child_fd: i32,
}

/// struct c3_spawn (include/c3os_syscall.h)
#[repr(C)]
struct SpawnRequest {
    program: *const u8,
    argv: *const *const u8,
    envp: *const *const u8,
    fds: *const SpawnFd,
    cwd: *const u8,
    label: *const u8,
    fd_count: u32,
    mem_max_kb: u32,
    flags: u32,
    over_win: u32,
    group: i32,
}

extern "C" {
    fn setpgid(pid: c_int, group: c_int) -> c_int;
    fn getpgid(pid: c_int) -> c_int;
    fn tcsetpgrp(fd: c_int, group: c_int) -> c_int;
    fn tcgetpgrp(fd: c_int) -> c_int;
    fn killpg(group: c_int, signal: c_int) -> c_int;
    fn c3_spawn(req: *const SpawnRequest) -> c_int;
    fn pipe2(fds: *mut c_int, flags: c_int) -> c_int;
    fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    fn proc_kill(pid: c_int) -> c_int;
    fn fd_nonblock(fd: c_int, on: bool) -> c_int;
    fn vfs_read(fd: c_int, buf: *mut c_void, n: u32) -> c_int;
    fn vfs_write(fd: c_int, buf: *const c_void, n: u32) -> c_int;
    fn vfs_close(fd: c_int) -> c_int;
}

/// A failed call; `errno` is positive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Error(i32);

impl Error {
    pub(crate) fn from_errno(errno: i32) -> Error {
        Error(errno)
    }
    pub fn errno(&self) -> i32 {
        self.0
    }
    /// A non-blocking pipe has nothing to read, or no room, right now.
    pub fn would_block(&self) -> bool {
        self.0 == EAGAIN
    }
}

pub type Result<T> = core::result::Result<T, Error>;

fn check(r: c_int) -> Result<c_int> {
    if r < 0 {
        Err(Error(-r))
    } else {
        Ok(r)
    }
}

/// One descriptor of this program, closed when dropped.
struct Fd(c_int);

impl Drop for Fd {
    fn drop(&mut self) {
        unsafe { vfs_close(self.0) };
    }
}

/// The end of a pipe that this program reads (the child's stdout or stderr).
pub struct PipeReader(Fd);

impl PipeReader {
    /// At least one byte; 0 when the child (and all its holders) closed the other end.
    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        let n = buf.len().min(i32::MAX as usize) as u32;
        check(unsafe { vfs_read((self.0).0, buf.as_mut_ptr() as *mut c_void, n) }).map(|n| n as usize)
    }
    pub fn set_nonblocking(&mut self, on: bool) -> Result<()> {
        check(unsafe { fd_nonblock((self.0).0, on) }).map(|_| ())
    }
}

impl Pollable for PipeReader {
    fn poll_fd(&self) -> c_int {
        (self.0).0
    }
}

/// The standard input and output of this program, for one that another program started with pipes. Both are closed when
/// they are dropped, so take them once and print nothing.
pub fn stdio() -> (PipeReader, PipeWriter) {
    (PipeReader(Fd(0)), PipeWriter(Fd(1)))
}

/// The end of a pipe that this program writes (the child's stdin).
pub struct PipeWriter(Fd);

impl PipeWriter {
    pub fn write(&mut self, data: &[u8]) -> Result<usize> {
        let n = data.len().min(i32::MAX as usize) as u32;
        check(unsafe { vfs_write((self.0).0, data.as_ptr() as *const c_void, n) }).map(|n| n as usize)
    }
    /// All of `data`. With a non-blocking pipe use `write`: this returns the error that says "no room".
    pub fn write_all(&mut self, mut data: &[u8]) -> Result<()> {
        while !data.is_empty() {
            let n = self.write(data)?;
            data = &data[n..];
        }
        Ok(())
    }
    pub fn set_nonblocking(&mut self, on: bool) -> Result<()> {
        check(unsafe { fd_nonblock((self.0).0, on) }).map(|_| ())
    }
}

impl Pollable for PipeWriter {
    fn poll_fd(&self) -> c_int {
        (self.0).0
    }
}

/// What the child gets as descriptor 0, 1 or 2.
pub enum Stdio {
    /// Reads are empty, writes are discarded (the default).
    Null,
    /// The terminal of this program.
    Inherit,
    /// A new pipe, whose other end appears in `Child`.
    Piped,
    /// An open file, with its position.
    File(fs::File),
}

/// How a child ended (a wait status).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExitStatus(i32);

impl ExitStatus {
    pub fn success(&self) -> bool {
        self.0 == 0
    }
    /// The exit code, if the program ended by itself (127: it could not be loaded).
    pub fn code(&self) -> Option<i32> {
        (self.0 & 0x7f == 0).then_some((self.0 >> 8) & 0xff)
    }
    /// 9: killed or out of memory; 11: fault.
    pub fn signal(&self) -> Option<i32> {
        (self.0 & 0x7f != 0).then_some(self.0 & 0x7f)
    }
}

/// A running program started by `Command::spawn`. Dropping it neither ends nor waits for it: call `wait` or
/// `try_wait` until it answers, for every child, or it keeps one of the 16 places a program has for children.
pub struct Child {
    pid: i32,
    status: Option<ExitStatus>,
    pub stdin: Option<PipeWriter>,
    pub stdout: Option<PipeReader>,
    pub stderr: Option<PipeReader>,
}

impl Child {
    pub fn id(&self) -> i32 {
        self.pid
    }

    fn collect(&mut self, options: c_int) -> Result<Option<ExitStatus>> {
        if self.status.is_none() {
            let mut status = 0;
            if check(unsafe { waitpid(self.pid, &mut status, options) })? != 0 {
                self.status = Some(ExitStatus(status));
            }
        }
        Ok(self.status)
    }

    /// Close the child's stdin and sleep until it has ended. Not for a GUI thread: use `try_wait`.
    pub fn wait(&mut self) -> Result<ExitStatus> {
        self.stdin = None;
        loop {
            if let Some(s) = self.collect(0)? {
                return Ok(s);
            }
        }
    }

    /// The status if the child has ended, without waiting.
    pub fn try_wait(&mut self) -> Result<Option<ExitStatus>> {
        self.collect(WNOHANG)
    }

    /// End the child. It still has to be waited for.
    pub fn kill(&mut self) -> Result<()> {
        if self.status.is_some() {
            return Ok(());
        }
        check(unsafe { proc_kill(self.pid) }).map(|_| ())
    }

    /// Close stdin, read stdout and stderr to their ends and wait: (status, stdout, stderr). Everything is
    /// kept in memory, and the caller does nothing else meanwhile.
    pub fn wait_with_output(mut self) -> Result<(ExitStatus, Vec<u8>, Vec<u8>)> {
        self.stdin = None;
        let mut ends = [self.stdout.take(), self.stderr.take()];
        let mut out = [Vec::new(), Vec::new()];
        for end in ends.iter_mut().flatten() {
            end.set_nonblocking(true)?;         // neither pipe may fill up while the other is read
        }
        let mut buf = [0u8; 4096];
        while ends.iter().any(Option::is_some) {
            let mut idle = true;
            for (end, out) in ends.iter_mut().zip(out.iter_mut()) {
                let Some(r) = end else { continue };
                match r.read(&mut buf) {
                    Ok(0) => *end = None,
                    Ok(n) => {
                        out.extend_from_slice(&buf[..n]);
                        idle = false;
                    }
                    Err(e) if e.would_block() => {}
                    Err(e) => return Err(e),
                }
            }
            if idle {
                crate::sys::sleep_ms(1);
            }
        }
        let status = self.wait()?;
        let [stdout, stderr] = out;
        Ok((status, stdout, stderr))
    }
}

/// The process group of the caller (0) or of a descendant.
pub fn group_of(pid: i32) -> Result<i32> {
    check(unsafe { getpgid(pid) })
}

/// Move the caller (0) or a child into `group` (0: the group of its own number).
pub fn set_group(pid: i32, group: i32) -> Result<()> {
    check(unsafe { setpgid(pid, group) }).map(|_| ())
}

/// The group that Ctrl-C of the terminal on descriptor 0 goes to.
pub fn foreground() -> Result<i32> {
    check(unsafe { tcgetpgrp(0) })
}

/// Hand the terminal on descriptor 0 to `group`, one of the caller's own; also to take it back.
pub fn set_foreground(group: i32) -> Result<()> {
    check(unsafe { tcsetpgrp(0, group) }).map(|_| ())
}

/// Send signal `signal` to the processes of `group` that are the caller's own.
pub fn signal_group(group: i32, signal: i32) -> Result<()> {
    check(unsafe { killpg(group, signal) }).map(|_| ())
}

/// A program to start: the builder of `C3_spawn`.
pub struct Command {
    program: Vec<u8>,
    args: Vec<Vec<u8>>,
    env: Vec<Vec<u8>>,
    cwd: Option<Vec<u8>>,
    label: Option<Vec<u8>>,
    mem_max_kb: u32,
    flags: u32,
    over_win: u32,
    group: i32,
    bad: bool,                  // a string with a 0 byte was given
    stdio: [Stdio; 3],
    passed: Vec<(i32, i32)>,    // descriptors of the caller and the numbers the child gets them as
}

/// A C string; None if `s` holds a 0 byte.
fn cstring(s: &str) -> Option<Vec<u8>> {
    (!s.as_bytes().contains(&0)).then(|| [s.as_bytes(), &[0]].concat())
}

impl Command {
    /// `program`: a name or a path, never a shell line. It also becomes argv[0].
    pub fn new(program: &str) -> Command {
        let mut c = Command {
            program: Vec::new(),
            args: Vec::new(),
            env: Vec::new(),
            cwd: None,
            label: None,
            mem_max_kb: 0,
            flags: 0,
            over_win: 0,
            group: 0,
            bad: false,
            stdio: [Stdio::Null, Stdio::Null, Stdio::Null],
            passed: Vec::new(),
        };
        c.program = c.keep(program);
        c.args.push(c.program.clone());
        c
    }

    /// A string with a 0 byte cannot be passed: `spawn` then fails with EINVAL.
    fn keep(&mut self, s: &str) -> Vec<u8> {
        cstring(s).unwrap_or_else(|| {
            self.bad = true;
            Vec::from([0])
        })
    }

    pub fn arg(&mut self, a: &str) -> &mut Self {
        let a = self.keep(a);
        self.args.push(a);
        self
    }
    pub fn args<I: IntoIterator<Item = S>, S: AsRef<str>>(&mut self, it: I) -> &mut Self {
        for a in it {
            self.arg(a.as_ref());
        }
        self
    }
    /// One variable of the child's environment (USER, HOME, C3_APPDATA and XDG_CACHE_HOME are the system's).
    pub fn env(&mut self, key: &str, value: &str) -> &mut Self {
        let pair = String::from(key) + "=" + value;
        let pair = self.keep(&pair);
        self.env.push(pair);
        self
    }
    pub fn current_dir(&mut self, dir: &str) -> &mut Self {
        self.cwd = Some(self.keep(dir));
        self
    }
    pub fn label(&mut self, l: &str) -> &mut Self {
        self.label = Some(self.keep(l));
        self
    }
    /// The most memory the child may use, in bytes.
    pub fn mem_max(&mut self, bytes: usize) -> &mut Self {
        self.mem_max_kb = bytes.div_ceil(1024).min(u32::MAX as usize) as u32;
        self
    }
    /// Run the child without any permission: it can compute and use the descriptors it gets here, nothing else,
    /// and the user is never asked. For helpers that read files that should not be trusted. `Stdio::Inherit`
    /// (the terminal) is refused with it: `spawn` fails with EINVAL.
    pub fn no_permissions(&mut self) -> &mut Self {
        self.flags |= SPAWN_NO_PERMS;
        self
    }
    /// The child leads a process group of its own, in the same step as it starts (docs/helpers.md).
    pub fn new_group(&mut self) -> &mut Self {
        self.group = -1;
        self
    }
    /// The child joins the group `group`: that of another child, also one that has ended and was not waited for.
    pub fn join_group(&mut self, group: i32) -> &mut Self {
        self.group = group;
        self
    }
    /// The child cannot open, list, change or remove anything by its path (docs/helpers.md). This and the three
    /// below are for good, and the child's own children inherit them.
    pub fn no_files(&mut self) -> &mut Self {
        self.flags |= SPAWN_NO_FILES;
        self
    }
    /// The child has no socket and no resolver.
    pub fn no_network(&mut self) -> &mut Self {
        self.flags |= SPAWN_NO_NET;
        self
    }
    /// The child opens no window, and reads no clipboard or setting.
    pub fn no_windows(&mut self) -> &mut Self {
        self.flags |= SPAWN_NO_WINDOWS;
        self
    }
    /// The child starts no program.
    pub fn no_spawn(&mut self) -> &mut Self {
        self.flags |= SPAWN_NO_SPAWN;
        self
    }
    /// Let the child put a window of its own over this window of the caller (`win::set_over`): it then has no
    /// cell in the top bar, goes and moves with it, and this window takes no input while the child's is there.
    pub fn over_window(&mut self, id: i32) -> &mut Self {
        self.over_win = u32::try_from(id).unwrap_or(0);
        self
    }
    pub fn stdin(&mut self, s: Stdio) -> &mut Self {
        self.stdio[0] = s;
        self
    }
    pub fn stdout(&mut self, s: Stdio) -> &mut Self {
        self.stdio[1] = s;
        self
    }
    pub fn stderr(&mut self, s: Stdio) -> &mut Self {
        self.stdio[2] = s;
        self
    }

    /// Start the program. Files given as `Stdio::File` stay open in this `Command`.
    /// Give the child an open file as its descriptor `number`, 3 or higher; it takes it with
    /// [`fs::File::inherited`]. The file must stay open until `spawn` returns.
    pub fn pass(&mut self, number: i32, file: &fs::File) -> &mut Self {
        self.bad |= number < 3;
        self.passed.push((file.raw(), number));
        self
    }

    pub fn spawn(&mut self) -> Result<Child> {
        if self.bad {
            return Err(Error(EINVAL));
        }
        let mut fds = Vec::new();
        let mut theirs = Vec::new();    // the child's ends: closed here once it has them
        let mut mine: [Option<Fd>; 3] = [None, None, None];
        for (i, s) in self.stdio.iter().enumerate() {
            let parent_fd = match s {
                Stdio::Null => continue,
                Stdio::Inherit => i as c_int,
                Stdio::File(f) => f.raw(),
                Stdio::Piped => {
                    let mut ends = [0 as c_int; 2];
                    check(unsafe { pipe2(ends.as_mut_ptr(), 0) })?;
                    let (read, write) = (Fd(ends[0]), Fd(ends[1]));
                    let (keep, give) = if i == 0 { (write, read) } else { (read, write) };
                    let fd = give.0;
                    mine[i] = Some(keep);
                    theirs.push(give);
                    fd
                }
            };
            fds.push(SpawnFd { parent_fd, child_fd: i as i32 });
        }
        fds.extend(self.passed.iter().map(|&(parent_fd, child_fd)| SpawnFd { parent_fd, child_fd }));
        let pointers = |list: &[Vec<u8>]| -> Vec<*const u8> {
            list.iter().map(|s| s.as_ptr()).chain([core::ptr::null()]).collect()
        };
        let (argv, envp) = (pointers(&self.args), pointers(&self.env));
        let optional = |s: &Option<Vec<u8>>| s.as_ref().map_or(core::ptr::null(), |s| s.as_ptr());
        let req = SpawnRequest {
            program: self.program.as_ptr(),
            argv: argv.as_ptr(),
            envp: envp.as_ptr(),
            fds: fds.as_ptr(),
            cwd: optional(&self.cwd),
            label: optional(&self.label),
            fd_count: fds.len() as u32,
            mem_max_kb: self.mem_max_kb,
            flags: self.flags,
            over_win: self.over_win,
            group: self.group,
        };
        let pid = check(unsafe { c3_spawn(&req) })?;
        let [stdin, stdout, stderr] = mine;
        Ok(Child {
            pid,
            status: None,
            stdin: stdin.map(PipeWriter),
            stdout: stdout.map(PipeReader),
            stderr: stderr.map(PipeReader),
        })
    }
}
