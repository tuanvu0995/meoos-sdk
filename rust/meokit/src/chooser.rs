//! Open and Save as: the file chooser every app shares. It is a program of its own (`filechooser`) with its own
//! window over the asking one, so that a fault in it does not end the app that asked. A system app starts it
//! itself. A sandboxed app asks the system for it with `choose_open` (docs/sandbox-design.md, "A file the user
//! picks"): the dialog opens only right after a real click or key press in the focused window, the app gets the
//! chosen file opened read-only (`Choice::file`) and its base name (`Choice::name`), and `Choice::path` is
//! empty, since a sandboxed app is told no path. `choose_save` asks the same way; what is chosen is written with
//! `Choice::saving`, which system apps and sandboxed ones use alike. A choice of formats (`choose_save_as`) is
//! not offered to a sandboxed app yet.
//!
//! Asking returns at once. The app keeps the `Chooser` and calls `poll` in every frame until it answers:
//!
//! ```ignore
//! let mut chooser = chooser::choose_open(ui, Filter::Text, "")?;
//! // then, in each frame
//! match chooser.poll(ui) {
//!     Some(Answer::Chosen(choice)) => load(choice.path()),
//!     Some(Answer::Cancelled) => {}
//!     None => {}                        // still open
//! }
//! ```
//!
//! Dropping the `Chooser` ends the program; so does the end of the asking app, which closes the pipe the
//! chooser watches. An app has at most one chooser per window.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub use crate::chooserproto::{Filter, Format};
use crate::chooserproto::{self as proto, Reply};
use crate::fs::{self, File, Mode};
use crate::process::{Child, Command, Error, Result, Stdio};
use crate::ui::Ui;

/// The program's name.
const PROGRAM: &str = "filechooser";
/// The size of its window as drawn, frame and title bar included.
pub const OUTER_W: i32 = 560;
pub const OUTER_H: i32 = 360;
/// A frame is asked for this often while the answer is awaited.
const LOOK_MS: u32 = 50;

/// The chosen file. A handle, not a bare path: an app that may not open files by path will get the open file
/// from here, without a change to the call that asked.
pub struct Choice {
    path: String,
    format: usize,
    quality: u8,
    /// What a sandboxed app gets in place of a path: a file and its base name.
    picked: Option<(Given, String)>,
}

/// The file the system gave a sandboxed app: the chosen one to read, or the new one a Save writes.
enum Given {
    Open(File),
    Save(Draft),
}

/// The new file of a Save: removed again unless it was committed.
struct Draft(Option<File>);

impl Drop for Draft {
    fn drop(&mut self) {
        if let Some(file) = &self.0 {
            unsafe { file_pick_discard(file.raw()) }; // closes it; the File then finds nothing to close
        }
        core::mem::forget(self.0.take());
    }
}

/// The new content of the file chosen in Save as. Nothing changes at the chosen name until `commit`; dropped
/// without it, the old file is as it was and nothing new is left.
pub struct Saving(Target);

enum Target {
    Replace(fs::Replacement),
    Draft(Draft),
}

impl Saving {
    /// Appends to the new content.
    pub fn write(&mut self, data: &[u8]) -> fs::Result<()> {
        match &mut self.0 {
            Target::Replace(r) => r.write(data),
            Target::Draft(d) => match &mut d.0 {
                Some(file) => data.chunks(64 * 1024).try_for_each(|c| file.write_all(c)),
                None => Err(fs::Error::NOT_FOUND),
            },
        }
    }

    /// Puts the new content in place under the chosen name, on stable storage.
    pub fn commit(self) -> fs::Result<()> {
        match self.0 {
            Target::Replace(r) => r.commit(),
            Target::Draft(mut d) => {
                let Some(file) = &d.0 else { return Err(fs::Error::NOT_FOUND) };
                let r = unsafe { file_pick_commit(file.raw()) };
                if r < 0 {
                    return Err(fs::Error(r)); // dropping `d` removes the new file
                }
                core::mem::forget(d.0.take()); // the commit closed it
                Ok(())
            }
        }
    }
}

impl Choice {
    /// Where the file is, for system apps, which may open it themselves. Empty in a sandboxed app.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The base name of the file, also in a sandboxed app.
    pub fn name(&self) -> &str {
        match &self.picked {
            Some((_, name)) => name,
            None => fs::file_name(&self.path),
        }
    }

    /// The file, open for reading: in a sandboxed app the descriptor the system gave, else the file at `path`.
    /// Not for a sandboxed app's Save, which has `saving`.
    pub fn file(self) -> fs::Result<File> {
        match self.picked {
            Some((Given::Open(file), _)) => Ok(file),
            Some((Given::Save(_), _)) => Err(fs::Error::NOT_FOUND),
            None => File::open(&self.path, Mode::Read),
        }
    }

