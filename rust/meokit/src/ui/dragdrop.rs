//! Drag and drop between windows (docs/ui-guide.md, "Drag and drop"). The display server draws what is dragged
//! and tells only the window under the pointer; a list widget of that window says which item the pointer is
//! over, the app says what a drop there would do, and the widget lights it.
//!
//! A window that only opens what is dropped on it needs `accept_files` and nothing else. The rest is the
//! detailed interface, for programs that move files about.
//!
//! A source calls `drag_source` before a table, list, icon grid or sidebar, and `start_drag` when
//! `drag_started` names an item. A target calls `drop_rows` before such a widget (or `drop_rect` for a
//! rectangle of its own), then `drop_over`, `drop_answer` and `dropped`. A window that declares neither refuses
//! every drop and is not drawn again because a drag passes over it.
//!
//! SDK: experimental (the whole module)

use super::dragsys::*;
use super::*;
use crate::dragmodel::{self, Arm, Dwell, Held, Step};
use crate::fs::{File, Mode};

pub(super) const EV_DRAG: u8 = 18;
pub(super) const EV_DRAG_LEAVE: u8 = 19;
pub(super) const EV_DROP: u8 = 20;
pub(super) const EV_DRAG_END: u8 = 21;

const KIND_FILES: u8 = 1;
const KIND_PRIVATE: u8 = 2;
/// `WIN_DRAG_DATA_MAX`.
const DATA_MAX: usize = 1 << 20;
const ICON_SIDE: i32 = 16;
/// The most items a sandboxed app is given descriptors of in one drop.
const OPEN_MAX: usize = 64;
/// How often a list scrolls while the pointer of a drag stays at its edge.
const SCROLL_MS: u32 = 40;
/// The line between two rows.
const INSERT_W: i32 = 2;

/// What a drop does with the dragged items.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DragOp {
    /// Refused: the not-allowed pointer, nothing lit.
    #[default]
    None,
    Move,
    Copy,
}

impl DragOp {
    fn from_bits(bits: u8) -> DragOp {
        match bits {
            1 => DragOp::Move,
            2 => DragOp::Copy,
            _ => DragOp::None,
        }
    }
}

/// The word the display server writes on the plate. An app can't write its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DragWord {
    #[default]
    None,
    Move,
    Copy,
    Open,
    Paste,
    Pin,
    Unpin,
}

/// What is dragged.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DragKind {
    /// Files and folders, from any program.
    Files,
    /// Data of this window's own, which no other window sees.
    Private,
}

/// The kinds a target takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DropKinds {
    Files,
    Private,
    Both,
}

impl DropKinds {
    fn takes(self, kind: DragKind) -> bool {
        matches!((self, kind), (DropKinds::Both, _) | (DropKinds::Files, DragKind::Files) | (DropKinds::Private, DragKind::Private))
    }
}

/// A drag over one of the window's targets.
#[derive(Clone, Copy, Debug)]
pub struct DragOver {
    /// The row or item under the pointer; `None` over the rest of the target.
    pub item: Option<usize>,
    /// Where that row or item is; the target's rectangle when there is none.
    pub item_rect: Rect,
    /// The whole target.
    pub rect: Rect,
    /// The pointer. A private drag has one also outside the window.
    pub x: i32,
    pub y: i32,
    /// Modifier keys held (`MOD_CTRL`, `MOD_SHIFT`).
    pub mods: u8,
    pub kind: DragKind,
    /// Number of dragged items.
    pub count: usize,
    /// The source allows moving, copying.
    pub can_move: bool,
    pub can_copy: bool,
    /// A number of this drag, to keep what was learned about it.
    pub serial: u32,
}

/// What is lit for an answer that accepts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lit {
    /// The row or item of this index, with the hover color and a ring.
    Item(usize),
    /// The whole target, with the ring only.
    Zone,
    /// A line between two rows, at this height, across the target.
    Line(i32),
    Nothing,
}

/// A drop on one of the window's targets. Decide again from `over`, then `take` what was dropped.
pub struct Dropped {
    pub over: DragOver,
    /// The operation the window had answered.
    pub op: DragOp,
    token: u32,
}

/// One dropped file or folder.
pub struct DropItem {
    name: String,
    path: Option<String>,
    file: Option<File>,
}

impl DropItem {
    /// The last part of the path.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The full path; only programs of the system are told it.
    pub fn path(&self) -> Option<&str> {
        self.path.as_deref()
    }

