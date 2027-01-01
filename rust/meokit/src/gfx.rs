//! Drawing: a thin, safe wrapper over the kernel's gfx.h (anti-aliased shapes, alpha blending, fixed-width text).

use core::ffi::{c_char, c_int, c_void};

/// The pixels of a window, as `Ui::canvas` returns them. Colors are `0xAARRGGBB`.
///
/// SDK: stable
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Surface {
    px: *mut u32,
    /// The C struct's size and stride, and its clip below: **real** pixels (`scale`).
    pw: c_int,
    ph: c_int,
    stride: c_int,
    cx0: c_int,
    cy0: c_int,
    cx1: c_int,
    cy1: c_int,
    /// Interface size in percent; 0 = 100 (include/gfx.h). The last field of the C struct.
    scale: c_int,
    // Below: the toolkit's own, after the C struct (include/gfx.h), which C code never sees.
    /// Every clip stays inside this rectangle (a scroll area); a negative width: no limit.
    bx: c_int,
    by: c_int,
    bw: c_int,
    bh: c_int,
    /// Draw-off: commands are folded into `hash` and touch no pixel (`Surface::set_draw`).
    off: c_int,
    /// The hash of the commands since `set_draw` (repaint.rs).
    hash: u64,
    /// While not null, every command is listed here (`Ui::redraw_changed_only`).
    /// (A `Vec<Command>`: untyped, so that the struct stays one C can be handed.)
    log: *mut core::ffi::c_void,
    /// The bytes of the command about to be recorded, and how many characters they are.
    pending: u64,
    chars: i32,
    /// Nothing is drawn outside this rectangle, whatever the clip; a negative width: no limit.
    lx: c_int,
    ly: c_int,
    lw: c_int,
    lh: c_int,
    /// The size in logical pixels: what every drawing call and every layout uses. At 100 % it is the real one.
    pub w: c_int,
    pub h: c_int,
}

extern "C" {
    fn gfx_cells(s: *mut Surface, x: c_int, y: c_int, w: c_int, h: c_int, color: u32);
    fn gfx_set_scale(s: *mut Surface, percent: c_int);
    fn gfx_px(v: c_int, percent: c_int) -> c_int;
    fn gfx_unpx(p: c_int, percent: c_int) -> c_int;
    fn win_client_size(id: c_int, w: *mut c_int, h: *mut c_int) -> c_int;
    fn gfx_clip(s: *mut Surface, x: c_int, y: c_int, w: c_int, h: c_int);
    fn gfx_clip_reset(s: *mut Surface);
    fn gfx_clear(s: *mut Surface, color: u32);
    fn gfx_fill(s: *mut Surface, x: c_int, y: c_int, w: c_int, h: c_int, color: u32);
    fn gfx_rrect(s: *mut Surface, x: c_int, y: c_int, w: c_int, h: c_int, r: c_int, color: u32);
    fn gfx_rrect_border(s: *mut Surface, x: c_int, y: c_int, w: c_int, h: c_int, r: c_int, t: c_int, color: u32);
    fn gfx_shadow(s: *mut Surface, x: c_int, y: c_int, w: c_int, h: c_int, r: c_int, blur: c_int, dy: c_int, color: u32);
    fn gfx_gradient_v(s: *mut Surface, x: c_int, y: c_int, w: c_int, h: c_int, top: u32, bottom: u32);
    fn gfx_line(s: *mut Surface, x0: c_int, y0: c_int, x1: c_int, y1: c_int, t: c_int, color: u32);
    fn gfx_text_n(s: *mut Surface, font: c_int, x: c_int, y: c_int, text: *const c_char, bytes: c_int, color: u32) -> c_int;
    fn gfx_text_width_n(font: c_int, text: *const c_char, bytes: c_int) -> c_int;
    fn gfx_font_height(font: c_int) -> c_int;
    fn gfx_font_advance(font: c_int) -> c_int;
    fn gfx_glyph_find(font: c_int, cp: u32, bits: *mut *const u8) -> *const c_void;
    fn win_surface(id: c_int, out: *mut Surface) -> c_int;
    // include/icons.h: the design's line icons (gui/icons12.c, generated)
    fn icon_draw(s: *mut Surface, size: c_int, name: *const c_char, x: c_int, y: c_int, color: u32);
}

