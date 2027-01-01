//! Cameras (kernel side: include/camera.h, docs/camera-design.md).
//!
//! ```ignore
//! use meokit::camera::{self, Camera};
//! let first = camera::list().into_iter().next().ok_or(())?;
//! let mut cam = Camera::open(first.id)?;          // asks the user on first use
//! let mode = cam.modes()?[0];
//! cam.start(&mode)?;
//! if let Some(frame) = cam.frame(100)? { /* frame.data: YUY2 pixels or one JPEG image */ }
//! ```
//! One program holds a camera at a time. Dropping the `Camera` gives it back. A frame is exactly what the
//! camera sent: decode it here, in the app, with `c3pixel` (`yuv`, `jpeg_dec`, `mjpeg`).

use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{c_int, c_ulong, c_void};

const MAX_CAMERAS: usize = 4;
const MAX_MODES: usize = 32;
const BUFFERS: usize = 3;
const FMT_YUY2: u32 = 0x3259_5559;
const FMT_MJPG: u32 = 0x4750_4A4D;
const IOC_MODES: c_ulong = 0xC310;
const IOC_START: c_ulong = 0xC311;
const IOC_STOP: c_ulong = 0xC312;
const IOC_FRAME: c_ulong = 0xC313;

#[repr(C)]
#[derive(Clone, Copy)]
struct RawInfo {
    id: u32,
    flags: u32,
    name: [u8; 32],
    user: [u8; 32],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct RawMode {
    format: u32,
    width: u16,
    height: u16,
    interval: u32,
    frame_max: u32,
}

#[repr(C)]
struct RawModeList {
    out: u64,
    max: u32,
    count: u32,
}

#[repr(C)]
#[derive(Default)]
struct RawStream {
    buf: [u64; BUFFERS],
    buf_size: u32,
    mode: u32,
}

#[repr(C)]
#[derive(Default)]
struct RawFrame {
    timeout_ms: u32,
    index: u32,
    size: u32,
    seq: u32,
    flags: u32,
    reserved: u32,
    timestamp_us: u64,
}

const _: () = assert!(core::mem::size_of::<RawInfo>() == 72 && core::mem::size_of::<RawMode>() == 16);
const _: () = assert!(core::mem::size_of::<RawStream>() == 32 && core::mem::size_of::<RawFrame>() == 32);

extern "C" {
    fn c3_cam_list(out: *mut RawInfo, max: c_int) -> c_int;
    fn c3_cam_open(id: u32) -> c_int;
    fn c3_cam_ioctl(fd: c_int, req: c_ulong, arg: *mut c_void) -> c_int;
    fn c3_cam_close(fd: c_int) -> c_int;
}

/// Why a camera could not be used.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The user has not allowed this app to use the camera, or has withdrawn it.
    Denied,
    /// Another program holds the camera.
    Busy,
    /// The camera was unplugged.
    Gone,
    /// The bus cannot carry this mode.
    NoBandwidth,
    /// The system stopped the stream: the screen was locked or the user logged out.
    Stopped,
    Io,
}

fn check(r: c_int) -> Result<c_int, Error> {
    match r {
        0.. => Ok(r),
        -13 => Err(Error::Denied),
        -16 => Err(Error::Busy),
        -19 => Err(Error::Gone),
        -28 => Err(Error::NoBandwidth),
        -1 | -32 => Err(Error::Stopped),
        _ => Err(Error::Io),
    }
}

/// A camera that is present.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Info {
    pub id: u32,
    pub name: String,
    pub busy: bool,
    /// The app that holds it; empty when free, and to programs that are not system apps.
    pub user: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    /// 4:2:2, 2 bytes per pixel.
    Yuy2,
    /// One JPEG image per frame, possibly without Huffman tables.
    Mjpeg,
}

/// One format, size and frame rate a camera offers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mode {
    pub format: Format,
    pub width: u32,
    pub height: u32,
    /// Frames per second, rounded.
    pub fps: u32,
    index: u32,
}

/// The newest frame of a running stream. It borrows the camera: ask for the next one when done with it.
pub struct Frame<'a> {
    pub data: &'a [u8],
    /// Counts every frame the camera completed; a gap is frames that were not taken.
    pub seq: u32,
    /// Uptime when the frame arrived.
    pub timestamp_us: u64,
}

