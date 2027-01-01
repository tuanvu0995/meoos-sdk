//! How the system writes the size of a file or an app: "12B", "4.1K", "38.2M", "225K".
//!
//! Units are B, K, M and G, in steps of 1024. A value below 100 has one decimal, a value of 100 or more has
//! none. Both are cut off, not rounded, so a size never reads as more than it is or jumps to the next unit
//! early. Pure logic, tested on the host (tools/test_size.rs).
use alloc::format;
use alloc::string::String;

/// The size in the largest unit it fills: everything below 1M stays in K.
pub fn short(bytes: u64) -> String {
    const UNITS: [(u64, char); 3] = [(1 << 30, 'G'), (1 << 20, 'M'), (1 << 10, 'K')];
    for (unit, letter) in UNITS {
        if bytes >= unit {
            let whole = bytes / unit;
            return if whole < 100 {
                format!("{}.{}{}", whole, (bytes % unit) * 10 / unit, letter)
            } else {
                format!("{}{}", whole, letter)
            };
        }
    }
    format!("{}B", bytes)
}

/// A size as the design writes it for disks: "96M", "1.5G", "465G"; one decimal only under 10, cut off.
pub fn disk(bytes: u64) -> alloc::string::String {
    const UNITS: [(u64, char); 4] = [(1 << 40, 'T'), (1 << 30, 'G'), (1 << 20, 'M'), (1 << 10, 'K')];
    for (unit, letter) in UNITS {
        if bytes >= unit {
            let (whole, tenth) = (bytes / unit, (bytes % unit) * 10 / unit);
            return if whole < 10 && tenth > 0 {
                alloc::format!("{}.{}{}", whole, tenth, letter)
            } else {
                alloc::format!("{}{}", whole, letter)
            };
        }
    }
    alloc::format!("{}B", bytes)
}
