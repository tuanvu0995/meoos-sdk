//! The drag and drop calls of `include/win.h`, "Drag and drop" (`user/lib/win.c`).

/// `struct win_drag_desc`.
#[repr(C)]
pub(super) struct RawDrag {
    pub size: u32,
    pub kind: u32,
    pub ops: u32,
    pub count: u32,
    pub data: *const u8,
    pub bytes: u32,
    pub label: *const u8,
    pub icon: *const u32,
}

extern "C" {
    pub(super) fn win_drag_begin(win: i32, desc: *const RawDrag) -> i32;
    pub(super) fn win_drag_answer(win: i32, op: i32, word: i32) -> i32;
    pub(super) fn win_drag_peek(serial: u32, out: *mut u8, max: i32) -> i32;
    pub(super) fn win_drag_take(token: u32, out: *mut u8, max: i32) -> i32;
    pub(super) fn win_drag_open(token: u32, index: i32) -> i32;
}
