//! Random bytes from the kernel's cryptographic generator (lib/random.c). Independent of the network:
//! it works as soon as the kernel has hardware entropy (virtio-rng or the CPU's random instruction).

use core::ffi::{c_int, c_uint, c_void};

extern "C" {
    fn getrandom(buf: *mut c_void, n: usize, flags: c_uint) -> c_int;
}

const GRND_NONBLOCK: c_uint = 1;

/// Fill `buf` with random bytes, good for keys, salts and nonces. Returns false, without waiting, if the
/// generator has no hardware entropy yet: the buffer is then unchanged and must not be used as random. Never substitute another source.
#[must_use]
pub fn fill(buf: &mut [u8]) -> bool {
    if buf.is_empty() {
        return true;
    }
    unsafe { getrandom(buf.as_mut_ptr() as *mut c_void, buf.len(), GRND_NONBLOCK) == buf.len() as c_int }
}

/// A fixed-size array of random bytes, or None if the generator is not seeded yet.
pub fn bytes<const N: usize>() -> Option<[u8; N]> {
    let mut b = [0u8; N];
    if fill(&mut b) {
        Some(b)
    } else {
        None
    }
}
