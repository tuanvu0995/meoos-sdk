//! The name of the temporary file a file is written to before it gets its own name: hidden, beside the
//! target and short enough for the file system. Used by `fs::save` and by the copy engine of Files. Pure
//! logic, tested on the host by `tools/test-input.sh`.

use alloc::format;
use alloc::string::String;

/// The longest part of the target's name that is kept: a file name has 255 bytes, and the dots, a number and
/// "part" take the rest.
const KEEP: usize = 244;

/// The temporary name for `name`; `n` counts from 0 while a name is taken.
pub fn part_name(name: &str, n: u32) -> String {
    let mut end = name.len().min(KEEP);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    if n == 0 {
        format!(".{}.part", &name[..end])
    } else {
        format!(".{}.{}.part", &name[..end], n)
    }
}
