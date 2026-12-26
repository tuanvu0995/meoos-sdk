//! Files and folders. Paths are absolute, `/` separated, at most 127 bytes; a name is at most 63 bytes.
//! An app's own folder is [`crate::app::data_dir`]. This is the OS's own file module, re-exported: whole-file
//! functions ([`read`], [`write`], [`save`]), [`Replacement`] for a large file replaced all at once, and
//! [`File`] for appending, positions and [`File::sync`].

pub use senkit::fs::*;

/// The same as [`save`], under the SDK's earlier name. New code calls `save`.
///
/// "Like [`write`], but for what the user asked to save: the file is replaced all at once, and the new content
/// under its name is on stable storage when this returns" (the OS's documentation of `save`). The one
/// exception: an error from the wait after the rename, when the new content has the name already but may not
/// survive a power cut. The folder must be writable.
pub fn write_atomic(path: &str, data: &[u8]) -> Result<()> {
    save(path, data)
}
