//! What threads share data with: `Mutex`, `Condvar` and `Once`, over `c3thread.h`. Without contention no system
//! call is made.
//!
//! SDK: stable

use core::cell::UnsafeCell;
use core::marker::PhantomData;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::AtomicU32;

extern "C" {
    fn c3_mutex_lock(m: *mut u32);
    fn c3_mutex_unlock(m: *mut u32);
    fn c3_cond_wait(c: *mut u32, m: *mut u32);
    fn c3_cond_signal(c: *mut u32);
    fn c3_cond_broadcast(c: *mut u32);
    fn c3_once(once: *mut u32, run: extern "C" fn());
}

/// Data that one thread at a time reaches. Not recursive.
pub struct Mutex<T> {
    state: AtomicU32,
    data: UnsafeCell<T>,
}

// SAFETY: the lock gives the data to one thread at a time
unsafe impl<T: Send> Send for Mutex<T> {}
unsafe impl<T: Send> Sync for Mutex<T> {}

/// The lock while it is held. It stays with the thread that took it.
pub struct Guard<'a, T> {
    mutex: &'a Mutex<T>,
    /// A guard is not `Send`, and `Sync` only as the data is: see below.
    local: PhantomData<*const ()>,
}

// SAFETY: a shared guard gives only shared access to the data
unsafe impl<T: Sync> Sync for Guard<'_, T> {}

impl<T> Mutex<T> {
    pub const fn new(data: T) -> Mutex<T> {
        Mutex { state: AtomicU32::new(0), data: UnsafeCell::new(data) }
    }

    pub fn lock(&self) -> Guard<'_, T> {
        unsafe { c3_mutex_lock(self.state.as_ptr()) };
        Guard { mutex: self, local: PhantomData }
    }
}

impl<T> Deref for Guard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        // SAFETY: the guard holds the lock
        unsafe { &*self.mutex.data.get() }
    }
}

impl<T> DerefMut for Guard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: the guard holds the lock, and is borrowed mutably itself
        unsafe { &mut *self.mutex.data.get() }
    }
}

impl<T> Drop for Guard<'_, T> {
    fn drop(&mut self) {
        unsafe { c3_mutex_unlock(self.mutex.state.as_ptr()) };
    }
}

/// Where threads wait for each other. Use one `Condvar` with one `Mutex`.
#[derive(Default)]
pub struct Condvar {
    sequence: AtomicU32,
}

impl Condvar {
    pub const fn new() -> Condvar {
        Condvar { sequence: AtomicU32::new(0) }
    }

    /// Give the lock up until signalled, and take it again. It may return without a signal: wait in a loop.
    pub fn wait<'a, T>(&self, guard: Guard<'a, T>) -> Guard<'a, T> {
        unsafe { c3_cond_wait(self.sequence.as_ptr(), guard.mutex.state.as_ptr()) };
        guard
    }

    pub fn notify_one(&self) {
        unsafe { c3_cond_signal(self.sequence.as_ptr()) };
    }

    pub fn notify_all(&self) {
        unsafe { c3_cond_broadcast(self.sequence.as_ptr()) };
    }
}

/// Runs a function once, whoever asks first; the others wait until it has run.
#[derive(Default)]
pub struct Once {
    state: AtomicU32,
}

impl Once {
    pub const fn new() -> Once {
        Once { state: AtomicU32::new(0) }
    }

    pub fn call_once(&self, run: extern "C" fn()) {
        unsafe { c3_once(self.state.as_ptr(), run) };
    }
}