    /// After Save as: the new content of the chosen file, to write and commit.
    pub fn saving(self) -> fs::Result<Saving> {
        match self.picked {
            Some((Given::Save(draft), _)) => Ok(Saving(Target::Draft(draft))),
            Some((Given::Open(_), _)) => Err(fs::Error::NOT_FOUND),
            None => fs::Replacement::new(&self.path).map(|r| Saving(Target::Replace(r))),
        }
    }

    /// Which of the formats given to `choose_save_as` was chosen, counted from 0; 0 without formats.
    pub fn format(&self) -> usize {
        self.format
    }

    /// The quality chosen there, 1 to 100 (meaningful for a format that has one).
    pub fn quality(&self) -> u8 {
        self.quality
    }
}

pub enum Answer {
    Chosen(Choice),
    /// Cancelled, closed, or the chooser ended without saying anything.
    Cancelled,
}

/// A chooser that is open.
pub struct Chooser {
    /// The chooser this program started; `None` for a sandboxed app, whose dialog the system started.
    child: Option<Child>,
    /// The window the system was asked over, and the number of the request (sandboxed).
    window: i32,
    request: i32,
    save: bool,
    read: Vec<u8>,
    /// The formats offered, and what was chosen as the window opened: the answer is held to these.
    formats: usize,
    format: usize,
    quality: u8,
}

/// Ask for a file to open, starting in `folder` ("" for the user's documents).
///
/// In a sandboxed app `folder` is not used, the answer has no path (`Choice::file`) and the call fails with
/// `EPERM` without a fresh click or key press, with `EBUSY` while a dialog already waits.
pub fn choose_open(ui: &mut Ui, filter: Filter, folder: &str) -> Result<Chooser> {
    if crate::sandbox::is_sandboxed() {
        return pick(ui, filter, None);
    }
    let over = ui.window_id();
    start(ui, over, "open", filter, folder, "", None)
}

/// Ask where to save, with `name` suggested, in `folder`. The answer is a name the user has agreed to: one that
/// exists was confirmed to be replaced. Writing it can still fail (a full disk), so the caller says so.
///
/// In a sandboxed app `filter` and `folder` are not used and the call fails as `choose_open` does. The answer has
/// no path: write it with `Choice::saving`.
pub fn choose_save(ui: &mut Ui, filter: Filter, name: &str, folder: &str) -> Result<Chooser> {
    if crate::sandbox::is_sandboxed() {
        return pick(ui, Filter::All, Some(name));
    }
    let over = ui.window_id();
    start(ui, over, "save", filter, folder, name, None)
}

/// `choose_save` for a question window: the chooser stands over `window`, the window the question was asked over,
/// as the display server lets no window of another program stand over a question. `ui` is the question's, and
/// polls as usual.
pub fn choose_save_over(ui: &mut Ui, window: i32, filter: Filter, name: &str, folder: &str) -> Result<Chooser> {
    start(ui, window, "save", filter, folder, name, None)
}

/// `choose_save` with a choice of the kind of file: at most four `formats`, `format` the one chosen at the start
/// and `quality` (1 to 100) for those that have one. The name gets the ending of the chosen format. A format whose
/// label is over 11 bytes or whose ending is not letters and digits is left out.
pub fn choose_save_as(ui: &mut Ui, folder: &str, name: &str, formats: &[Format], format: usize, quality: u8) -> Result<Chooser> {
    let over = ui.window_id();
    start(ui, over, "save", Filter::All, folder, name, Some((formats, format, quality)))
}

fn start(ui: &mut Ui, window: i32, what: &str, filter: Filter, folder: &str, name: &str, kinds: Option<(&[Format], usize, u8)>) -> Result<Chooser> {
    let over = format!("{}", window);
    let filter = filter.word();
    let (word, count, format, quality) = match kinds {
        Some((formats, format, quality)) => {
            let word = proto::formats_word(formats);
            let count = proto::formats_from_word(&word).len();
            (word, count, format.min(count.saturating_sub(1)), proto::clamp_quality(quality))
        }
        None => (String::new(), 0, 0, 100),
    };
    let (chosen, set) = (format!("{}", format), format!("{}", quality));
    let mut child = Command::new(PROGRAM)
        .args([what, &filter, folder, name, &over, &word, &chosen, &set])
        .over_window(window)
        .stdin(Stdio::Piped) // never written: its end tells the chooser that the asker is gone
        .stdout(Stdio::Piped)
        .spawn()?;
    if let Some(out) = child.stdout.as_mut() {
        if let Err(e) = out.set_nonblocking(true) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
    }
    ui.request_frame_in(LOOK_MS);
    Ok(Chooser { child: Some(child), window, request: 0, save: false, read: Vec::new(), formats: count, format, quality })
}