fn text(b: &[u8]) -> String {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..n]).into_owned()
}

/// The cameras present.
///
/// SDK: experimental
pub fn list() -> Vec<Info> {
    let mut raw = [RawInfo { id: 0, flags: 0, name: [0; 32], user: [0; 32] }; MAX_CAMERAS];
    let n = unsafe { c3_cam_list(raw.as_mut_ptr(), MAX_CAMERAS as c_int) }.max(0) as usize;
    raw.iter()
        .take(n.min(MAX_CAMERAS))
        .map(|r| Info { id: r.id, name: text(&r.name), busy: r.flags & 1 != 0, user: text(&r.user) })
        .collect()
}

/// An open camera.
pub struct Camera {
    fd: c_int,
    buffers: [*const u8; BUFFERS],
    buffer_size: usize,
}

impl Camera {
    /// Take the camera. A sandboxed app is asked for on first use.
    ///
    /// SDK: experimental
    pub fn open(id: u32) -> Result<Camera, Error> {
        let fd = check(unsafe { c3_cam_open(id) })?;
        Ok(Camera { fd, buffers: [core::ptr::null(); BUFFERS], buffer_size: 0 })
    }

    fn request<T>(&self, req: c_ulong, arg: *mut T) -> Result<(), Error> {
        check(unsafe { c3_cam_ioctl(self.fd, req, arg as *mut c_void) }).map(|_| ())
    }

    pub fn modes(&self) -> Result<Vec<Mode>, Error> {
        let mut raw = [RawMode::default(); MAX_MODES];
        let mut list = RawModeList { out: raw.as_mut_ptr() as u64, max: MAX_MODES as u32, count: 0 };
        self.request(IOC_MODES, &mut list)?;
        Ok(raw
            .iter()
            .take(list.count as usize)
            .enumerate()
            .filter_map(|(i, m)| {
                let format = match m.format {
                    FMT_YUY2 => Format::Yuy2,
                    FMT_MJPG => Format::Mjpeg,
                    _ => return None,
                };
                let fps = (10_000_000 + m.interval / 2) / m.interval.max(1);
                Some(Mode { format, width: m.width.into(), height: m.height.into(), fps, index: i as u32 })
            })
            .collect())
    }

    /// Stop the stream that runs, if any, and begin one in this mode.
    pub fn start(&mut self, mode: &Mode) -> Result<(), Error> {
        self.stop();
        let mut s = RawStream { mode: mode.index, ..RawStream::default() };
        self.request(IOC_START, &mut s)?;
        self.buffers = s.buf.map(|a| a as usize as *const u8);
        self.buffer_size = s.buf_size as usize;
        Ok(())
    }

    /// Stop streaming and keep the camera.
    pub fn stop(&mut self) {
        // a failure leaves nothing to do: the descriptor's close stops the stream as well
        let _ = self.request(IOC_STOP, core::ptr::null_mut::<u8>());
        self.buffers = [core::ptr::null(); BUFFERS];
        self.buffer_size = 0;
    }

    /// The newest frame not seen yet, waiting at most `timeout_ms` for one.
    pub fn frame(&mut self, timeout_ms: u32) -> Result<Option<Frame<'_>>, Error> {
        let mut f = RawFrame { timeout_ms, ..RawFrame::default() };
        let r = unsafe { c3_cam_ioctl(self.fd, IOC_FRAME, &mut f as *mut RawFrame as *mut c_void) };
        if r == -11 || r == -4 {
            return Ok(None); // none within the time, or a signal
        }
        check(r)?;
        let base = *self.buffers.get(f.index as usize).ok_or(Error::Io)?;
        if base.is_null() || f.size as usize > self.buffer_size {
            return Err(Error::Io);
        }
        // Mapped read-only by the kernel, `buffer_size` bytes, until stop() or the next frame(), both of which
        // need `&mut self`, which the returned frame holds.
        let data = unsafe { core::slice::from_raw_parts(base, f.size as usize) };
        Ok(Some(Frame { data, seq: f.seq, timestamp_us: f.timestamp_us }))
    }
}

/// Readable when a frame is ready, hang-up when unplugged, error when the system stopped the stream.
impl crate::poll::Pollable for Camera {
    fn poll_fd(&self) -> core::ffi::c_int {
        self.fd
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.stop();
        unsafe { c3_cam_close(self.fd) };
    }
}
