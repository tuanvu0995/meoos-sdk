//! Keyboard focus traversal for c3ui: Tab and Shift+Tab walk through the focusable widgets of a frame in
//! call order. Pure logic (the widget ids are plain numbers), tested on the host by `tools/test-input.sh`.
//!
//! One frame: `begin(focus, key)`, then `visit(id, focus)` for every focusable widget in the order they
//! are drawn, then `end()` gives the widget that takes the focus, if it moves.
//!
//! Rules:
//! - Tab moves forward, Shift+Tab backward, both wrap around. With nothing focused Tab goes to the first
//!   widget and Shift+Tab to the last.
//! - A widget that types Tab itself (a multi-line text area) calls `keep_tab(id)` while it is focused:
//!   plain Tab then stays with it, and Shift+Tab or Ctrl+Tab leave it. Ctrl+Tab works everywhere.
//! - Enter or Space activate a widget only if that very widget has the focus (`activates`), so a focused
//!   list or text field keeps its own Enter, Space, Escape and arrow keys.
//! - An app that handles the keyboard itself calls `grab()` every frame: no traversal and no activation.
//! - A modal dialog calls `trap()` before its own widgets, every frame it is open. Tab and Shift+Tab then
//!   stay among the widgets visited after that call. When the dialog opens the focus goes to its last
//!   widget (the confirm button), or to its first (Cancel) when confirming destroys something, so Enter
//!   is then the safe choice. Escape cancels an open dialog (`cancels`). When the dialog closes the
//!   focus returns to where it was.

use crate::textmodel::{key, Key, MOD_ALT, MOD_CTRL, MOD_SHIFT};

#[derive(Default)]
pub struct Traversal {
    dir: i8,
    prev: u32,
    first: u32,
    last: u32,
    next: Option<u32>,
    keep: u32,
    keep_seen: bool,    // keep_tab() was called in this frame
    keep_back: u32,     // the same for Shift+Tab: a text with a selection to unindent
    grabbed: bool,
    grab_seen: bool,
    trapped: bool,      // a dialog was open in the previous frame
    trap_seen: bool,    // trap() was called in this frame
    inside: bool,       // the focused widget was visited after trap()
    safe: bool,         // the dialog's default widget is its first (Cancel), not its last
    saved: u32,         // the focus before the dialog opened
    start: u32,         // the focus at begin()
    /// The focus was last moved with the keyboard: widgets draw their focus ring.
    pub keyboard: bool,
}

impl Traversal {
    /// Start a frame. `focus` is the focused widget id (0 = none), `key` the key pressed this frame.
    pub fn begin(&mut self, focus: u32, key: Option<Key>) {
        self.grabbed = self.grab_seen;
        self.grab_seen = false;
        self.trapped = self.trap_seen;
        self.trap_seen = false;
        self.inside = false;
        self.start = focus;
        self.dir = 0;
        self.prev = 0;
        self.first = 0;
        self.last = 0;
        self.next = None;
        if let Some(k) = key {
            if k.code == key::TAB && k.mods & MOD_ALT == 0 && !self.grabbed {
                let (ctrl, shift) = (k.mods & MOD_CTRL != 0, k.mods & MOD_SHIFT != 0);
                if ctrl || focus == 0 || focus != self.keep || (shift && focus != self.keep_back) {
                    self.dir = if shift { -1 } else { 1 };
                }
            }
        }
        if focus != self.keep {
            self.keep = 0;
        }
        self.keep_back = 0;
        self.keep_seen = false;
    }

    /// Is this frame's key a focus move? Widgets must then not use the key themselves.
    pub fn moving(&self) -> bool {
        self.dir != 0
    }

    /// Register a focusable widget (call in drawing order). Returns whether it has the focus.
    pub fn visit(&mut self, id: u32, focus: u32) -> bool {
        if self.first == 0 {
            self.first = id;
        }
        if self.next.is_none() {
            if self.dir > 0 && self.prev == focus {
                self.next = Some(id);
            } else if self.dir < 0 && id == focus && self.prev != 0 {
                self.next = Some(self.prev);
            }
        }
        self.prev = id;
        self.last = id;
        self.inside |= self.trap_seen && id == focus;
        id == focus
    }

