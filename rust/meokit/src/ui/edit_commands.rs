//! Edit commands from the menu bar for the text field that has the keyboard. The field records what it can
//! do at the end of its turn; the app reads that for its menu in the next frame, and a chosen command waits
//! for the field (`editlink.rs` says how long), which carries it out as it does for its right-click menu.
//! Nothing happens here until an app asks.

use super::*;
use crate::editlink::EditQueue;

#[derive(Default)]
pub(super) struct EditLink {
    /// The app has asked at least once: the fields record from now on.
    wanted: bool,
    /// What the app was told in this frame.
    told: Option<EditState>,
    /// The focused field and what it can do, as recorded in the last frame and in this one.
    field: Option<(u32, EditState)>,
    now: Option<(u32, EditState)>,
    /// A command for a field to carry out.
    queue: EditQueue,
}

impl Ui {
    /// What the Edit commands can do in the text field that has the keyboard, for the menu bar: ask it while
    /// declaring the menus, every frame. All false without such a field or while a dialog is open. When the
    /// answer changes, one more frame is drawn so that the menu follows.
    ///
    /// SDK: hidden
    pub fn edit_state(&mut self) -> EditState {
        self.edit.wanted = true;
        let can = self.edit_answer(self.edit.field, self.modal_prev);
        self.edit.told = Some(can);
        can
    }

    /// Send `command` to the text field that has the keyboard, which carries it out when it is drawn: in this
    /// frame, or in one more frame if it was drawn before this call. False when no field takes it: there is
    /// none, or it cannot do that now (see `edit_state`, which must have been asked in the frames before). The
    /// focus and the selection stay as they are.
    ///
    /// SDK: hidden
    pub fn edit_command(&mut self, command: EditCommand) -> bool {
        self.edit.wanted = true;
        match self.edit.field {
            Some((id, can)) if id == self.focus && !self.modal_prev && can.allows(command) => {
                self.edit.queue.send(id, command);
                true
            }
            _ => false,
        }
    }

    fn edit_answer(&self, field: Option<(u32, EditState)>, modal: bool) -> EditState {
        match field {
            Some((id, can)) if id == self.focus && !modal => can,
            _ => EditState::default(),
        }
    }

    pub(super) fn edit_wanted(&self) -> bool {
        self.edit.wanted
    }

    /// Does a command wait for field `id`?
    pub(super) fn edit_waits(&self, id: u32) -> bool {
        self.edit.queue.waits_for(id)
    }

    /// The command sent to field `id`, which can do `can` now.
    pub(super) fn edit_take(&mut self, id: u32, can: EditState) -> Option<EditCommand> {
        self.edit.queue.take(id, self.focus, self.modal_prev, can)
    }

    /// What the focused single-line field `id`, which holds `text`, can do.
    pub(super) fn field_edit_state(&mut self, id: u32, text: &str, opts: Opts) -> EditState {
        let clipboard = sys::clipboard_has_text();
        let st = self.state(id);
        let facts = textmodel::EditFacts {
            selection: st.cur.selection().is_some(),
            empty: text.is_empty(),
            read_only: false,
            clipboard,
        };
        textmodel::edit_state(facts, &st.hist, opts)
    }

    /// The focused field says what it can do.
    pub(super) fn edit_record(&mut self, id: u32, can: EditState) {
        self.edit.now = Some((id, can));
    }

    /// Called when the frame is over: keeps what was recorded and draws again if the menu is out of date.
    pub(super) fn edit_frame_end(&mut self) {
        self.edit.field = self.edit.now.take();
        if self.edit.queue.frame_end() {
            self.animate = true;
        }
        if let Some(told) = self.edit.told.take() {
            if told != self.edit_answer(self.edit.field, self.modal_prev) {
                self.animate = true;
            }
        }
    }
}
