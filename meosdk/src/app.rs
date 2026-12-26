//! The app itself: its private data folder and how it ends.

use crate::__alloc::string::String;
use crate::sys;

/// The app's private folder, separate for every user: `<home>/.appdata/<app id>`. It survives updates of the
/// app. The system creates it when the app starts. It needs no permission: it is the place for everything the
/// app saves. `None` if the system gave the app no folder.
///
/// ```ignore
/// if let Some(dir) = app::data_dir() {
///     let _ = fs::write(&fs::join(&dir, "notes.txt"), b"hello");
/// }
/// ```
pub fn data_dir() -> Option<String> {
    sys::env(c"C3_APPDATA")
}

/// The home folder of the user who runs the app (`/root`, `/home/<name>`), without a trailing slash except
/// for `/` itself. `None` if the system did not say. Reading or changing the user's files needs the
/// `documents`, `downloads` or `desktop` permission for the folder of that name in it (`disk` for anything
/// else); the app's own [`data_dir`] needs none.
///
/// It is the `HOME` variable the system gives every program.
pub fn home_dir() -> Option<String> {
    sys::env(c"HOME").filter(|home| !home.is_empty())
}

/// Ends the app at once with an exit code (0 = success). Its windows are closed by the system.
pub fn exit(code: i32) -> ! {
    meokit::sys::exit(code)
}