// Icon sizes of include/icons.h.
pub const ICON10: c_int = 10;
const ICON28: c_int = 28;
pub const ICON12: c_int = 12;

/// An icon name as a C string. Names are short ASCII words; a longer one is cut and then draws nothing.
fn icon_name(name: &str) -> [u8; 16] {
    let mut buf = [0u8; 16];
    let n = name.len().min(buf.len() - 1);
    buf[..n].copy_from_slice(&name.as_bytes()[..n]);
    buf
}

/// Colors are 0xAARRGGBB.
pub type Color = u32;
/// An opaque color, for one that must not follow the theme, such as in a chart.
///
/// SDK: stable
pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    0xFF00_0000 | ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}
/// A color with alpha, for one that must not follow the theme.
///
/// SDK: stable
pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

/// A font of the system.
///
/// SDK: stable
#[derive(Clone, Copy, PartialEq)]
pub enum Font {
    Body = 0,
    Bold = 1,
    Small = 2,
    Large = 3,
    /// The small face's cell in a heavier weight. Name it by use: `theme_tokens::FONT_BAR`.
    SemiBold = 4,
}

// the places include/gfx.h asserts for struct gfx_surface, so that the two cannot drift apart
const _: () = assert!(core::mem::offset_of!(Surface, scale) == 36 && core::mem::offset_of!(Surface, bx) == 40);