impl Chooser {
    /// The answer once it is there, without waiting. After an answer, drop the `Chooser`.
    pub fn poll(&mut self, ui: &mut Ui) -> Option<Answer> {
        if self.child.is_none() {
            let chosen = ui.file_picked(self.request as u32)?;
            let choice = chosen.then(|| take(self.window, self.save)).flatten();
            self.window = 0; // answered: dropping this one takes back nothing, a newer request included
            return Some(choice.map_or(Answer::Cancelled, Answer::Chosen));
        }
        let ended = loop {
            let Some(out) = self.child.as_mut().and_then(|c| c.stdout.as_mut()) else { break true };
            let mut buf = [0u8; proto::MAX_REPLY];
            match out.read(&mut buf) {
                Ok(0) => break true,
                Ok(n) if self.read.len() + n <= proto::MAX_REPLY => self.read.extend_from_slice(&buf[..n]),
                Err(e) if e.would_block() => break false,
                _ => break true,
            }
        };
        match proto::decode(&self.read, ended) {
            Reply::More => {
                ui.request_frame_in(LOOK_MS);
                None
            }
            Reply::Cancelled => Some(Answer::Cancelled),
            Reply::Chosen(path) => Some(Answer::Chosen(Choice { path, format: self.format, quality: self.quality, picked: None })),
            Reply::ChosenAs(path, format, quality) => Some(Answer::Chosen(Choice {
                path,
                format: (format as usize).min(self.formats.saturating_sub(1)),
                quality: proto::clamp_quality(quality),
                picked: None,
            })),
        }
    }
}

impl Drop for Chooser {
    fn drop(&mut self) {
        match self.child.as_mut() {
            Some(child) => {
                let _ = child.kill();
                let _ = child.wait();
            }
            None => unsafe {
                file_pick_cancel(self.window, self.request);
            },
        }
    }
}

// ------------------------------------------------------------------ the dialog of a sandboxed app (include/filepick.h)

const ENDINGS: usize = 64;
const NAME: usize = 256;
const KIND_SAVE: u32 = 3;
const EAGAIN: i32 = 11;
/// The chooser asks this often, this far apart, while the system has not yet noted who it is.
const INFO_TRIES: u32 = 200;
const INFO_MS: u32 = 10;

#[repr(C)]
struct Pick {
    size: u32,
    kind: u32,
    endings: [u8; ENDINGS],
    name: [u8; NAME],
}

#[repr(C)]
struct Picked {
    size: u32,
    fd: i32,
    name: [u8; 256],
}

#[repr(C)]
struct Info {
    size: u32,
    kind: u32,
    endings: [u8; ENDINGS],
    app: [u8; 32],
    name: [u8; NAME],
}

extern "C" {
    fn file_pick(win: i32, pick: *const Pick) -> i32;
    fn file_pick_cancel(win: i32, request: i32) -> i32;
    fn file_pick_take(win: i32, out: *mut Picked) -> i32;
    fn file_pick_info(out: *mut Info) -> i32;
    fn file_pick_attach(win: i32) -> i32;
    fn file_pick_answer(fd: i32) -> i32;
    fn file_pick_answer_save(path: *const core::ffi::c_char, replace: i32) -> i32;
    fn file_pick_commit(fd: i32) -> i32;
    fn file_pick_discard(fd: i32) -> i32;
}

fn text(bytes: &[u8]) -> String {
    let n = bytes.iter().position(|&c| c == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..n]).into_owned()
}

/// `save`: ask for a name to save under, with this one suggested.
fn pick(ui: &mut Ui, filter: Filter, save: Option<&str>) -> Result<Chooser> {
    let window = ui.window_id();
    let mut pick = Pick { size: core::mem::size_of::<Pick>() as u32, kind: 0, endings: [0; ENDINGS], name: [0; NAME] };
    match filter {
        Filter::All => {}
        Filter::Text => pick.kind = 1,
        Filter::Pictures => pick.kind = 2,
        // the name an app gives its filter is not sent: the dialog is the system's and names the endings itself.
        // A list that does not fit is left out, and all files are listed
        Filter::Only(_, endings) => {
            if endings.len() < ENDINGS && endings.split(',').all(|e| (1..=8).contains(&e.len()) && e.bytes().all(|b| b.is_ascii_alphanumeric())) {
                pick.endings[..endings.len()].copy_from_slice(endings.as_bytes());
            }
        }
    }
    if let Some(name) = save {
        // a name the system would refuse is not suggested
        let name = if proto::plain_name(name) && name.len() < NAME { name } else { "Untitled" };
        pick.kind = KIND_SAVE;
        pick.name[..name.len()].copy_from_slice(name.as_bytes());
    }
    let mut r = unsafe { file_pick(window, &pick) };
    // the system's rule for a suggestion is stricter than that for a name: the dialog opens all the same
    if r == -22 && save.is_some() {
        pick.name = [0; NAME];
        pick.name[..8].copy_from_slice(b"Untitled");
        r = unsafe { file_pick(window, &pick) };
    }
    if r < 0 {
        return Err(Error::from_errno(-r));
    }
    Ok(Chooser { child: None, window, request: r, save: save.is_some(), read: Vec::new(), formats: 0, format: 0, quality: 100 })
}

