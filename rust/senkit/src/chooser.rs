//! Open and Save as: the file chooser every app shares. It is a program of its own (`filechooser`) with its own
//! window over the asking one, so that a fault in it does not end the app that asked. System apps only, as only
//! they may start programs.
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

pub use crate::chooserproto::Filter;
use crate::chooserproto::{self as proto, Reply};
use crate::process::{Child, Command, Result, Stdio};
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
}

impl Choice {
    /// Where the file is. For system apps, which may open it themselves.
    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn name(&self) -> &str {
        crate::fs::file_name(&self.path)
    }
}

pub enum Answer {
    Chosen(Choice),
    /// Cancelled, closed, or the chooser ended without saying anything.
    Cancelled,
}

/// A chooser that is open.
pub struct Chooser {
    child: Child,
    read: Vec<u8>,
}

/// Ask for a file to open, starting in `folder` ("" for the user's documents).
pub fn choose_open(ui: &mut Ui, filter: Filter, folder: &str) -> Result<Chooser> {
    start(ui, "open", filter, folder, "")
}

/// Ask where to save, with `name` suggested, in `folder`. The answer is a name the user has agreed to: one that
/// exists was confirmed to be replaced. Writing it can still fail (a full disk), so the caller says so.
pub fn choose_save(ui: &mut Ui, filter: Filter, name: &str, folder: &str) -> Result<Chooser> {
    start(ui, "save", filter, folder, name)
}

fn start(ui: &mut Ui, what: &str, filter: Filter, folder: &str, name: &str) -> Result<Chooser> {
    let over = format!("{}", ui.window_id());
    let filter = filter.word();
    let mut child = Command::new(PROGRAM)
        .args([what, &filter, folder, name, &over])
        .over_window(ui.window_id())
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
    Ok(Chooser { child, read: Vec::new() })
}

impl Chooser {
    /// The answer once it is there, without waiting. After an answer, drop the `Chooser`.
    pub fn poll(&mut self, ui: &mut Ui) -> Option<Answer> {
        let ended = loop {
            let Some(out) = self.child.stdout.as_mut() else { break true };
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
            Reply::Chosen(path) => Some(Answer::Chosen(Choice { path })),
        }
    }
}

impl Drop for Chooser {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
