//! What the file chooser (the program `filechooser`) and the program that asked for it say to each other, as
//! pure rules (host test: tools/test_chooser.rs). The question goes in the arguments, the answer comes back
//! over a pipe from the chooser's standard output:
//!
//! ```text
//! 'P' <length, 4 bytes, little endian> <path>     a file was chosen
//! 'F' <format, 1> <quality, 1> <length> <path>    the same, saved as one of the formats that were offered
//! 'C'                                             cancelled
//! ```
//!
//! The path has its length before it, so that a name with a newline or a space arrives as it is. Anything else,
//! and a pipe that ends before the answer is whole (the chooser crashed or was ended), means cancelled.

use alloc::string::String;
use alloc::vec::Vec;

const CHOSEN: u8 = b'P';
const CANCELLED: u8 = b'C';
const CHOSEN_AS: u8 = b'F';
/// The length of the longest path the kernel accepts (`fs::PATH_MAX` less the terminating zero).
pub const MAX_PATH: usize = 1023;
/// No answer is longer than this.
pub const MAX_REPLY: usize = 7 + MAX_PATH;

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

/// The answer of a Save as with formats: the path, the number of the format and the quality.
pub fn encode_as(path: Option<&str>, format: u8, quality: u8) -> Vec<u8> {
    let plain = encode(path);
    match plain.first() {
        Some(&CHOSEN) => [&[CHOSEN_AS, format, quality][..], &plain[1..]].concat(),
        _ => plain,
    }
}

#[derive(Debug, PartialEq)]
pub enum Reply {
    /// The answer is not whole yet.
    More,
    Cancelled,
    Chosen(String),
    /// The path, the number of the format and the quality, as they came: the asker checks them.
    ChosenAs(String, u8, u8),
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
        [CHOSEN_AS, rest @ ..] => {
            let [format, quality, rest @ ..] = rest else { return unfinished };
            // the rest is as for a plain answer
            match decode(&[&[CHOSEN][..], rest].concat(), ended) {
                Reply::Chosen(path) => Reply::ChosenAs(path, *format, *quality),
                other => other,
            }
        }
        _ => Reply::Cancelled,
    }
}

// ------------------------------------------------------------------------------- formats of Save as

/// Most formats a Save as window offers.
pub const MAX_FORMATS: usize = 4;
/// Longest label of a format, in bytes: four of them fit the row.
pub const MAX_LABEL: usize = 11;
/// Longest ending, without its dot.
pub const MAX_EXT: usize = 8;

/// A kind of file the user can choose to save as.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Format<'a> {
    /// What the segment says ("JPEG").
    pub label: &'a str,
    /// The ending of the name, without its dot ("jpg"): letters and digits.
    pub ext: &'a str,
    /// Does the format have a quality to choose?
    pub quality: bool,
}

impl Format<'_> {
    pub fn is_valid(&self) -> bool {
        !self.label.is_empty()
            && self.label.len() <= MAX_LABEL
            && !self.label.contains(|c: char| c == ':' || c == ',' || c.is_control())
            && !self.ext.is_empty()
            && self.ext.len() <= MAX_EXT
            && self.ext.bytes().all(|b| b.is_ascii_alphanumeric())
    }
}

/// The formats as one argument of the chooser: `label:ext:q` separated by commas. Only valid ones, at most four.
pub fn formats_word(formats: &[Format]) -> String {
    let mut out = String::new();
    for f in formats.iter().filter(|f| f.is_valid()).take(MAX_FORMATS) {
        if !out.is_empty() {
            out.push(',');
        }
        out.push_str(f.label);
        out.push(':');
        out.push_str(f.ext);
        out.push_str(if f.quality { ":q" } else { ":" });
    }
    out
}

pub fn formats_from_word(word: &str) -> Vec<Format<'_>> {
    word.split(',')
        .filter_map(|item| {
            let mut parts = item.split(':');
            let format = Format { label: parts.next()?, ext: parts.next()?, quality: parts.next()? == "q" };
            (parts.next().is_none() && format.is_valid()).then_some(format)
        })
        .take(MAX_FORMATS)
        .collect()
}

/// The format whose ending the name has, and where the dot is. A name that is only an ending has none.
pub fn ending_of(name: &str, formats: &[Format]) -> Option<(usize, usize)> {
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    formats.iter().position(|f| f.ext.eq_ignore_ascii_case(ext)).map(|i| (i, stem.len()))
}

/// The name after the user chose another format: a listed ending is exchanged, any other name stays.
pub fn with_format(name: &str, formats: &[Format], chosen: usize) -> String {
    match (ending_of(name, formats), formats.get(chosen)) {
        (Some((now, dot)), Some(f)) if now != chosen => [&name[..dot], ".", f.ext].concat(),
        _ => String::from(name),
    }
}

/// A quality as it may be used.
pub fn clamp_quality(quality: u8) -> u8 {
    quality.clamp(1, 100)
}

/// The name a file is saved under: one without a listed ending gets that of the chosen format.
pub fn final_name(name: &str, formats: &[Format], chosen: usize) -> String {
    match formats.get(chosen) {
        Some(f) if !name.is_empty() && ending_of(name, formats).is_none() => [name, ".", f.ext].concat(),
        _ => String::from(name),
    }
}

/// May `name` be suggested to the system's Save dialog: a name of an entry, without control characters.
pub fn plain_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.chars().any(|c| c == '/' || c.is_ascii_control())
}

#[cfg(test)]
mod format_tests {
    use super::*;

    #[test]
    fn an_answer_with_a_format_crosses_whole_or_counts_as_cancelled() {
        let bytes = encode_as(Some("/a.png"), 1, 80);
        assert_eq!(decode(&bytes, false), Reply::ChosenAs("/a.png".into(), 1, 80));
        for n in 0..bytes.len() {
            assert_eq!(decode(&bytes[..n], false), Reply::More);
            assert_eq!(decode(&bytes[..n], true), Reply::Cancelled);
        }
        assert_eq!(decode(&encode_as(None, 1, 80), false), Reply::Cancelled);
    }

    const F: [Format; 2] =
        [Format { label: "JPEG", ext: "jpg", quality: true }, Format { label: "PNG", ext: "png", quality: false }];

    #[test]
    fn a_listed_ending_is_exchanged_and_any_other_name_kept() {
        assert_eq!(with_format("a.jpg", &F, 1), "a.png");
        assert_eq!(with_format("a.JPG", &F, 1), "a.png");
        assert_eq!(with_format("a.JPG", &F, 0), "a.JPG");
        assert_eq!(with_format("a.b", &F, 1), "a.b");
        assert_eq!(with_format("", &F, 1), "");
    }

    #[test]
    fn saving_adds_the_ending_where_none_is_listed() {
        assert_eq!(final_name("a", &F, 1), "a.png");
        assert_eq!(final_name("a.b", &F, 0), "a.b.jpg");
        assert_eq!(final_name("a.png", &F, 0), "a.png");
        assert_eq!(final_name(".png", &F, 0), ".png.jpg");
        assert_eq!(final_name("", &F, 0), "");
        assert_eq!(final_name("a", &[], 0), "a");
    }

    #[test]
    fn formats_cross_the_argument_whole_or_not_at_all() {
        let word = formats_word(&F);
        assert_eq!(word, "JPEG:jpg:q,PNG:png:");
        assert_eq!(formats_from_word(&word), F);
        assert_eq!(formats_from_word("a:b/c:,:x:,ab:cd,x:y:z:w"), []);
        assert_eq!(formats_from_word("a:1:,b:2:,c:3:,d:4:,e:5:").len(), MAX_FORMATS);
    }
}