    /// The content, for reading. A sandboxed app gets regular files only.
    pub fn open(self) -> Option<File> {
        match (self.file, self.path) {
            (Some(f), _) => Some(f),
            (None, Some(p)) => File::open(&p, Mode::Read).ok(),
            _ => None,
        }
    }
}

/// The NUL-ended texts of a drag's data.
fn texts(data: &[u8]) -> Vec<String> {
    data.split(|&b| b == 0).filter(|s| !s.is_empty()).filter_map(|s| core::str::from_utf8(s).ok()).map(String::from).collect()
}

impl Dropped {
    /// What was dropped. It can be taken once: a second drop on the window is a new one.
    pub fn take(self) -> Vec<DropItem> {
        // the size first (nothing is written for a buffer that is too small), then the descriptors of a
        // sandboxed app, which must be opened before the data ends the token
        let size = unsafe { win_drag_take(self.token, core::ptr::null_mut(), 0) };
        if size <= 0 || size as usize > DATA_MAX {
            return Vec::new();
        }
        let files: Vec<Option<File>> = (0..self.over.count.min(OPEN_MAX)).map(|i| File::from_fd(unsafe { win_drag_open(self.token, i as i32) })).collect();
        let mut data = alloc::vec![0u8; size as usize];
        if unsafe { win_drag_take(self.token, data.as_mut_ptr(), size) } != size {
            return Vec::new();
        }
        dragmodel::pair(&data, files)
            .into_iter()
            .map(|(text, file)| {
                let path = text.starts_with('/').then(|| String::from(text));
                let name = crate::fs::file_name(text).into();
                DropItem { name, path, file }
            })
            .collect()
    }
}

/// The drag over this window.
#[derive(Clone, Copy)]
struct Over {
    x: i32,
    y: i32,
    mods: u8,
    kind: DragKind,
    ops: u8,
    count: usize,
    serial: u32,
}

/// A target of this frame.
#[derive(Clone, Copy)]
struct Zone {
    id: u32,
    over: DragOver,
}

/// What a list widget is for, decided by the calls before it.
#[derive(Clone, Copy, Default)]
pub(super) struct Role {
    pub source: bool,
    pub zone: Option<(u32, DropKinds)>,
}

/// The state of drag and drop in one window.
#[derive(Default)]
pub(super) struct Dnd {
    // ---- the source side ----
    next_source: bool,
    arm: Option<Arm>,
    started: Option<usize>,
    running: bool,
    ended: Option<DragOp>,
    // ---- the target side ----
    next_zone: Option<(u32, DropKinds)>,
    declared: bool,
    over: Option<Over>,
    drop: Option<(u32, DragOp)>,
    zones: Vec<Zone>,
    /// A widget of the last frame declared a target.
    pub listens: bool,
    /// The item lit, as (zone, index): drawn by the widget in the next frame.
    lit: Option<(u32, usize)>,
    lit_now: Option<(u32, usize)>,
    answer: (DragOp, DragWord),
    sent: (DragOp, DragWord),
    dwell: Dwell,
    /// Where the rows of a sidebar that is a target stand.
    rows: (u32, Vec<(usize, Rect)>),
    /// The paths of the drag with this serial, once asked for.
    peeked: Option<(u32, Vec<String>)>,
}

impl Dnd {
    pub fn apply(&mut self, e: &RawEvent, edge: i32) {
        let kind = |k: u8| match k {
            KIND_FILES => Some(DragKind::Files),
            KIND_PRIVATE => Some(DragKind::Private),
            _ => None,
        };
        match e.kind {
            EV_DRAG => self.over = kind(e.button).map(|kind| Over { x: e.x - edge, y: e.y, mods: e.mods, kind, ops: e.down, count: e.key as usize, serial: e.ch }),
            EV_DRAG_LEAVE => self.leave(),
            EV_DROP => {
                if let Some(kind) = kind(e.button) {
                    let serial = self.over.map_or(0, |o| o.serial);
                    self.over = Some(Over { x: e.x - edge, y: e.y, mods: e.mods, kind, ops: e.down, count: e.key as usize, serial });
                    self.drop = Some((e.ch, DragOp::from_bits(e.down)));
                }
            }
            EV_DRAG_END => {
                self.running = false;
                self.ended = Some(DragOp::from_bits(e.down));
            }
            _ => {}
        }
    }

    fn leave(&mut self) {
        self.over = None;
        self.lit = None;
        self.sent = Default::default();
        self.answer = Default::default();
        self.dwell = Dwell::default();
        self.peeked = None;
    }

