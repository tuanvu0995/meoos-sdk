//! Which waiting events one frame of c3ui takes (`ui::run`). Pure logic, tested on the host by
//! `tools/test-input.sh`.
//!
//! A frame is built for one event. Before the frame is drawn the events that are already waiting are
//! looked at, so that an app that is slower than the input does not fall further and further behind:
//!
//! - Characters typed into a text field are taken together (up to `CHARS_PER_FRAME`), so a burst of
//!   typing costs one frame.
//! - Pointer moves are only positions: all waiting moves are applied at once, also when they lie between
//!   key events. (Before, one move between two characters ended the burst, the app handled one event per
//!   frame, and with a moving pointer its window queue filled up until events were lost.)
//! - Every other event (a key, a button, a scroll step ...) ends the frame's intake and is kept for the
//!   next frame. Nothing but a pointer move is ever merged, and nothing is taken out of order: a key that
//!   follows characters is handled after them, characters that follow a key are handled after the key.

/// What kind of event this is, for the intake.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// A typed character.
    Char,
    /// A key press or release.
    Key,
    /// A pointer move.
    Move,
    /// Anything else.
    Other,
}

/// The most characters one frame takes on top of its first event.
pub const CHARS_PER_FRAME: usize = 64;

/// Something the system told the window that the app is to hear once, however often it was told before the app
/// asked. It carries no data: what there is to fetch waits in the system.
#[derive(Default)]
pub struct Notice(bool);

impl Notice {
    pub fn raise(&mut self) {
        self.0 = true;
    }

    /// True once after any number of `raise`, then false until the next one.
    pub fn take(&mut self) -> bool {
        core::mem::take(&mut self.0)
    }
}

