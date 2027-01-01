//! The description of a language: `language.conf`, format 1 (docs/languages.md). The file comes from an
//! installed package and is not trusted: whatever is over a limit or makes no sense makes the whole language
//! unavailable, an unknown key is skipped, and nothing in it is run or matched as a pattern.

use super::Kind;
use alloc::string::String;
use alloc::vec::Vec;

/// The largest file read.
pub const FILE_MAX: usize = 32 << 10;
const NAME_MAX: usize = 23;
/// The longest word of any list, a delimiter included.
const WORD_MAX: usize = 63;
const WORDS_MAX: usize = 1024;

#[derive(Debug, PartialEq)]
pub struct Block {
    pub start: String,
    pub end: String,
    pub nested: bool,
}

#[derive(Debug, PartialEq)]
pub struct Quote {
    pub start: String,
    pub end: String,
    pub escape: Option<char>,
    pub multiline: bool,
    /// Any number of `#` may stand before the last character of `start`; `end` is then followed by as many.
    pub raw_hash: bool,
    /// A character literal: it opens only where one character or one escape and `end` follow.
    pub one_char: bool,
}

#[derive(Debug, PartialEq)]
pub struct LineComment {
    pub sign: String,
    /// Only at the start of a line or after white space.
    pub spaced: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct Language {
    pub name: String,
    /// Endings without their dots, and whole file names.
    pub extensions: Vec<String>,
    pub files: Vec<String>,
    /// Keywords, types and constants are compared without regard to (ASCII) case.
    pub insensitive: bool,
    pub line_comments: Vec<LineComment>,
    pub block_comments: Vec<Block>,
    pub strings: Vec<Quote>,
    /// Sorted by word; in small letters when `insensitive`.
    words: Vec<(String, Kind)>,
    pub function_call: bool,
    /// A word that begins with a capital letter and has a small one is a type.
    pub capital_types: bool,
    /// A word directly before `!(`, `![` or `!{` is a macro, in the function color.
    pub macro_call: bool,
    pub number: bool,
    /// Signs that color their word at the start of a line.
    pub line_starts: Vec<String>,
    /// Signs after which the first name of a line is a key.
    pub line_keys: Vec<String>,
    /// The word right after `<` or `</` is colored as a keyword.
    pub tag_names: bool,
    pub word_chars: Vec<char>,
    pub brackets: Vec<(char, char)>,
    /// One step of indentation.
    pub indent: String,
    /// A line that ends in one of these indents the next one.
    pub indent_after: Vec<String>,
    /// Which first bytes can begin a comment or a string.
    pub(super) opens: [u64; 4],
}

/// `\s` is a space and `\\` a backslash; any other backslash stays as written.
fn unescape(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    let mut chars = word.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\\', Some('s')) => {
                chars.next();
                out.push(' ');
            }
            ('\\', Some('\\')) => {
                chars.next();
                out.push('\\');
            }
            _ => out.push(c),
        }
    }
    out
}

fn words_of(value: &str) -> Option<Vec<String>> {
    let v: Vec<String> = value.split_whitespace().map(unescape).collect();
    v.iter().all(|w| !w.is_empty() && w.len() <= WORD_MAX && !w.chars().any(char::is_control)).then_some(v)
}

/// Add `words` to `list`, which takes at most `max`.
fn take(list: &mut Vec<String>, words: Vec<String>, max: usize) -> Option<()> {
    list.extend(words);
    (list.len() <= max).then_some(())
}