    /// Is a drag of this window's own under way, so that what it drags has no selection fill?
    pub fn lifting(&self) -> bool {
        self.running
    }

    /// Is a drag under way here, so that widgets show no hover of their own?
    pub fn busy(&self) -> bool {
        self.over.is_some() || self.running
    }

    pub fn begin_frame(&mut self) {
        self.zones.clear();
        self.lit_now = None;
        self.answer = Default::default();
        self.next_source = false;
        self.next_zone = None;
        self.declared = false;
    }

    /// The end of a frame: tell the display server what changed. True when another frame is wanted.
    pub fn end_frame(&mut self, win: i32) -> bool {
        self.listens = self.declared;
        self.started = None;
        self.ended = None;
        let mut again = false;
        if self.drop.take().is_some() {
            self.leave();
            again = true;
        } else if self.over.is_some() {
            if self.answer != self.sent {
                unsafe { win_drag_answer(win, self.answer.0 as i32, self.answer.1 as i32) };
                self.sent = self.answer;
            }
            again = self.lit != self.lit_now;
            self.lit = self.lit_now;
        }
        again
    }

    pub fn keep_rows(&mut self, zone: Option<(u32, DropKinds)>, rows: &[(usize, Rect)]) {
        if let Some((id, _)) = zone.filter(|_| self.over.is_some()) {
            self.rows = (id, rows.to_vec());
        }
    }

    /// The role of the list widget that is drawn now.
    pub fn role(&mut self) -> Role {
        Role { source: core::mem::take(&mut self.next_source), zone: self.next_zone.take() }
    }

    /// A widget that is a target says where it is and which item is where. Returns the item to light.
    pub fn zone(&mut self, zone: Option<(u32, DropKinds)>, rect: Rect, at: impl FnOnce(i32, i32) -> Option<(usize, Rect)>) -> Option<usize> {
        let (id, kinds) = zone?;
        self.declared = true;
        let o = self.over.filter(|o| kinds.takes(o.kind))?;
        // a private drag stays with its source wherever the pointer goes
        if o.kind == DragKind::Files && !rect.contains(o.x, o.y) {
            return None;
        }
        let item = if rect.contains(o.x, o.y) { at(o.x, o.y) } else { None };
        let over = DragOver {
            item: item.map(|i| i.0),
            item_rect: item.map_or(rect, |i| i.1),
            rect,
            x: o.x,
            y: o.y,
            mods: o.mods,
            kind: o.kind,
            count: o.count,
            can_move: o.ops & 1 != 0,
            can_copy: o.ops & 2 != 0,
            serial: o.serial,
        };
        self.zones.push(Zone { id, over });
        self.lit.filter(|l| l.0 == id).map(|l| l.1)
    }

    /// How far a list whose rows stand in `body` scrolls now.
    pub fn scroll_by(&self, zone: Option<(u32, DropKinds)>, body: Rect, step: i32) -> i32 {
        match (zone, self.over) {
            (Some((_, kinds)), Some(o)) if kinds.takes(o.kind) && body.contains(o.x, o.y) => dragmodel::edge_scroll(o.y, body.y, body.h, step),
            _ => 0,
        }
    }
}

impl Ui {
    // ---- the source side ----

    /// The next table, list, icon grid or sidebar is a drag source: its items can be dragged, and a press on
    /// one of several selected items keeps the selection until the release.
    pub fn drag_source(&mut self) {
        self.dnd.next_source = true;
    }

    /// The item of a drag source that the pointer began to drag in this frame. Answer with `start_drag`.
    pub fn drag_started(&mut self) -> Option<usize> {
        self.dnd.started.take()
    }

    /// Drag these files and folders (full paths): the selected ones, or the one `drag_started` named. `icon` is
    /// shown beside the pointer with the name, or with the number of items. False: the system refused.
    pub fn start_drag(&mut self, paths: &[String], icon: Icon) -> bool {
        let mut data = Vec::new();
        for p in paths {
            data.extend_from_slice(p.as_bytes());
            data.push(0);
        }
        let Some(first) = paths.first() else { return false };
        self.begin_drag(KIND_FILES, 3, paths.len(), &data, &dragmodel::label(first, paths.len()), icon)
    }

    /// Drag something of this window's own, such as a row that is reordered: only this window is told of it.
    pub fn start_private_drag(&mut self, data: &[u8], label: &str, icon: Icon) -> bool {
        self.begin_drag(KIND_PRIVATE, 1, 1, data, &dragmodel::label(label, 1), icon)
    }

