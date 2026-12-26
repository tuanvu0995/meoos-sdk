//! Command lines for `sys::launch`. The system starts an app from one line of text that the shell's
//! interpreter reads (shell/sh_interp.c), so text that comes from outside, a file name above all, must
//! be quoted or it would be read as commands. Pure code: tested on the host by tools/test-input.sh.
use alloc::string::String;
use alloc::vec::Vec;

/// The longest command line the launch call takes, in bytes (the kernel's buffer is 160 with the NUL;
/// a longer line is refused there, never cut short).
pub const LINE_MAX: usize = 159;

/// Why a command line could not be built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineError {
    /// The program name is not a plain command name (letters, digits, `-`, `_`, `.`).
    BadProgram,
    /// An argument holds a NUL byte, which a C string cannot carry.
    Nul,
    /// The line would be longer than `LINE_MAX`.
    TooLong,
}

/// Quote any text as one word of a command line. Between single quotes the interpreter takes every
/// byte as it is (`;`, `&`, `|`, `$`, backticks, `"`, `\`, blanks, newlines and other control
/// characters, `*`); a single quote itself is written `'\''`. The result always starts with a quote,
/// so an argument beginning with `-` or `~` or holding `=` is still one plain word to the shell.
pub fn quote_arg(s: &str) -> String {
    let mut q = String::with_capacity(s.len() + 2);
    q.push('\'');
    for c in s.chars() {
        if c == '\'' {
            q.push_str("'\\''");
        } else {
            q.push(c);
        }
    }
    q.push('\'');
    q
}

/// The words of a launch line as the interpreter would see them: single quotes and `\` taken off. This reads
/// what `quote_arg` writes and plain words; it expands nothing.
pub fn words(line: &str) -> Vec<String> {
    let (mut words, mut word, mut chars) = (Vec::new(), None::<String>, line.chars());
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' => words.extend(word.take()),
            '\'' => word.get_or_insert_with(String::new).extend(chars.by_ref().take_while(|&c| c != '\'')),
            '\\' => word.get_or_insert_with(String::new).extend(chars.next()),
            _ => word.get_or_insert_with(String::new).push(c),
        }
    }
    words.extend(word);
    words
}

/// The command line that starts `program` with exactly `args` as its arguments, each quoted.
pub fn build(program: &str, args: &[&str]) -> Result<String, LineError> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.';
    if program.is_empty() || program.starts_with('-') || !program.chars().all(plain) {
        return Err(LineError::BadProgram);
    }
    let mut line = String::from(program);
    for a in args {
        if a.contains('\0') {
            return Err(LineError::Nul);
        }
        line.push(' ');
        line.push_str(&quote_arg(a));
    }
    if line.len() > LINE_MAX {
        return Err(LineError::TooLong);
    }
    Ok(line)
}
