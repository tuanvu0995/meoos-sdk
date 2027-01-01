//! A command of an Edit menu on its way to the text field that has the keyboard. The field takes it when it is
//! drawn: in the frame the app sent it, or, if the field was drawn before that, in the next one. After that
//! frame it is dropped. No screen and no system here, so that it is tested on the development computer.

use crate::textmodel::{EditCommand, EditState};

#[derive(Default)]
pub struct EditQueue {
    waiting: Option<Waiting>,
}

struct Waiting {
    /// The widget the command is for.
    to: u32,
    command: EditCommand,
    /// The frame it was sent in is over.
    late: bool,
}

impl EditQueue {
    pub fn send(&mut self, to: u32, command: EditCommand) {
        self.waiting = Some(Waiting { to, command, late: false });
    }

    /// Does a command wait for field `id`? Ask before working out what `take` needs.
    pub fn waits_for(&self, id: u32) -> bool {
        self.waiting.as_ref().is_some_and(|w| w.to == id)
    }

    /// Field `id` asks for its command. It gets it only while it still has the keyboard (`focus`), no dialog
    /// is open (`modal`) and `can`, what it can do now, still allows it; otherwise the command is dropped.
    pub fn take(&mut self, id: u32, focus: u32, modal: bool, can: EditState) -> Option<EditCommand> {
        if !self.waits_for(id) {
            return None;
        }
        let command = self.waiting.take()?.command;
        (focus == id && !modal && can.allows(command)).then_some(command)
    }

    /// The frame is over. True: a command still waits for a field that was drawn before it was sent, so draw
    /// one more frame.
    pub fn frame_end(&mut self) -> bool {
        match &mut self.waiting {
            Some(w) if !w.late => {
                w.late = true;
                true
            }
            _ => {
                self.waiting = None;
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIELD: u32 = 3;
    const CAN: EditState = EditState { undo: false, redo: false, cut: false, copy: true, paste: false, select_all: true };
    const COPY: EditCommand = EditCommand::Copy;

    #[test]
    fn a_field_drawn_after_the_command_takes_it_in_the_same_frame() {
        let mut q = EditQueue::default();
        q.send(FIELD, COPY);
        assert!(!q.waits_for(FIELD + 1));
        assert_eq!(q.take(FIELD + 1, FIELD, false, CAN), None);
        assert_eq!(q.take(FIELD, FIELD, false, CAN), Some(COPY));
        assert!(!q.frame_end());
        assert!(!q.waits_for(FIELD));
    }

    #[test]
    fn a_field_drawn_before_the_command_takes_it_in_the_next_frame() {
        let mut q = EditQueue::default();
        assert_eq!(q.take(FIELD, FIELD, false, CAN), None);
        q.send(FIELD, COPY);
        assert!(q.frame_end());
        assert_eq!(q.take(FIELD, FIELD, false, CAN), Some(COPY));
        assert!(!q.frame_end());
    }

    #[test]
    fn a_command_nobody_takes_lasts_one_more_frame() {
        let mut q = EditQueue::default();
        q.send(FIELD, COPY);
        assert!(q.frame_end());
        assert!(!q.frame_end());
        assert!(!q.waits_for(FIELD));
    }

    #[test]
    fn a_field_that_may_no_longer_do_it_drops_the_command() {
        let lost_keyboard = (FIELD + 1, false, CAN);
        let dialog = (FIELD, true, CAN);
        let not_allowed = (FIELD, false, EditState::default());
        for (focus, modal, can) in [lost_keyboard, dialog, not_allowed] {
            let mut q = EditQueue::default();
            q.send(FIELD, COPY);
            assert!(q.frame_end());
            assert_eq!(q.take(FIELD, focus, modal, can), None);
            assert_eq!(q.take(FIELD, FIELD, false, CAN), None);
        }
    }
}
