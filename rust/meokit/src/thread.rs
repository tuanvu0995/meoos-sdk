//! Threads of a program, over `c3thread.h`. A thread shares the whole memory of the process and ends with it.
//! Windows, drawing and the rest of the toolkit stay on the first thread. A restricted player may make threads,
//! at most 8 with the first one.
//!
//! SDK: stable

use alloc::boxed::Box;
use core::ffi::c_void;

extern "C" {
    fn c3_thread_create(out: *mut *mut c_void, run: extern "C" fn(*mut c_void) -> *mut c_void, arg: *mut c_void,
                        stack: usize) -> i32;
    fn c3_thread_join(thread: *mut c_void) -> *mut c_void;
    fn c3_cores() -> i32;
}

/// The processor cores this process may run on, at least 1.
pub fn cores() -> usize {
    unsafe { c3_cores().max(1) as usize }
}

/// A running thread. Dropping it waits for the thread to end.
#[must_use = "dropping the handle waits for the thread to end"]
pub struct JoinHandle {
    raw: *mut c_void,
}

type Work = Box<dyn FnOnce() + Send>;

extern "C" fn run(arg: *mut c_void) -> *mut c_void {
    // SAFETY: `arg` is the box that `spawn` gave up, and only this thread has it
    let work = unsafe { Box::from_raw(arg.cast::<Work>()) };
    work();
    core::ptr::null_mut()
}

/// Run `work` in a thread of its own. The error is a positive errno: all the threads the process may have, or no
/// memory.
pub fn spawn(work: impl FnOnce() + Send + 'static) -> Result<JoinHandle, i32> {
    let arg = Box::into_raw(Box::new(Box::new(work) as Work)).cast::<c_void>();
    let mut raw = core::ptr::null_mut();
    // SAFETY: `run` takes exactly what `arg` is
    match unsafe { c3_thread_create(&mut raw, run, arg, 0) } {
        0 => Ok(JoinHandle { raw }),
        e => {
            // SAFETY: no thread was made: the box is still ours
            drop(unsafe { Box::from_raw(arg.cast::<Work>()) });
            Err(-e)
        }
    }
}

impl JoinHandle {
    /// Wait for the thread to end.
    pub fn join(self) {}
}

impl Drop for JoinHandle {
    fn drop(&mut self) {
        // SAFETY: each thread is joined once, here
        unsafe { c3_thread_join(self.raw) };
    }
}