impl Surface {
    /// A surface of nothing yet, at 100 %.
    fn blank() -> Surface {
        Surface { px: core::ptr::null_mut(), pw: 0, ph: 0, stride: 0, cx0: 0, cy0: 0, cx1: 0, cy1: 0, scale: 0, bx: 0, by: 0, bw: -1, bh: 0, off: 0, hash: crate::repaint::EMPTY, log: core::ptr::null_mut(), pending: crate::repaint::EMPTY, chars: 0, lx: 0, ly: 0, lw: -1, lh: 0, w: 0, h: 0 }
    }
    /// The pixels of window `id` (None if the window is gone).
    pub fn of_window(id: i32) -> Option<Surface> {
        let mut s = Surface::blank();
        if unsafe { win_surface(id, &mut s) } < 0 || unsafe { win_client_size(id, &mut s.w, &mut s.h) } < 0 {
            None
        } else {
            Some(s)
        }
    }
    /// A surface over your own pixel buffer (`w * h` values, 0x00RRGGBB).
    pub fn over(px: &mut [u32], w: i32, h: i32) -> Surface {
        Surface { px: px.as_mut_ptr(), pw: w, ph: h, stride: w, cx1: w, cy1: h, w, h, ..Surface::blank() }
    }
    /// A surface of `w * h` logical pixels at `percent` without pixels, for runs that must not draw: commands
    /// are recorded, and rows read as empty. It must be replaced before anything is drawn.
    pub(crate) fn detached(w: i32, h: i32, percent: i32) -> Surface {
        let mut s = Surface::blank();
        s.set_scale(percent);
        (s.w, s.h, s.pw, s.ph) = (w, h, s.to_real(w), s.to_real(h));
        (s.stride, s.cx1, s.cy1) = (s.pw, s.pw, s.ph);
        s.off = 1; // whatever is drawn before it is replaced goes nowhere
        s
    }
    /// The part of a window's buffer of `pw * ph` real pixels that its content of `w * h` logical ones is drawn
    /// into: all of it but `edge` logical columns at the left and at the right and `edge` rows at the bottom.
    pub(crate) fn inside(px: &mut [u32], (pw, ph): (i32, i32), (w, h): (i32, i32), edge: i32, percent: i32) -> Surface {
        let mut s = Surface::blank();
        s.set_scale(percent);
        let e = s.to_real(edge);
        assert!(px.len() >= (pw * ph) as usize && pw > 2 * e && ph > e && edge >= 0);
        s.px = unsafe { px.as_mut_ptr().add(e as usize) };
        (s.pw, s.ph, s.stride) = (pw - 2 * e, ph - e, pw);
        (s.cx1, s.cy1, s.w, s.h) = (s.pw, s.ph, w, h);
        s
    }
    /// The interface size in percent that the drawing calls turn logical pixels into real ones with.
    pub fn percent(&self) -> i32 {
        if self.scale == 0 { 100 } else { self.scale }
    }
    fn scaled(&self) -> bool {
        self.percent() != 100
    }
    /// Draw at `percent` (90, 100, 125 or 150) from here on. For a surface of your own.
    pub fn set_scale(&mut self, percent: i32) {
        unsafe { gfx_set_scale(self, percent) }
    }
    /// The size of the pixels themselves.
    pub fn real_size(&self) -> (i32, i32) {
        (self.pw, self.ph)
    }
    /// The real position of the logical edge `v` (gfx.h, `gfx_px`).
    pub(crate) fn to_real(&self, v: i32) -> i32 {
        if self.scaled() { unsafe { gfx_px(v, self.percent()) } } else { v }
    }
    /// The logical pixel that holds the real pixel `p`.
    pub(crate) fn to_logical(&self, p: i32) -> i32 {
        if self.scaled() { unsafe { gfx_unpx(p, self.percent()) } } else { p }
    }
    /// The logical rectangle that covers a rectangle of real pixels.
    pub(crate) fn cover(&self, x0: i32, y0: i32, x1: i32, y1: i32) -> (i32, i32, i32, i32) {
        (self.to_logical(x0), self.to_logical(y0), self.to_logical(x1 - 1) + 1, self.to_logical(y1 - 1) + 1)
    }
    /// Copy all pixels to `dst` (same size).
    pub fn copy_to(&self, dst: &mut Surface) {
        let n = (self.pw.min(dst.pw)) as usize;
        for y in 0..self.ph.min(dst.ph) {
            unsafe {
                core::ptr::copy_nonoverlapping(
                    self.px.add((y * self.stride) as usize),
                    dst.px.add((y * dst.stride) as usize),
                    n,
                );
            }
        }
    }
    /// Start a frame: with `draw` false the commands are only recorded and touch no pixel.
    pub(crate) fn set_draw(&mut self, draw: bool) {
        self.off = !draw as c_int;
        self.hash = crate::repaint::EMPTY;
    }
    /// The hash of the commands since `set_draw`.
    pub(crate) fn frame_hash(&self) -> u64 {
        self.hash
    }
    /// Fold one command, with the clip it runs under, into the frame's hash. True: draw it.
    pub(crate) fn record(&mut self, op: u32, args: &[i32]) -> bool {
        use crate::repaint::fold;
        let mut h = fold(self.hash, op as u64);
        for a in args.iter().chain([self.cx0, self.cy0, self.cx1, self.cy1].iter()) {
            h = fold(h, *a as u32 as u64);
        }
        self.hash = h;
        let touched = self.list(op, args);
        self.off == 0 && touched
    }
    /// Add the command to the log, with the part of the clip it can touch. False when that is nothing, so
    /// that a frame redrawn in a small area (`set_limit`) does not work through everything outside it.
    fn list(&mut self, op: u32, args: &[i32]) -> bool {
        use crate::repaint::{fold, Damage};
        let (pending, chars) = (core::mem::replace(&mut self.pending, crate::repaint::EMPTY), core::mem::take(&mut self.chars));
        if self.log.is_null() && self.lw < 0 {
            return true;
        }
        let mut h = fold(pending, op as u64);
        for a in args.iter().chain([self.cx0, self.cy0, self.cx1, self.cy1].iter()) {
            h = fold(h, *a as u32 as u64);
        }
        let (x, y, w, h_) = match (op, args) {
            (2..=4 | 6 | 12 | 15 | 16, &[x, y, w, h, ..]) => (x, y, w, h),
            (5, &[x, y, w, h, _, blur, dy, _]) => (x - blur, y + dy - blur, w + 2 * blur, h + 2 * blur),
            (7, &[x0, y0, x1, y1, t, _]) => (x0.min(x1) - t, y0.min(y1) - t, (x0 - x1).abs() + 2 * t + 1, (y0 - y1).abs() + 2 * t + 1),
            (17, &[x, y, w, h, ..]) => (x, y, w, h),
            (18, &[x, y, w, h, percent, _]) => {
                let real = |v| unsafe { gfx_px(v, percent) };
                let (x1, y1) = (self.to_logical(self.to_real(x) + real(w) - 1), self.to_logical(self.to_real(y) + real(h) - 1));
                (x, y, x1 + 1 - x, y1 + 1 - y)
            }
            (8, &[x, y, _]) => (x, y, ICON12, ICON12),
            (9, &[x, y, _]) => (x, y, ICON10, ICON10),
            (10, &[font, x, y, _]) => {
                let (advance, height) = unsafe { (gfx_font_advance(font), gfx_font_height(font)) };
                (x - 1, y - 1, chars * advance + 2, height + 2)
            }
            (11 | 13, &[x, y, size, ..]) => (x, y, size, size),
            _ => (0, 0, self.w, self.h),
        };
        let (cx0, cy0, cx1, cy1) = self.clip_edges();
        let d = Damage { x0: x.max(cx0), y0: y.max(cy0), x1: (x + w).min(cx1), y1: (y + h_).min(cy1) };
        let touched = d.x0 < d.x1 && d.y0 < d.y1;
        if touched && !self.log.is_null() {
            // the list is the surface owner's and outlives the pass it is set for
            unsafe { (*self.log.cast::<alloc::vec::Vec<crate::repaint::Command>>()).push((h, d)) }
        }
        touched
    }
    /// List the commands that follow in `log` (null: stop). `log` must live until it is unset.
    pub(crate) fn set_log(&mut self, log: *mut alloc::vec::Vec<crate::repaint::Command>) {
        self.log = log.cast();
    }
    /// Draw nothing outside `d` until it is taken back with `None`.
    pub(crate) fn set_limit(&mut self, d: Option<crate::repaint::Damage>) {
        (self.lx, self.ly, self.lw, self.lh) = d.map_or((0, 0, -1, 0), |d| (d.x0, d.y0, d.x1 - d.x0, d.y1 - d.y0));
        self.clip_reset();
    }
    /// The bytes a command draws (a text, an icon), folded before its `record`.
    pub(crate) fn record_bytes(&mut self, bytes: &[u8]) {
        self.hash = crate::repaint::fold_bytes(self.hash, bytes);
        self.pending = crate::repaint::fold_bytes(self.pending, bytes);
        self.chars = bytes.iter().filter(|&&b| b & 0xC0 != 0x80).count() as i32;
    }
    /// For pixels written without a command: such a frame is always drawn and compared.
    fn always_changed(&mut self) {
        static SERIAL: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(1);
        let n = SERIAL.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        self.hash = crate::repaint::fold(self.hash, n as u64);
        self.pending = crate::repaint::fold(self.pending, n as u64);
        let _ = self.list(0, &[]);
    }
    /// The current clip as (x0, y0, x1, y1), logical: every pixel it lets through is inside.
    pub(crate) fn clip_edges(&self) -> (i32, i32, i32, i32) {
        if self.cx1 <= self.cx0 || self.cy1 <= self.cy0 {
            return (0, 0, 0, 0);
        }
        self.cover(self.cx0, self.cy0, self.cx1, self.cy1)
    }
    /// The pixels of **real** row `y` for the toolkit's own reading and patching (comparing frames, the caret):
    /// nothing is recorded. Empty if y is outside.
    pub(crate) fn pixels(&mut self, y: i32) -> &mut [u32] {
        if y < 0 || y >= self.ph || self.px.is_null() {
            return &mut [];
        }
        unsafe { core::slice::from_raw_parts_mut(self.px.add((y * self.stride) as usize), self.pw as usize) }
    }
    /// Point the surface at another buffer of the same shape: its clip, hash and limit stay.
    pub(crate) fn retarget(&mut self, px: *mut u32) {
        self.px = px;
    }
    /// Where the pixels are: another place means another surface (maximized, restored).
    pub(crate) fn address(&self) -> usize {
        self.px as usize
    }
    /// One row of **real** pixels (0x00RRGGBB), for code that renders glyphs itself (the Terminal). Empty if y
    /// is outside. A program that uses it keeps its windows at 100 % (`ui::logical_pixels`).
    pub fn row_mut(&mut self, y: i32) -> &mut [u32] {
        if y < 0 || y >= self.ph || self.px.is_null() {
            return &mut [];
        }
        self.always_changed();
        unsafe { core::slice::from_raw_parts_mut(self.px.add((y * self.stride) as usize), self.pw as usize) }
    }
    /// Move `n` rows of pixels from row `src` to row `dst` (the ranges may overlap): scrolling without redrawing.
    /// At another size than 100 % the rows moved are the real ones those rows start at.
    pub fn move_rows(&mut self, dst: i32, src: i32, n: i32) {
        if n <= 0 || dst < 0 || src < 0 || dst + n > self.h || src + n > self.h {
            return;
        }
        self.always_changed();
        if self.off != 0 {
            return; // moving twice would not be moving once
        }
        let (dst, src, n) = (self.to_real(dst), self.to_real(src), self.to_real(src + n) - self.to_real(src));
        let n = n.min(self.ph - dst).min(self.ph - src);
        for i in 0..n {
            let k = if dst < src { i } else { n - 1 - i };
            unsafe { core::ptr::copy(self.px.add(((src + k) * self.stride) as usize), self.px.add(((dst + k) * self.stride) as usize), self.pw as usize) }
        }
    }
    /// A filled cell that tiles with its neighbours (gfx.h, `gfx_cells`): for pictures made of small squares,
    /// where `fill` would take a side of 1 for a line.
    pub fn cell(&mut self, x: i32, y: i32, w: i32, h: i32, c: Color) {
        if self.record(17, &[x, y, w, h, c as i32]) {
            unsafe { gfx_cells(self, x, y, w, h, c) }
        }
    }
    /// A sample of the interface at another size: `draw` gets a surface at `percent` over pixels of its own, of
    /// `w * h` logical pixels of that size, and the result is copied one for one with its top left corner at
    /// (x, y). A size that cannot be unpacked (no memory) is drawn at this surface's own size instead: drawing
    /// with it anyway would end the program. `version` as in `blit`.
    pub fn sample(&mut self, x: i32, y: i32, w: i32, h: i32, percent: i32, version: u32, draw: impl FnOnce(&mut Surface)) {
        if !self.record(18, &[x, y, w, h, percent, version as i32]) || w <= 0 || h <= 0 {
            return;
        }
        let percent = if crate::win::prepare_scale(percent) { percent } else { self.percent() };
        let real = |v| unsafe { gfx_px(v, percent) };
        let (rw, rh) = (real(w), real(h));
        let mut pixels = alloc::vec::Vec::new();
        if pixels.try_reserve_exact((rw * rh) as usize).is_err() {
            return;
        }
        pixels.resize((rw * rh) as usize, 0);
        let mut s = Surface::over(&mut pixels, rw, rh);
        s.set_scale(percent);
        (s.w, s.h) = (w, h);
        draw(&mut s);
        let (ox, oy) = (self.to_real(x), self.to_real(y));
        for row in oy.max(self.cy0).max(0)..(oy + rh).min(self.cy1).min(self.ph) {
            let (x0, x1) = (ox.max(self.cx0).max(0), (ox + rw).min(self.cx1).min(self.pw));
            if x1 <= x0 {
                return;
            }
            let from = ((row - oy) * rw + x0 - ox) as usize;
            // row and x0..x1 are inside the surface (checked above)
            let to = unsafe { core::slice::from_raw_parts_mut(self.px.add((row * self.stride + x0) as usize), (x1 - x0) as usize) };
            to.copy_from_slice(&pixels[from..from + to.len()]);
        }
    }
    pub fn clear(&mut self, c: Color) {
        if self.record(1, &[c as i32]) {
            if self.lw < 0 {
                unsafe { gfx_clear(self, c) }
            } else {
                // gfx_clear ignores the clip: a frame redrawn in a small area must not lose the rest
                unsafe { gfx_fill(self, 0, 0, self.w, self.h, c) }
            }
        }
    }
    /// Fills a rectangle (alpha blended).
    ///
    /// SDK: stable
    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: Color) {
        if self.record(2, &[x, y, w, h, c as i32]) {
            unsafe { gfx_fill(self, x, y, w, h, c) }
        }
    }
    /// Fills a rounded rectangle.
    ///
    /// SDK: stable
    pub fn rrect(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: Color) {
        if self.record(3, &[x, y, w, h, r, c as i32]) {
            unsafe { gfx_rrect(self, x, y, w, h, r, c) }
        }
    }
    /// Outlines a rounded rectangle.
    ///
    /// SDK: stable
    pub fn border(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, thickness: i32, c: Color) {
        if self.record(4, &[x, y, w, h, r, thickness, c as i32]) {
            unsafe { gfx_rrect_border(self, x, y, w, h, r, thickness, c) }
        }
    }
    /// A soft shadow.
    ///
    /// SDK: stable
    pub fn shadow(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, blur: i32, dy: i32, c: Color) {
        if self.record(5, &[x, y, w, h, r, blur, dy, c as i32]) {
            unsafe { gfx_shadow(self, x, y, w, h, r, blur, dy, c) }
        }
    }
    /// A vertical gradient.
    ///
    /// SDK: stable
    pub fn gradient(&mut self, x: i32, y: i32, w: i32, h: i32, top: Color, bottom: Color) {
        if self.record(6, &[x, y, w, h, top as i32, bottom as i32]) {
            unsafe { gfx_gradient_v(self, x, y, w, h, top, bottom) }
        }
    }
    /// A line.
    ///
    /// SDK: stable
    pub fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, thickness: i32, c: Color) {
        if self.record(7, &[x0, y0, x1, y1, thickness, c as i32]) {
            unsafe { gfx_line(self, x0, y0, x1, y1, thickness, c) }
        }
    }
    /// One of the design's 12 px line icons ("files", "edit", "back", "up" ...: include/icons.h) with its
    /// top left corner at (x, y), in color `c`. An unknown name draws nothing.
    pub fn icon12(&mut self, name: &str, x: i32, y: i32, c: Color) {
        let n = icon_name(name);
        self.record_bytes(&n);
        if self.record(8, &[x, y, c as i32]) {
            unsafe { icon_draw(self, ICON12, n.as_ptr() as *const c_char, x, y, c) }
        }
    }
    /// An icon at one of the sizes of include/icons.h (10, 12, 20, 28, 36); one that has no form of that size
    /// draws nothing.
    pub fn icon(&mut self, size: i32, name: &str, x: i32, y: i32, c: Color) {
        let n = icon_name(name);
        self.record_bytes(&n);
        if self.record(13, &[x, y, size, c as i32]) {
            unsafe { icon_draw(self, size, n.as_ptr() as *const c_char, x, y, c) }
        }
    }
    /// The 10 px form of an icon, for the few that have one (include/icons.h).
    pub fn icon10(&mut self, name: &str, x: i32, y: i32, c: Color) {
        let n = icon_name(name);
        self.record_bytes(&n);
        if self.record(9, &[x, y, c as i32]) {
            unsafe { icon_draw(self, ICON10, n.as_ptr() as *const c_char, x, y, c) }
        }
    }
    /// The 28 px form of an icon, for the few that have one (include/icons.h).
    pub fn icon28(&mut self, name: &str, x: i32, y: i32, c: Color) {
        self.icon(ICON28, name, x, y, c)
    }
    /// Copy a picture of `w` x `h` pixels (0x00RRGGBB, row by row, no padding) to (x, y), under the current
    /// clip. `version` stands for the pixels in the frame's hash: give another number when they change.
    pub fn blit(&mut self, x: i32, y: i32, w: i32, h: i32, pixels: &[u32], version: u32) {
        if !self.record(15, &[x, y, w, h, version as i32]) || w <= 0 || h <= 0 || pixels.len() < w as usize * h as usize {
            return;
        }
        if self.scaled() {
            // the picture's pixels are logical ones: each real pixel takes the nearest
            return self.stretched(x, y, w, h, |sy, out| out.copy_from_slice(&pixels[sy as usize * w as usize..][..w as usize]));
        }
        let (cx0, cy0, cx1, cy1) = (self.cx0, self.cy0, self.cx1, self.cy1);
        let (x0, x1) = (x.max(cx0).max(0), (x + w).min(cx1).min(self.pw));
        for row in y.max(cy0).max(0)..(y + h).min(cy1).min(self.ph) {
            if x1 <= x0 {
                return;
            }
            let from = (row - y) as usize * w as usize + (x0 - x) as usize;
            let len = (x1 - x0) as usize;
            // row and x0..x1 are inside the surface (checked above)
            let to = unsafe { core::slice::from_raw_parts_mut(self.px.add((row * self.stride + x0) as usize), len) };
            to.copy_from_slice(&pixels[from..from + len]);
        }
    }
    /// A picture computed as it is drawn: `row(y, x, pixels)` fills the part of row `y` that starts at column
    /// `x`, both counted from the rectangle's corner. Only what the clip lets through is asked for. `version`
    /// stands for the picture in the frame's hash, as in `blit`.
    pub fn paint(&mut self, x: i32, y: i32, w: i32, h: i32, version: u32, mut row: impl FnMut(i32, i32, &mut [u32])) {
        if !self.record(16, &[x, y, w, h, version as i32]) || w <= 0 || h <= 0 {
            return;
        }
        if self.scaled() {
            return self.stretched(x, y, w, h, |sy, out| row(sy, 0, out));
        }
        let (cx0, cy0, cx1, cy1) = (self.cx0, self.cy0, self.cx1, self.cy1);
        let (x0, x1) = (x.max(cx0).max(0), (x + w).min(cx1).min(self.pw));
        for line in y.max(cy0).max(0)..(y + h).min(cy1).min(self.ph) {
            if x1 <= x0 {
                return;
            }
            // line and x0..x1 are inside the surface (checked above)
            let to = unsafe { core::slice::from_raw_parts_mut(self.px.add((line * self.stride + x0) as usize), (x1 - x0) as usize) };
            row(line - y, x0 - x, to);
        }
    }
    /// A picture of `w * h` logical pixels, given row by row by `source`, into the real pixels of its rectangle.
    fn stretched(&mut self, x: i32, y: i32, w: i32, h: i32, mut source: impl FnMut(i32, &mut [u32])) {
        let (ox, oy) = (self.to_real(x), self.to_real(y));
        let (rw, rh) = (self.to_real(x + w) - ox, self.to_real(y + h) - oy);
        let (x0, x1) = (ox.max(self.cx0).max(0), (ox + rw).min(self.cx1).min(self.pw));
        let mut line = alloc::vec::Vec::new();
        if x1 <= x0 || rh <= 0 || line.try_reserve_exact(w as usize).is_err() {
            return;
        }
        line.resize(w as usize, 0);
        let mut held = -1;
        for row in oy.max(self.cy0).max(0)..(oy + rh).min(self.cy1).min(self.ph) {
            let sy = ((row - oy) as i64 * h as i64 / rh as i64) as i32;
            if sy != held {
                source(sy, &mut line);
                held = sy;
            }
            // row and x0..x1 are inside the surface (checked above)
            let to = unsafe { core::slice::from_raw_parts_mut(self.px.add((row * self.stride + x0) as usize), (x1 - x0) as usize) };
            for (i, p) in to.iter_mut().enumerate() {
                *p = line[((x0 - ox) as i64 + i as i64) as usize * w as usize / rw as usize];
            }
        }
    }
    /// A filled circle.
    ///
    /// SDK: stable
    pub fn circle(&mut self, cx: i32, cy: i32, r: i32, c: Color) {
        self.rrect(cx - r, cy - r, 2 * r, 2 * r, r, c)
    }
    /// Draws text and returns the x after it. Text is UTF-8: Latin, Latin Extended and Vietnamese.
    ///
    /// SDK: stable
    pub fn text(&mut self, font: Font, x: i32, y: i32, s: &str, c: Color) -> i32 {
        self.record_bytes(s.as_bytes());
        if self.record(10, &[font as i32, x, y, c as i32]) {
            unsafe { gfx_text_n(self, font as c_int, x, y, s.as_ptr() as *const c_char, s.len() as c_int, c) }
        } else {
            text_width(font, s)
        }
    }
    /// Limits drawing to a rectangle.
    ///
    /// SDK: stable
    pub fn clip(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.clip_reset();
        unsafe { gfx_clip(self, x, y, w, h) }
    }
    /// Removes the limit of `clip`.
    ///
    /// SDK: stable
    pub fn clip_reset(&mut self) {
        unsafe { gfx_clip_reset(self) }
        if self.bw >= 0 {
            unsafe { gfx_clip(self, self.bx, self.by, self.bw, self.bh) }
        }
        if self.lw >= 0 {
            unsafe { gfx_clip(self, self.lx, self.ly, self.lw, self.lh) }
        }
    }
    pub(crate) fn bounds(&self) -> Option<crate::ui::Rect> {
        (self.bw >= 0).then(|| crate::ui::Rect { x: self.bx, y: self.by, w: self.bw, h: self.bh })
    }
    /// Limit every later clip (and the current one) to `b`; `None` removes the limit.
    pub(crate) fn set_bounds(&mut self, b: Option<crate::ui::Rect>) {
        (self.bx, self.by, self.bw, self.bh) = b.map_or((0, 0, -1, 0), |b| (b.x, b.y, b.w, b.h));
        self.clip_reset();
    }
}