/// Take what belongs to the frame of `first` out of the queue.
///
/// `text`: a text field has the keyboard. `poll` returns the next waiting event, if any, without
/// blocking. Characters that join the frame are pushed to `chars` (after the first event's own
/// character, which the caller holds); every waiting pointer move is passed to `on_move`. Returns the
/// event that must start the next frame, if one was taken out of the queue and not used.
pub fn gather<E>(
    first: Kind,
    text: bool,
    chars: &mut alloc::vec::Vec<u32>,
    kind_of: impl Fn(&E) -> Kind,
    char_of: impl Fn(&E) -> u32,
    mut poll: impl FnMut() -> Option<E>,
    mut on_move: impl FnMut(&E),
) -> Option<E> {
    if first == Kind::Other {
        return None;
    }
    let burst = first == Kind::Char && text;
    while let Some(next) = poll() {
        match kind_of(&next) {
            Kind::Move => on_move(&next),
            Kind::Char if burst && chars.len() < CHARS_PER_FRAME => chars.push(char_of(&next)),
            _ => return Some(next),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::collections::VecDeque;
    use alloc::vec::Vec;

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Ev {
        Ch(char),
        Key(u32, bool), // code, pressed
        Move(i32),
        Down,
        Up,
    }

    fn kind(e: &Ev) -> Kind {
        match e {
            Ev::Ch(_) => Kind::Char,
            Ev::Key(..) => Kind::Key,
            Ev::Move(_) => Kind::Move,
            _ => Kind::Other,
        }
    }

    /// Run the event loop of `ui::run` over a queue: what each frame saw, in order, and where the
    /// pointer ended. `feed` adds events while the app is busy drawing (after a frame's intake).
    fn run(queue: &[Ev], text: bool) -> (Vec<Ev>, i32, usize) {
        let mut q: VecDeque<Ev> = queue.iter().copied().collect();
        let (mut seen, mut pointer, mut frames) = (Vec::new(), -1, 0);
        let mut pending: Option<Ev> = None;
        loop {
            let first = match pending.take().or_else(|| q.pop_front()) {
                Some(e) => e,
                None => break,
            };
            let mut chars = Vec::new();
            if let Ev::Move(x) = first {
                pointer = x;
            }
            pending = gather(kind(&first), text, &mut chars, kind, |e| if let Ev::Ch(c) = e { *c as u32 } else { 0 }, || q.pop_front(), |m| {
                if let Ev::Move(x) = m {
                    pointer = *x;
                }
            });
            // the frame: the first event, then the characters that joined it
            if !matches!(first, Ev::Move(_)) {
                seen.push(first);
            }
            seen.extend(chars.iter().map(|c| Ev::Ch(char::from_u32(*c).unwrap())));
            frames += 1;
        }
        (seen, pointer, frames)
    }

    fn without_moves(q: &[Ev]) -> Vec<Ev> {
        q.iter().copied().filter(|e| !matches!(e, Ev::Move(_))).collect()
    }

    #[test]
    fn a_notice_is_heard_once() {
        let mut n = Notice::default();
        assert!(!n.take());
        n.raise();
        n.raise(); // two events before the app asked
        assert!(n.take());
        assert!(!n.take());
        n.raise();
        assert!(n.take());
    }

    const BS: u32 = 0x100;
    const ENTER: u32 = 0x102;

    #[test]
    fn a_burst_reaches_the_widgets_once_and_in_order() {
        // char, char, Backspace, char, pointer move, Enter, the releases, a click, more typing
        let q = [
            Ev::Ch('a'), Ev::Ch('b'), Ev::Key(BS, true), Ev::Key(BS, false), Ev::Ch('c'), Ev::Move(5), Ev::Key(ENTER, true),
            Ev::Key(ENTER, false), Ev::Move(6), Ev::Move(7), Ev::Down, Ev::Up, Ev::Ch('d'), Ev::Move(8), Ev::Ch('e'), Ev::Ch('f'),
        ];
        for text in [true, false] {
            let (seen, pointer, _) = run(&q, text);
            assert_eq!(seen, without_moves(&q));            // every key, character and button, exactly once, same order
            assert_eq!(pointer, 8);                         // and the pointer ends on the last position
        }
    }

    #[test]
    fn typing_with_a_moving_pointer_still_costs_few_frames() {
        let mut q = Vec::new();
        for i in 0..40 {
            q.push(Ev::Ch((b'a' + (i % 26) as u8) as char));
            q.push(Ev::Move(i));
            q.push(Ev::Move(i + 100));
        }
        let (seen, pointer, frames) = run(&q, true);
        assert_eq!(seen, without_moves(&q));
        assert_eq!(pointer, 139);
        assert_eq!(frames, 1);                              // one frame for the whole burst (it was 80 before)
        let (seen, _, frames) = run(&q, false);             // no text field: one character per frame, none lost
        assert_eq!(seen, without_moves(&q));
        assert_eq!(frames, 40);
    }

    #[test]
    fn limits_and_order_around_keys() {
        // more characters than one frame takes: the rest starts the next frame
        let q: Vec<Ev> = (0..200).map(|i| Ev::Ch((b'a' + (i % 26) as u8) as char)).collect();
        let (seen, _, frames) = run(&q, true);
        assert_eq!(seen, q);
        assert_eq!(frames, 4);                              // 65 + 65 + 65 + 5
        // characters after a key are not pulled in front of it, and a key ends a run of characters
        let q = [Ev::Key(BS, true), Ev::Ch('x'), Ev::Ch('y'), Ev::Key(ENTER, true), Ev::Ch('z')];
        let (seen, _, frames) = run(&q, true);
        assert_eq!(seen, q);
        assert_eq!(frames, 4);                              // [BS] [x y] [Enter] [z]
        // a click between characters: the characters before it are typed where the focus was
        let q = [Ev::Ch('a'), Ev::Down, Ev::Up, Ev::Ch('b')];
        let (seen, _, frames) = run(&q, true);
        assert_eq!(seen, q);
        assert_eq!(frames, 4);
        // moves only: one frame, the latest position
        let (seen, pointer, frames) = run(&[Ev::Move(1), Ev::Move(2), Ev::Move(3)], true);
        assert!(seen.is_empty() && pointer == 3 && frames == 1);
    }
}
