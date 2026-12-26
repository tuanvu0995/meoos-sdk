//! Other apps.

/// Starts another app in the background from a command line such as `"editor /notes.txt"`. Needs the
/// `launch` permission. Returns `false` if the app could not be started.
pub fn launch(command_line: &str) -> bool {
    senkit::sys::launch(command_line)
}