fn take(window: i32, save: bool) -> Option<Choice> {
    let mut out = Picked { size: core::mem::size_of::<Picked>() as u32, fd: -1, name: [0; 256] };
    if unsafe { file_pick_take(window, &mut out) } < 0 {
        return None;
    }
    let file = File::from_fd(out.fd)?;
    let given = if save { Given::Save(Draft(Some(file))) } else { Given::Open(file) };
    Some(Choice { path: String::new(), format: 0, quality: 100, picked: Some((given, text(&out.name))) })
}

/// For the program `filechooser` when the system started it for a sandboxed app: the filter, the app's name and,
/// for Save, the suggested name. `None` when no request waits for this program.
#[doc(hidden)]
pub fn pick_request() -> Option<(Filter, String, Option<String>)> {
    let mut info = Info { size: core::mem::size_of::<Info>() as u32, kind: 0, endings: [0; ENDINGS], app: [0; 32], name: [0; NAME] };
    for _ in 0..INFO_TRIES {
        match unsafe { file_pick_info(&mut info) } {
            r if r == -EAGAIN => crate::sys::sleep_ms(INFO_MS),
            r if r < 0 => return None,
            _ => {
                let endings = text(&info.endings);
                let filter = match info.kind {
                    _ if !endings.is_empty() => {
                        let name: Vec<String> = endings.split(',').map(|e| ["*.", e].concat()).collect();
                        Filter::Only(name.join(" ").leak(), endings.leak())
                    }
                    1 => Filter::Text,
                    2 => Filter::Pictures,
                    _ => Filter::All,
                };
                let save = (info.kind == KIND_SAVE).then(|| text(&info.name));
                return Some((filter, text(&info.app), save));
            }
        }
    }
    None
}

/// The file the user picked, opened for reading: `None` unless it is a plain file that no symbolic link leads
/// to. A link could give the app another file than the one the user saw, and a pipe or a device could hang.
#[doc(hidden)]
pub fn pick_open(path: &str) -> fs::Result<Option<File>> {
    let Some((parent, name)) = path.rsplit_once('/') else { return Ok(None) };
    let folder = match fs::Folder::open(if parent.is_empty() { "/" } else { parent }) {
        Err(e) if e.is_link() => return Ok(None),
        folder => folder?,
    };
    if !folder.is_plain_file(name)? {
        return Ok(None);
    }
    folder.open_file(name, Mode::Read).map(Some)
}

/// Tell the system where the app's Save goes: `false` when a link leads there, or what is there is no plain file.
/// `replace`: the user was asked about the file that is there.
#[doc(hidden)]
pub fn pick_answer_save(path: &str, replace: bool) -> fs::Result<bool> {
    let Some((parent, name)) = path.rsplit_once('/') else { return Ok(false) };
    let folder = match fs::Folder::open(if parent.is_empty() { "/" } else { parent }) {
        Err(e) if e.is_link() => return Ok(false),
        folder => folder?,
    };
    match folder.is_plain_file(name) {
        Ok(true) => {}
        Err(e) if e == fs::Error::NOT_FOUND => {}
        Ok(false) => return Ok(false),
        Err(e) => return Err(e),
    }
    let c: Vec<u8> = path.bytes().chain([0]).collect();
    Ok(unsafe { file_pick_answer_save(c.as_ptr().cast(), i32::from(replace)) } == 0)
}

/// Make `window` a trusted window over the one that asked; false when the system refuses.
#[doc(hidden)]
pub fn pick_attach(window: i32) -> bool {
    unsafe { file_pick_attach(window) == 0 }
}

/// The chooser's answer: the chosen file, opened for reading, or cancelled.
#[doc(hidden)]
pub fn pick_answer(file: Option<&File>) -> bool {
    unsafe { file_pick_answer(file.map_or(-1, File::raw)) == 0 }
}
