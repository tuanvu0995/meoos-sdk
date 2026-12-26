//! Permissions at run time. What an app may ever ask for is declared in `package.conf`; the user is asked the
//! first time the app uses a permission, and can change the answer in System Settings > Privacy & Security.
//!
//! Most apps need nothing from this module: a call that needs a permission asks by itself and fails if the
//! answer is no. Use it to explain before asking, or to show a hint instead of failing.

pub use senkit::sandbox::{Permission, Status};

/// Where a permission stands for this app, without asking the user.
pub fn status(p: Permission) -> Status {
    senkit::sandbox::status(p)
}

/// Asks for a permission now: shows the system's prompt if the user has not decided yet and waits for the
/// answer, otherwise returns the stored decision. Always `false` for a permission `package.conf` does not list.
pub fn request(p: Permission) -> bool {
    senkit::sandbox::request(p)
}

/// Is this app sandboxed? Apps made with the SDK are; system apps are not.
pub fn is_sandboxed() -> bool {
    senkit::sandbox::is_sandboxed()
}