    /// A modal dialog is open: call before its widgets, every frame. The widgets visited so far are
    /// behind the dialog and leave the Tab order. `default_first`: the dialog's first widget (Cancel)
    /// takes the focus when it opens, for a destructive confirmation; otherwise its last (confirm).
    pub fn trap(&mut self, focus: u32, default_first: bool) {
        self.safe = default_first;
        if !self.trapped && !self.trap_seen {
            self.saved = focus; // the dialog opens in this frame
        }
        self.trap_seen = true;
        self.inside = false;
        self.prev = 0;
        self.first = 0;
        self.last = 0;
        self.next = None;
    }

    /// End the frame. `focus` is the focused widget now. Returns the widget that takes the focus, if it
    /// moves (0 = no widget).
    pub fn end(&mut self, focus: u32) -> Option<u32> {
        if !self.keep_seen {
            self.keep = 0; // ids are places: another widget may stand at this one in the next frame
        }
        if self.trap_seen && self.last != 0 && (!self.trapped || (focus != 0 && !self.inside)) {
            return Some(if self.safe { self.first } else { self.last }); // the dialog opened, or the focus got behind it
        }
        if self.trapped && !self.trap_seen && focus == self.start {
            return Some(self.saved); // the dialog closed and the app did not focus anything itself
        }
        if self.dir == 0 {
            return None;
        }
        let to = self.next.unwrap_or(if self.dir > 0 { self.first } else { self.last });
        if to == 0 {
            return None;
        }
        self.keyboard = true;
        Some(to)
    }

    /// The focused widget `id` types Tab itself (multi-line text): plain Tab stays with it.
    pub fn keep_tab(&mut self, id: u32) {
        self.keep = id;
        self.keep_seen = true;
    }

    /// Shift+Tab stays with this widget too, until the next frame.
    pub fn keep_shift_tab(&mut self, id: u32) {
        self.keep_back = id;
    }

    /// The app handles the keyboard itself this frame (a terminal): no traversal, no activation.
    pub fn grab(&mut self) {
        self.grab_seen = true;
        self.grabbed = true;
        self.dir = 0;
    }

    /// Does this key cancel the open dialog? Escape does, in every dialog, whatever has the focus. Not in
    /// the frame the dialog opens: that key was pressed for what is behind it.
    pub fn cancels(&self, key: Option<Key>) -> bool {
        self.trapped && self.trap_seen && matches!(key, Some(k) if k.code == key::ESC && k.plain())
    }

