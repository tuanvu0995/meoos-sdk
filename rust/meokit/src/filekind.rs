//! What a record type of the file system (`VT_*`, include/vfs.h) means to the toolkit. Pure, so that it is tested
//! on the host (tools/test_filekind.rs).

pub const VT_FILE: u8 = 1;
const VT_DIR: u8 = 2;
const VT_DEV: u8 = 3;
/// A symbolic link, reported as itself.
const VT_LINK: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flags {
    pub is_dir: bool,
    pub is_device: bool,
    pub is_link: bool,
}

/// A link is only a link: what it leads to is not looked at, so it is neither folder nor device.
pub fn flags(record: u8) -> Flags {
    Flags { is_dir: record == VT_DIR, is_device: record == VT_DEV, is_link: record == VT_LINK }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_flag_for_each_type_and_none_for_a_file() {
        let of = |r| (flags(r).is_dir, flags(r).is_device, flags(r).is_link);
        assert_eq!(of(1), (false, false, false));
        assert_eq!(of(2), (true, false, false));
        assert_eq!(of(3), (false, true, false));
        assert_eq!(of(4), (false, false, true));
    }
}