fn flag(value: &str) -> Option<bool> {
    match value {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

impl Language {
    /// The language a file describes; `None` when it cannot be used.
    pub fn parse(bytes: &[u8]) -> Option<Language> {
        if bytes.len() > FILE_MAX {
            return None;
        }
        let text = core::str::from_utf8(bytes).ok()?;
        let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with(';'));
        let (key, value) = lines.next()?.split_once('=')?;
        if key.trim() != "format" || value.trim() != "1" {
            return None;
        }
        let mut l = Language { indent: String::from("    "), ..Language::default() };
        for line in lines {
            let (key, value) = line.split_once('=')?;
            let (key, value) = (key.trim(), value.trim());
            match key {
                "format" => return None,
                "name" => {
                    if value.len() > NAME_MAX || value.chars().any(char::is_control) {
                        return None;
                    }
                    l.name = String::from(value);
                }
                "extensions" => take(&mut l.extensions, words_of(value)?, 16)?,
                "files" => take(&mut l.files, words_of(value)?, 16)?,
                "case" => l.insensitive = match value {
                    "sensitive" => false,
                    "insensitive" => true,
                    _ => return None,
                },
                "line-comment" => {
                    let mut signs = words_of(value)?;
                    let spaced = signs.len() > 1 && signs.last().is_some_and(|w| w == "spaced");
                    signs.truncate(signs.len() - spaced as usize);
                    l.line_comments.extend(signs.into_iter().map(|sign| LineComment { sign, spaced }));
                    if l.line_comments.len() > 2 {
                        return None;
                    }
                }
                "block-comment" => {
                    let w = words_of(value)?;
                    let nested = match w.len() {
                        2 => false,
                        3 if w[2] == "nested" => true,
                        _ => return None,
                    };
                    l.block_comments.push(Block { start: w[0].clone(), end: w[1].clone(), nested });
                    if l.block_comments.len() > 2 {
                        return None;
                    }
                }
                "string" => {
                    // the options are not words of the list: `escape=\` keeps its backslash
                    let mut parts = value.split_whitespace();
                    let (start, end) = (unescape(parts.next()?), unescape(parts.next()?));
                    let mut q = Quote { start, end, escape: None, multiline: false, raw_hash: false, one_char: false };
                    for option in parts {
                        match option {
                            "multiline" => q.multiline = true,
                            "raw-hash" => q.raw_hash = true,
                            "char" => q.one_char = true,
                            _ => {
                                let e = unescape(option.strip_prefix("escape=")?);
                                let mut chars = e.chars();
                                q.escape = chars.next();
                                if q.escape.is_none() || chars.next().is_some() {
                                    return None;
                                }
                            }
                        }
                    }
                    if q.start.len() > WORD_MAX || q.end.len() > WORD_MAX || l.strings.len() == 8 {
                        return None;
                    }
                    l.strings.push(q);
                }
                "keyword" | "type" | "constant" => {
                    let kind = match key {
                        "keyword" => Kind::Keyword,
                        "type" => Kind::Type,
                        _ => Kind::Constant,
                    };
                    for word in words_of(value)? {
                        l.words.push((word, kind));
                    }
                    if l.words.len() > WORDS_MAX {
                        return None;
                    }
                }
                "function-call" => l.function_call = flag(value)?,
                "capital-types" => l.capital_types = flag(value)?,
                "macro-call" => l.macro_call = flag(value)?,
                "number" => l.number = flag(value)?,
                "line-start" => take(&mut l.line_starts, words_of(value)?, 4)?,
                "line-key" => take(&mut l.line_keys, words_of(value)?, 2)?,
                "tag-names" => l.tag_names = flag(value)?,
                "word-chars" => {
                    l.word_chars.extend(value.chars().filter(|c| !c.is_whitespace() && !c.is_control()));
                    if l.word_chars.len() > 8 {
                        return None;
                    }
                }
                "brackets" => {
                    for pair in words_of(value)? {
                        let mut chars = pair.chars();
                        let (open, close) = (chars.next()?, chars.next()?);
                        if chars.next().is_some() || open == close || l.brackets.len() == 4 {
                            return None;
                        }
                        l.brackets.push((open, close));
                    }
                }
                "indent" => {
                    l.indent = match value.split_once(' ') {
                        None if value == "tab" => String::from("\t"),
                        Some(("spaces", n)) => {
                            let n: usize = n.trim().parse().ok().filter(|n| (1..=8).contains(n))?;
                            core::iter::repeat(' ').take(n).collect()
                        }
                        _ => return None,
                    }
                }
                "indent-after" => take(&mut l.indent_after, words_of(value)?, 8)?,
                _ => {}
            }
        }
        if l.name.is_empty() {
            return None;
        }
        if l.insensitive {
            l.words.iter_mut().for_each(|w| w.0.make_ascii_lowercase());
        }
        l.words.sort_by(|a, b| a.0.cmp(&b.0));
        let starts = l.line_comments.iter().map(|c| &c.sign).chain(l.block_comments.iter().map(|b| &b.start)).chain(l.strings.iter().map(|q| &q.start));
        for first in starts.filter_map(|s| s.bytes().next()) {
            l.opens[first as usize / 64] |= 1 << (first % 64);
        }
        Some(l)
    }

    /// What `word` is, if it is listed.
    pub(super) fn word(&self, word: &str) -> Option<Kind> {
        if word.len() > WORD_MAX {
            return None;
        }
        let mut low = [0u8; WORD_MAX];
        let word = match self.insensitive {
            true => {
                let low = &mut low[..word.len()];
                low.copy_from_slice(word.as_bytes());
                low.make_ascii_lowercase();
                core::str::from_utf8(low).ok()?
            }
            false => word,
        };
        self.words.binary_search_by(|w| w.0.as_str().cmp(word)).ok().map(|i| self.words[i].1)
    }

    /// Is the language that of a file of this name? A whole name counts before an ending.
    pub fn is_file(&self, name: &str) -> bool {
        self.files.iter().any(|f| f == name)
    }

    pub fn has_ending(&self, name: &str) -> bool {
        name.rsplit_once('.').is_some_and(|(stem, e)| !stem.is_empty() && self.extensions.iter().any(|x| x.eq_ignore_ascii_case(e)))
    }
}
