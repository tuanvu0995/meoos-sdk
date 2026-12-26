//! The back buffer's memory. It is the size of the window, so it is not kept in the heap: the allocator
//! gives back only what is free at the heap's end, and a freed buffer in the middle would stay with the
//! process. It is mapped on its own, only while frames are being drawn (`ui/frame.rs`). Apps built into the
//! kernel have no mappings of their own and take it from the heap.

#[cfg(not(feature = "kernel-apps"))]
extern "C" {
    // user/lib/pages.c
    fn c3_pages_map(bytes: usize) -> *mut u32;
    fn c3_pages_unmap(p: *mut u32, bytes: usize);
}

/// Pixels that can be given back to the system at any time.
pub(super) struct Buffer {
    #[cfg(not(feature = "kernel-apps"))]
    ptr: *mut u32,
    #[cfg(not(feature = "kernel-apps"))]
    len: usize,
    #[cfg(feature = "kernel-apps")]
    heap: alloc::vec::Vec<u32>,
}

#[cfg(not(feature = "kernel-apps"))]
impl Buffer {
    pub(super) const fn new() -> Buffer {
        Buffer { ptr: core::ptr::null_mut(), len: 0 }
    }
    /// Have `len` pixels (their content is undefined to the caller). False when there is no memory.
    pub(super) fn ensure(&mut self, len: usize) -> bool {
        if self.len != len {
            self.release();
            let ptr = unsafe { c3_pages_map(len * 4) };
            if !ptr.is_null() {
                (self.ptr, self.len) = (ptr, len);
            }
        }
        self.len == len
    }
    pub(super) fn release(&mut self) {
        if self.len != 0 {
            unsafe { c3_pages_unmap(self.ptr, self.len * 4) }
            (self.ptr, self.len) = (core::ptr::null_mut(), 0);
        }
    }
    pub(super) fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub(super) fn pixels(&mut self) -> &mut [u32] {
        if self.len == 0 {
            return &mut [];
        }
        // mapped, `len` pixels long, and ours until `release`
        unsafe { core::slice::from_raw_parts_mut(self.ptr, self.len) }
    }
}

#[cfg(feature = "kernel-apps")]
impl Buffer {
    pub(super) const fn new() -> Buffer {
        Buffer { heap: alloc::vec::Vec::new() }
    }
    pub(super) fn ensure(&mut self, len: usize) -> bool {
        if self.heap.len() != len {
            self.release();
            self.heap = alloc::vec![0; len];
        }
        true
    }
    pub(super) fn release(&mut self) {
        self.heap = alloc::vec::Vec::new();
    }
    pub(super) fn is_empty(&self) -> bool {
        self.heap.is_empty()
    }
    pub(super) fn pixels(&mut self) -> &mut [u32] {
        &mut self.heap
    }
}

#[cfg(not(feature = "kernel-apps"))]
impl Drop for Buffer {
    fn drop(&mut self) {
        self.release();
    }
}
