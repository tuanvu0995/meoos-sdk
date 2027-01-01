//! Capturing the screen (include/win.h, "Capture"): the whole screen, a rectangle or one window, as XRGB8888
//! pixels. System apps and apps the user granted Screen Recording are let through, and nobody behind a locked
//! screen; everyone else gets `Error::Denied`. To keep a window out of every capture: `Ui::no_capture`.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// `struct win_capture_req`. Must match win.h field by field.
#[repr(C)]
#[derive(Default)]
struct RawReq {
    size: u32,
    source: u32,
    flags: u32,
    win: i32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

#[repr(C)]
#[derive(Default)]
struct RawInfo {
    w: i32,
    h: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RawTarget {
    id: i32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    z: i32,
    flags: u32,
    title: [u8; 48],
}

extern "C" {
    fn win_capture(req: *const RawReq, dst: *mut u32, pitch: i32, w: i32, h: i32, out: *mut RawInfo) -> i32;
    fn win_capture_targets(out: *mut RawTarget, max: i32) -> i32;
}

/// What to capture.
#[derive(Clone, Copy, Debug)]
pub enum Source {
    Screen,
    /// x, y, w, h in screen pixels.
    Rect(i32, i32, i32, i32),
    Window(i32),
}

/// Why nothing was captured (`WIN_CAP_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    NoDisplay,
    Denied,
    Busy,
    Bad,
    Locked,
    NoWindow,
    Size,
    NoMemory,
}

fn error(r: i32) -> Error {
    match r {
        -1 => Error::NoDisplay,
        -2 => Error::Denied,
        -3 => Error::Busy,
        -5 => Error::Locked,
        -6 => Error::NoWindow,
        -7 => Error::Size,
        _ => Error::Bad,
    }
}

/// A picture: `w` x `h` pixels, row after row.
pub struct Picture {
    pub px: Vec<u32>,
    pub w: i32,
    pub h: i32,
}

/// Capture `source` into `picture` again, reusing its memory while the size stays the same: for a recording.
pub fn capture_into(source: Source, picture: &mut Picture) -> Result<(), Error> {
    let req = request(source);
    let fits = picture.w > 0 && picture.px.len() == picture.w as usize * picture.h as usize;
    if fits {
        let r = unsafe { win_capture(&req, picture.px.as_mut_ptr(), picture.w * 4, picture.w, picture.h, core::ptr::null_mut()) };
        match r {
            0 => return Ok(()),
            -7 => {}
            r => return Err(error(r)),
        }
    }
    *picture = capture(source)?;
    Ok(())
}

fn request(source: Source) -> RawReq {
    let mut req = RawReq { size: core::mem::size_of::<RawReq>() as u32, ..RawReq::default() };
    match source {
        Source::Screen => {}
        Source::Window(id) => (req.source, req.win) = (1, id),
        Source::Rect(x, y, w, h) => (req.source, req.x, req.y, req.w, req.h) = (2, x, y, w, h),
    }
    req
}

/// Capture `source`. The size is asked first, so a window that changes its size in between is asked again.
pub fn capture(source: Source) -> Result<Picture, Error> {
    let req = request(source);
    let mut last = Error::Busy;
    for _ in 0..3 {
        let mut info = RawInfo::default();
        let r = unsafe { win_capture(&req, core::ptr::null_mut(), 0, 0, 0, &mut info) };
        // without a buffer the answer to a good source is "that is not its size"
        if r != -7 {
            return Err(error(r));
        }
        let n = info.w.max(0) as usize * info.h.max(0) as usize;
        let mut px = Vec::new();
        if px.try_reserve_exact(n).is_err() {
            return Err(Error::NoMemory);
        }
        px.resize(n, 0);
        let r = unsafe { win_capture(&req, px.as_mut_ptr(), info.w * 4, info.w, info.h, core::ptr::null_mut()) };
        if r == 0 {
            return Ok(Picture { px, w: info.w, h: info.h });
        }
        last = error(r);
        if last != Error::Size && last != Error::Busy {
            break;
        }
    }
    Err(last)
}

/// A window that can be captured: its whole frame on the screen.
pub struct Target {
    pub id: i32,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub z: i32,
    /// A window of this app.
    pub own: bool,
    pub title: String,
}

/// The windows that can be captured, back to front.
pub fn targets() -> Result<Vec<Target>, Error> {
    let empty = RawTarget { id: 0, x: 0, y: 0, w: 0, h: 0, z: 0, flags: 0, title: [0; 48] };
    // with room for none it says how many there are; a few spare, for those opened meanwhile
    let total = unsafe { win_capture_targets(core::ptr::null_mut(), 0) };
    if total < 0 {
        return Err(error(total));
    }
    let mut raw = vec![empty; total as usize + 8];
    let n = unsafe { win_capture_targets(raw.as_mut_ptr(), raw.len() as i32) };
    if n < 0 {
        return Err(error(n));
    }
    Ok(raw[..n as usize]
        .iter()
        .map(|t| {
            let len = t.title.iter().position(|b| *b == 0).unwrap_or(t.title.len());
            let title = String::from_utf8_lossy(&t.title[..len]).into_owned();
            Target { id: t.id, x: t.x, y: t.y, w: t.w, h: t.h, z: t.z, own: t.flags & 1 != 0, title }
        })
        .collect())
}