    fn begin_drag(&mut self, kind: u8, ops: u32, count: usize, data: &[u8], label: &str, icon: Icon) -> bool {
        if data.is_empty() || data.len() > DATA_MAX {
            return false;
        }
        let mut pixels = [0u32; (ICON_SIDE * ICON_SIDE) as usize];
        let mut surf = Surface::over(&mut pixels, ICON_SIDE, ICON_SIDE);
        surf.fill(0, 0, ICON_SIDE, ICON_SIDE, bar_bg());
        draw_icon(&mut surf, icon, 0, 0, ICON_SIDE, false);
        // the server reads alpha; a window's surface has none
        for p in pixels.iter_mut() {
            *p |= 0xFF00_0000;
        }
        let mut text = Vec::from(label.as_bytes());
        text.push(0);
        let desc = RawDrag {
            size: core::mem::size_of::<RawDrag>() as u32,
            kind: kind as u32,
            ops,
            count: count as u32,
            data: data.as_ptr(),
            bytes: data.len() as u32,
            label: text.as_ptr(),
            icon: if icon == Icon::None { core::ptr::null() } else { pixels.as_ptr() },
        };
        let started = unsafe { win_drag_begin(self.win, &desc) } == 0;
        if started {
            self.dnd.running = true;
            // the release that ends the drag is no click on what was pressed
            self.active = 0;
        }
        started
    }

    /// Is a drag of this window under way? Draw what is dragged faded meanwhile.
    pub fn drag_running(&self) -> bool {
        self.dnd.running
    }

    /// The drag of this window ended in this frame, with what the target did; `DragOp::None`: nothing took it.
    pub fn drag_ended(&mut self) -> Option<DragOp> {
        self.dnd.ended.take()
    }

    // ---- the target side ----

    /// The next table, list, icon grid or sidebar takes drops; `zone` names it in the calls below.
    pub fn drop_rows(&mut self, zone: u32, kinds: DropKinds) {
        self.dnd.next_zone = Some((zone, kinds));
    }

    /// A rectangle of the window takes drops. Call it after drawing what is in it.
    pub fn drop_rect(&mut self, zone: u32, kinds: DropKinds, r: Rect) {
        self.dnd.zone(Some((zone, kinds)), r, |_, _| None);
    }

    /// The drag over the target `zone`, also in the frame of a drop. `None` while a dialog is open.
    pub fn drop_over(&self, zone: u32) -> Option<DragOver> {
        if self.held.is_some() {
            return None;
        }
        self.dnd.zones.iter().find(|z| z.id == zone).map(|z| z.over)
    }

    /// Where row `i` of a sidebar that is the target `zone` stands, while a drag is over the window.
    pub fn drop_row(&self, zone: u32, i: usize) -> Option<Rect> {
        self.dnd.rows.1.iter().find(|r| self.dnd.rows.0 == zone && r.0 == i).map(|r| r.1)
    }

    /// The paths of the files that are over the window, before the drop. Only programs of the system are told;
    /// others know the number of items alone.
    pub fn drag_paths(&mut self) -> Option<&[String]> {
        let o = self.dnd.over.filter(|o| o.kind == DragKind::Files)?;
        if self.dnd.peeked.as_ref().map(|p| p.0) != Some(o.serial) {
            let size = unsafe { win_drag_peek(o.serial, core::ptr::null_mut(), 0) };
            if size <= 0 || size as usize > DATA_MAX {
                return None;
            }
            let mut data = alloc::vec![0u8; size as usize];
            if unsafe { win_drag_peek(o.serial, data.as_mut_ptr(), size) } != size {
                return None;
            }
            self.dnd.peeked = Some((o.serial, texts(&data)));
        }
        self.dnd.peeked.as_ref().map(|p| p.1.as_slice())
    }

