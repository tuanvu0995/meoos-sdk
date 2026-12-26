//! What the file chooser (the program `filechooser`) and the program that asked for it say to each other, as
//! pure rules (host test: tools/test_chooser.rs). The question goes in the arguments, the answer comes back
//! over a pipe from the chooser's standard output:
//!
//! ```text
//! 'P' <length, 4 bytes, little endian> <path>     a file was chosen
//! 'C'                                             cancelled
//! ```
//!
//! The path has its length before it, so that a name with a newline or a space arrives as it is. Anything else,
//! and a pipe that ends before the answer is whole (the chooser crashed or was ended), means cancelled.

use alloc::string::String;
use alloc::vec::Vec;

const CHOSEN: u8 = b'P';
const CANCELLED: u8 = b'C';
/// The length of the longest path the kernel accepts (`fs::PATH_MAX` less the terminating zero).
pub const MAX_PATH: usize = 127;
/// No answer is longer than this.
pub const MAX_REPLY: usize = 5 + MAX_PATH;

/// Which files a question is about. A name's ending decides; whoever opens the file still checks its content.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Filter {
    All,
    Text,
    Pictures,
    /// Files with one of the endings an app gives: the name the list of the window shows, and the endings without
    /// their dots, separated by commas: `Only("Subtitles", "srt,vtt")`. The name holds no ':'.
    Only(&'static str, &'static str),
}

impl Filter {
    /// The word that stands for it in the arguments of the chooser.
    pub fn word(self) -> String {
        match self {
            Filter::All => String::from("all"),
            Filter::Text => String::from("text"),
            Filter::Pictures => String::from("pictures"),
            Filter::Only(name, endings) => ["only:", name, ":", endings].concat(),
        }
    }

    pub fn from_word(word: &'static str) -> Filter {
        match word {
            "text" => Filter::Text,
            "pictures" => Filter::Pictures,
            _ => match word.strip_prefix("only:").and_then(|rest| rest.split_once(':')) {
                Some((name, endings)) if !name.is_empty() && !endings.is_empty() => Filter::Only(name, endings),
                _ => Filter::All,
            },
        }
    }
}

/// Whether a file's name ends in one of `endings` ("srt,vtt"), in small or capital letters.
pub fn has_ending(name: &str, endings: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ending)| endings.split(',').any(|e| e.eq_ignore_ascii_case(ending)))
}

/// The bytes of an answer; `None`: cancelled. A path that is too long counts as cancelled.
pub fn encode(path: Option<&str>) -> Vec<u8> {
    match path.filter(|p| p.len() <= MAX_PATH) {
        Some(p) => {
            let mut out = Vec::with_capacity(5 + p.len());
            out.push(CHOSEN);
            out.extend_from_slice(&(p.len() as u32).to_le_bytes());
            out.extend_from_slice(p.as_bytes());
            out
        }
        None => alloc::vec![CANCELLED],
    }
}

#[derive(Debug, PartialEq)]
pub enum Reply {
    /// The answer is not whole yet.
    More,
    Cancelled,
    Chosen(String),
}

/// What the bytes read so far say; `ended`: no more will come.
pub fn decode(bytes: &[u8], ended: bool) -> Reply {
    let unfinished = if ended { Reply::Cancelled } else { Reply::More };
    match bytes {
        [] => unfinished,
        [CHOSEN, rest @ ..] => {
            let Some((len, path)) = rest.split_first_chunk::<4>() else { return unfinished };
            let len = u32::from_le_bytes(*len) as usize;
            if len > MAX_PATH {
                return Reply::Cancelled;
            }
            if path.len() < len {
                return unfinished;
            }
            match core::str::from_utf8(&path[..len]) {
                Ok(p) if p.starts_with('/') && !p.contains('\0') => Reply::Chosen(String::from(p)),
                _ => Reply::Cancelled,
            }
        }
        _ => Reply::Cancelled,
    }
}
