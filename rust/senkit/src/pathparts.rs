//! Taking a path apart into the folder and the name of the entry it names, for what removes, moves or makes that
//! entry: a wrong split there hits a neighbour or another tree. Pure logic, tested on the host by
//! `tools/test-input.sh`; `rust/shtools` includes this file too.

/// The folder and the name of the entry `path` names, `/` at its end aside: "." is the folder of a bare name.
/// `None` when the path names no entry of a folder: empty, "/", or a last name "." or "..".
pub fn split_entry(path: &str) -> Option<(&str, &str)> {
    let path = path.trim_end_matches('/');
    let (folder, name) = match path.rfind('/') {
        Some(i) => {
            let folder = path[..i].trim_end_matches('/');
            (if folder.is_empty() { "/" } else { folder }, &path[i + 1..])
        }
        None => (".", path),
    };
    (!matches!(name, "" | "." | "..")).then_some((folder, name))
}
