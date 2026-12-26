//! The one kind of name that `fs::Folder` takes: the name of an entry, nothing that leads elsewhere.

/// Is `name` the name of an entry of a folder? Not empty, not `.` or `..`, and no `/` or NUL in it.
pub fn is_entry_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\0'])
}