/// Does `font` have a glyph of its own for the character `cp`? When it has none, text is drawn with the
/// glyph of '?' in its place; code that wants to show something else for a missing character asks here.
/// Constant time for ASCII; for other characters two searches by halving in the font's table of a few
/// hundred glyphs. The font is part of the system image, so nothing is allocated or kept.
pub fn has_glyph(font: Font, cp: u32) -> bool {
    if (0x20..0x7F).contains(&cp) {
        return true;
    }
    // the font answers with its '?' for a character it does not have
    let find = |cp: u32| unsafe { gfx_glyph_find(font as c_int, cp, core::ptr::null_mut()) };
    let glyph = find(cp);
    !glyph.is_null() && glyph != find('?' as u32)
}

/// Pixels per character of `font`.
pub fn char_width(font: Font) -> i32 {
    unsafe { gfx_font_advance(font as c_int) }
}

/// The width of a text in pixels.
///
/// SDK: stable
pub fn text_width(font: Font, s: &str) -> i32 {
    unsafe { gfx_text_width_n(font as c_int, s.as_ptr() as *const c_char, s.len() as c_int) }
}

/// The height of a font in pixels.
///
/// SDK: stable
pub fn font_height(font: Font) -> i32 {
    unsafe { gfx_font_height(font as c_int) }
}