    /// Does this key press activate widget `id` (a button, a checkbox)? Only when it has the focus.
    pub fn activates(&self, id: u32, focus: u32, key: Option<Key>, ch: Option<u32>) -> bool {
        if self.grabbed || id == 0 || id != focus || self.dir != 0 {
            return false;
        }
        ch == Some(' ' as u32) || matches!(key, Some(k) if k.code == key::ENTER && k.mods & (MOD_CTRL | MOD_ALT) == 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAB: Option<Key> = Some(Key { code: key::TAB, mods: 0 });
    const BACK: Option<Key> = Some(Key { code: key::TAB, mods: MOD_SHIFT });
    const CTRL_TAB: Option<Key> = Some(Key { code: key::TAB, mods: MOD_CTRL });
    const ENTER: Option<Key> = Some(Key { code: key::ENTER, mods: 0 });

    /// One frame over the widgets `ids`; `area` is a focused text area that keeps Tab. Returns the new focus.
    fn frame(t: &mut Traversal, ids: &[u32], focus: u32, key: Option<Key>, area: u32) -> u32 {
        t.begin(focus, key);
        for id in ids {
            if t.visit(*id, focus) && *id == area {
                t.keep_tab(*id);
            }
        }
        t.end(focus).unwrap_or(focus)
    }

    #[test]
    fn forward_backward_and_wrap() {
        let mut t = Traversal::default();
        let ids = [3, 5, 8];
        assert_eq!(frame(&mut t, &ids, 0, TAB, 0), 3);
        assert!(t.keyboard);
        assert_eq!(frame(&mut t, &ids, 3, TAB, 0), 5);
        assert_eq!(frame(&mut t, &ids, 5, TAB, 0), 8);
        assert_eq!(frame(&mut t, &ids, 8, TAB, 0), 3);
        assert_eq!(frame(&mut t, &ids, 3, BACK, 0), 8);
        assert_eq!(frame(&mut t, &ids, 8, BACK, 0), 5);
        assert_eq!(frame(&mut t, &ids, 0, BACK, 0), 8);
        assert_eq!(frame(&mut t, &ids, 5, ENTER, 0), 5);            // other keys do not move the focus
        assert_eq!(frame(&mut t, &ids, 5, None, 0), 5);
    }

    #[test]
    fn widgets_that_come_and_go() {
        let mut t = Traversal::default();
        assert_eq!(frame(&mut t, &[], 0, TAB, 0), 0);               // nothing focusable
        assert_eq!(frame(&mut t, &[4], 4, TAB, 0), 4);              // a single widget keeps the focus
        assert_eq!(frame(&mut t, &[2, 4, 6], 9, TAB, 0), 2);        // the focused widget is gone: start over
        assert_eq!(frame(&mut t, &[2, 4, 6], 9, BACK, 0), 6);
    }

    #[test]
    fn text_area_keeps_plain_tab() {
        let mut t = Traversal::default();
        let ids = [1, 2, 3];
        assert_eq!(frame(&mut t, &ids, 1, TAB, 2), 2);              // Tab enters the text area ...
        assert_eq!(frame(&mut t, &ids, 2, None, 2), 2);             // (it registers while focused)
        t.begin(2, TAB);
        assert!(!t.moving());                                       // ... and then belongs to it
        assert_eq!(frame(&mut t, &ids, 2, TAB, 2), 2);
        assert_eq!(frame(&mut t, &ids, 2, CTRL_TAB, 2), 3);         // Ctrl+Tab and Shift+Tab leave it
        assert_eq!(frame(&mut t, &ids, 2, None, 2), 2);
        assert_eq!(frame(&mut t, &ids, 2, BACK, 2), 1);
        assert_eq!(frame(&mut t, &ids, 1, TAB, 2), 2);              // the rule does not stick to other widgets
        assert_eq!(frame(&mut t, &ids, 1, None, 2), 1);
        assert_eq!(frame(&mut t, &ids, 1, TAB, 2), 2);
    }

    #[test]
    fn a_widget_that_takes_the_place_of_the_text_area_does_not_keep_tab() {
        let mut t = Traversal::default();
        assert_eq!(frame(&mut t, &[1, 2], 2, None, 2), 2);
        // a bar opens above the text: a field now has the number the text area had, and the focus stays on it
        assert_eq!(frame(&mut t, &[2, 3, 4], 2, None, 4), 2);
        assert_eq!(frame(&mut t, &[2, 3, 4], 2, TAB, 4), 3);
    }

    #[test]
    fn activation_only_for_the_focused_widget() {
        let mut t = Traversal::default();
        t.begin(5, ENTER);
        assert!(t.activates(5, 5, ENTER, None));
        assert!(t.activates(5, 5, None, Some(' ' as u32)));
        assert!(!t.activates(4, 5, ENTER, None));                   // a list or text field (5) has the focus: the button (4) stays quiet
        assert!(!t.activates(4, 5, None, Some(' ' as u32)));
        assert!(!t.activates(4, 0, ENTER, None));                   // nothing focused: nothing is activated
        assert!(!t.activates(0, 0, ENTER, None));
        assert!(!t.activates(5, 5, Some(Key { code: key::ESC, mods: 0 }), None));
        assert!(!t.activates(5, 5, Some(Key { code: key::DOWN, mods: 0 }), None));
        assert!(!t.activates(5, 5, Some(Key { code: key::ENTER, mods: MOD_CTRL }), None));
        assert!(!t.activates(5, 5, None, Some('x' as u32)));
        t.begin(5, TAB);
        assert!(!t.activates(5, 5, TAB, None));
    }

    #[test]
    fn flag_bits_in_mods_are_not_modifiers() {
        const FLAG: u8 = 0x80;                                      // a reserved bit above MOD_MASK
        let mut t = Traversal::default();
        let ids = [1, 2, 3];
        assert_eq!(frame(&mut t, &ids, 1, Some(Key { code: key::TAB, mods: FLAG }), 0), 2);              // Tab
        assert_eq!(frame(&mut t, &ids, 2, Some(Key { code: key::TAB, mods: MOD_SHIFT | FLAG }), 0), 1);  // Shift+Tab
        assert_eq!(frame(&mut t, &ids, 1, Some(Key { code: key::TAB, mods: MOD_CTRL | FLAG }), 0), 2);   // Ctrl+Tab
        let enter = Some(Key { code: key::ENTER, mods: FLAG });
        t.begin(2, enter);
        assert!(t.activates(2, 2, enter, None));                    // Enter presses the focused button
        let esc = Some(Key { code: key::ESC, mods: FLAG });
        dialog_frame(&mut t, &ids, &[7, 8], 2, None);
        t.begin(8, esc);
        t.trap(8, false);
        assert!(t.cancels(esc));                                    // Escape cancels the dialog
        assert!(!t.cancels(Some(Key { code: key::ESC, mods: MOD_SHIFT | FLAG })));
    }

    #[test]
    fn grabbed_keyboard() {
        let mut t = Traversal::default();
        let ids = [1, 2];
        t.begin(0, TAB);                                            // first frame: the app grabs before its widgets
        t.grab();
        assert!(!t.moving());
        for id in ids {
            t.visit(id, 0);
        }
        assert_eq!(t.end(0), None);
        t.begin(1, TAB);                                            // later frames: known from the start
        assert!(!t.moving());
        assert!(!t.activates(1, 1, ENTER, None));
        t.grab();
        assert_eq!(t.end(1), None);
        t.begin(1, None);                                           // the app stopped grabbing
        assert_eq!(t.end(1), None);
        assert_eq!(frame(&mut t, &ids, 1, TAB, 0), 2);
    }

    /// One frame with a dialog open: `back` are the widgets behind it, `ids` its own. Returns the new focus.
    fn dialog_frame(t: &mut Traversal, back: &[u32], ids: &[u32], focus: u32, key: Option<Key>) -> u32 {
        t.begin(focus, key);
        for id in back {
            t.visit(*id, focus);
        }
        t.trap(focus, false);
        for id in ids {
            t.visit(*id, focus);
        }
        t.end(focus).unwrap_or(focus)
    }

    /// The same for a destructive confirmation (Cancel first, the destructive button last).
    fn danger_frame(t: &mut Traversal, back: &[u32], ids: &[u32], focus: u32, key: Option<Key>) -> u32 {
        t.begin(focus, key);
        for id in back {
            t.visit(*id, focus);
        }
        t.trap(focus, true);
        for id in ids {
            t.visit(*id, focus);
        }
        t.end(focus).unwrap_or(focus)
    }

    #[test]
    fn danger_dialog_starts_on_cancel() {
        let mut t = Traversal::default();
        let (back, dlg) = ([1, 2, 3], [4, 5]);                      // 4 = Cancel, 5 = Delete
        assert_eq!(danger_frame(&mut t, &back, &dlg, 2, None), 4);  // opens: Cancel is focused ...
        t.begin(4, ENTER);
        t.trap(4, true);
        assert!(t.activates(4, 4, ENTER, None));                    // ... so Enter cancels
        assert!(!t.activates(5, 4, ENTER, None));                   // and does not press Delete
        assert_eq!(t.end(4), None);
        assert_eq!(danger_frame(&mut t, &back, &dlg, 4, TAB), 5);   // Tab reaches Delete; the trap holds
        assert_eq!(danger_frame(&mut t, &back, &dlg, 5, TAB), 4);
        assert_eq!(danger_frame(&mut t, &back, &dlg, 4, BACK), 5);
        assert_eq!(danger_frame(&mut t, &back, &dlg, 2, None), 4);  // the focus got behind the dialog: back to Cancel
        assert_eq!(frame(&mut t, &back, 4, None, 0), 2);            // closes: the focus returns
        assert_eq!(dialog_frame(&mut t, &back, &dlg, 2, None), 5);  // a normal dialog still starts on its confirm button
    }

    #[test]
    fn escape_cancels_an_open_dialog() {
        const ESC: Option<Key> = Some(Key { code: key::ESC, mods: 0 });
        let mut t = Traversal::default();
        t.begin(1, ESC);
        assert!(!t.cancels(ESC));                                   // no dialog
        t.trap(1, false);
        assert!(!t.cancels(ESC));                                   // opening frame: the key was not meant for the dialog
        t.visit(4, 1);
        t.end(1);
        for danger in [false, true] {
            t.begin(4, ESC);
            t.trap(4, danger);
            assert!(t.cancels(ESC));                                // open: Escape cancels, normal or danger
            assert!(!t.cancels(ENTER));
            assert!(!t.cancels(Some(Key { code: key::ESC, mods: MOD_CTRL })));
            assert!(!t.cancels(None));
            t.visit(4, 4);
            t.end(4);
        }
        t.begin(4, ESC);                                            // closed again: Escape is an ordinary key
        assert!(!t.cancels(ESC));
        t.end(4);
    }

    #[test]
    fn dialog_traps_tab_and_gives_the_focus_back() {
        let mut t = Traversal::default();
        let (back, dlg) = ([1, 2, 3], [4, 5]);
        assert_eq!(frame(&mut t, &back, 1, TAB, 0), 2);
        assert_eq!(dialog_frame(&mut t, &back, &dlg, 2, None), 5);  // opens: the default (last) button is focused
        assert_eq!(dialog_frame(&mut t, &back, &dlg, 5, TAB), 4);   // Tab wraps inside the dialog
        assert_eq!(dialog_frame(&mut t, &back, &dlg, 4, TAB), 5);
        assert_eq!(dialog_frame(&mut t, &back, &dlg, 5, BACK), 4);
        assert_eq!(dialog_frame(&mut t, &back, &dlg, 4, BACK), 5);  // Shift+Tab wraps too, never to 3
        assert_eq!(dialog_frame(&mut t, &back, &dlg, 5, CTRL_TAB), 4);
        assert_eq!(dialog_frame(&mut t, &back, &dlg, 0, TAB), 4);   // a click cleared the focus: Tab starts in the dialog
        assert_eq!(dialog_frame(&mut t, &back, &dlg, 2, None), 5);  // the focus got behind the dialog: pulled back
        assert!(!t.activates(2, 5, ENTER, None));                   // Enter is for the dialog's button only
        assert!(t.activates(5, 5, ENTER, None));
        assert_eq!(frame(&mut t, &back, 5, None, 0), 2);            // closes: back to where the focus was
        assert_eq!(frame(&mut t, &back, 2, TAB, 0), 3);             // and the whole window is in the Tab order again
    }

    #[test]
    fn dialog_edge_cases() {
        let mut t = Traversal::default();
        assert_eq!(dialog_frame(&mut t, &[1], &[7, 8], 0, None), 8); // opened with nothing focused ...
        assert_eq!(frame(&mut t, &[1], 8, None, 0), 0);             // ... closes to nothing focused
        assert_eq!(dialog_frame(&mut t, &[1], &[7, 8], 1, None), 8);
        t.begin(8, None);                                           // closing frame in which the app focuses a widget itself
        t.visit(1, 3);
        assert_eq!(t.end(3), None);
        assert_eq!(dialog_frame(&mut t, &[1], &[], 1, TAB), 1);     // a dialog without widgets: the focus stays put
        assert_eq!(dialog_frame(&mut t, &[1, 2], &[], 1, TAB), 1);
    }

    #[test]
    fn list_and_rename_field_keep_their_keys() {
        // Widget 2 is a list, a table or an inline-rename text field with the focus; 1 and 3 are buttons.
        let mut t = Traversal::default();
        for k in [key::ENTER, key::ESC, key::UP, key::DOWN, key::LEFT, key::RIGHT] {
            let k = Some(Key { code: k, mods: 0 });
            t.begin(2, k);
            assert!(!t.moving());                                   // the key is not a focus move: the widget and the app get it
            for id in [1, 3] {
                t.visit(id, 2);
                assert!(!t.activates(id, 2, k, None));              // and no button takes it as a press
            }
            assert_eq!(t.end(2), None);
        }
        t.begin(2, None);
        assert!(!t.activates(1, 2, None, Some(' ' as u32)));        // Space typed into the field or list
    }
}
