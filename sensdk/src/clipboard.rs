//! The system clipboard (text).

use crate::__alloc::string::String;

/// The text on the clipboard; `None` if there is none, the app's window does not have the focus, or the app
/// may not read it. Needs the `clipboard` permission.
pub fn get() -> Option<String> {
    senkit::sys::clipboard_text()
}

/// Puts text on the clipboard. Works only while the app's window has the focus; text over 1 MB is refused.
/// Returns whether it was stored.
pub fn set(text: &str) -> bool {
    senkit::sys::clipboard_set(text)
}