    /// What a drop on `zone` would do here, and what is lit for it. Call it in every frame in which
    /// `drop_over` names the zone; a zone without an answer refuses. An answer of `DragOp::None` lights nothing.
    pub fn drop_answer(&mut self, zone: u32, lit: Lit, op: DragOp, word: DragWord) {
        let Some(over) = self.drop_over(zone) else { return };
        let allowed = match op {
            DragOp::None => false,
            DragOp::Move => over.can_move,
            DragOp::Copy => over.can_copy,
        };
        self.dnd.answer = if allowed { (op, word) } else { (DragOp::None, word) };
        // the stay is counted on what was named, also when a drop there is refused: a folder may open still
        let target = match lit {
            Lit::Item(i) => Some(i),
            Lit::Zone => Some(usize::MAX),
            _ => None,
        };
        self.dnd.dwell.on(target.map(|i| (zone, i)), self.now);
        match if allowed { lit } else { Lit::Nothing } {
            Lit::Item(i) => self.dnd.lit_now = Some((zone, i)),
            Lit::Zone => self.surf.border(over.rect.x, over.rect.y, over.rect.w, over.rect.h, RADIUS_NONE, BORDER, accent_line()),
            Lit::Line(y) => self.surf.fill(over.rect.x, y - INSERT_W / 2, over.rect.w, INSERT_W, accent_line()),
            Lit::Nothing => {}
        }
    }

    /// True once when the pointer has stayed `ms` milliseconds on the item the last answer named, lit or
    /// refused: a folder to open. After it, the pointer has to move before another stay counts.
    pub fn drag_held(&mut self, ms: u32) -> bool {
        let at = self.dnd.over.map_or((0, 0), |o| (o.x, o.y));
        match self.dnd.dwell.held(ms, self.now, at) {
            Held::Now => true,
            Held::In(left) => {
                self.request_frame_in(left);
                false
            }
            Held::No => false,
        }
    }

    /// Something was dropped on `zone` in this frame. Answer it with `drop_answer` first, as in every frame.
    pub fn dropped(&mut self, zone: u32) -> Option<Dropped> {
        let over = self.drop_over(zone)?;
        let (token, op) = self.dnd.drop.take()?;
        self.dnd.leave();
        self.request_frame();
        Some(Dropped { over, op, token })
    }

    // ---- the one call for a simple app ----

    /// Take files dropped on `r`, for a window that only opens them: call it after drawing what is in `r`, in
    /// every frame, and open what it returns. `wants` says by a file's name whether the app takes it. The
    /// rectangle is ringed while a drop is possible and the plate says `word`.
    ///
    /// A program of the system is told the names while the pointer is over the window: a drop is possible only
    /// when every item is wanted. A sandboxed app learns them with the drop, and what it does not want is left out.
    pub fn accept_files(&mut self, r: Rect, word: DragWord, wants: impl Fn(&str) -> bool) -> Option<Vec<DropItem>> {
        // one zone for each rectangle, apart from the numbers an app would choose
        let zone = 0x8000_0000 | (r.x as u32 & 0x7FFF) << 16 | (r.y as u32 & 0xFFFF);
        self.drop_rect(zone, DropKinds::Files, r);
        self.drop_over(zone)?;
        let fits = self.drag_paths().map_or(true, |paths| paths.iter().all(|p| wants(crate::fs::file_name(p))));
        self.drop_answer(zone, Lit::Zone, if fits { DragOp::Copy } else { DragOp::None }, word);
        let mut items = self.dropped(zone).filter(|_| fits)?.take();
        items.retain(|i| wants(i.name()));
        (!items.is_empty()).then_some(items)
    }

    // ---- what the list widgets call ----

    /// Follow a press on a drag source: true when the selection collapses to `index` now.
    pub(super) fn follow_arm(&mut self, widget: u32) -> Option<usize> {
        let arm = self.dnd.arm.filter(|a| a.widget == widget)?;
        match arm.step(self.mouse.0, self.mouse.1, self.mouse_down) {
            Step::Wait => None,
            Step::Start(i) => {
                self.dnd.arm = None;
                self.dnd.started = Some(i);
                None
            }
            Step::Release(collapse) => {
                self.dnd.arm = None;
                collapse
            }
        }
    }

    /// Remember a press on item `index` of a drag source.
    pub(super) fn arm_drag(&mut self, widget: u32, index: usize, collapse: bool) {
        let (x, y) = self.mouse;
        self.dnd.arm = Some(Arm { widget, index, x, y, collapse });
    }

    /// Scroll a target list while a drag stays at its edge.
    pub(super) fn drag_scroll(&mut self, role: Role, body: Rect, max_scroll: i32, step: i32) -> i32 {
        let by = if max_scroll > 0 { self.dnd.scroll_by(role.zone, body, step) } else { 0 };
        if by != 0 {
            self.request_frame_in(SCROLL_MS);
        }
        by
    }

    /// The ring of a lit row or item; the widget that draws the row gives it the hover color.
    pub(super) fn light(&mut self, r: Rect) {
        self.surf.border(r.x, r.y, r.w, r.h, RADIUS_NONE, BORDER, accent_line());
    }
}
