use super::*;
use alloc::rc::Rc;

/// A text written with its carets: `|` is a caret, `[` and `]` frame a selection with the caret at `]`.
/// The first one is the primary caret.
fn set(marked: &str) -> (String, Cursor, Vec<Cursor>) {
    let mut s = String::new();
    let mut v = Vec::new();
    let mut from = 0;
    for ch in marked.chars() {
        match ch {
            '|' => v.push(Cursor::at(s.len())),
            '[' => from = s.len(),
            ']' => v.push(Cursor { pos: s.len(), anchor: Some(from) }),
            other => s.push(other),
        }
    }
    let c = v.remove(0);
    (s, c, v)
}

fn shown(s: &str, c: &Cursor, extra: &[Cursor]) -> String {
    let mut marks: Vec<(usize, char)> = Vec::new();
    for x in all(c, extra) {
        match x.selection() {
            Some((a, b)) => marks.extend([(a, '['), (b, ']')]),
            None => marks.push((x.pos, '|')),
        }
    }
    marks.sort_by_key(|m| m.0);
    let mut out = String::new();
    let mut from = 0;
    for (at, m) in marks {
        out.push_str(&s[from..at]);
        out.push(m);
        from = at;
    }
    out.push_str(&s[from..]);
    out
}

struct Board(Option<String>);

impl Clipboard for Board {
    fn get(&mut self) -> Option<String> {
        self.0.clone()
    }
    fn set(&mut self, text: &str) -> bool {
        self.0 = Some(String::from(text));
        true
    }
}

const MULTI: Opts = Opts { multiline: true, password: false };

/// Press a key on `marked` and show what comes of it.
fn press(marked: &str, code: u32, mods: u8) -> String {
    let (mut s, mut c, mut x) = set(marked);
    let mut h = History::default();
    handle_key_all(&mut s, &mut c, &mut x, &mut h, Key { code, mods }, MULTI, &mut Board(None));
    shown(&s, &c, &x)
}

#[test]
fn typing_goes_to_every_caret_and_undo_brings_them_all_back() {
    let (mut s, mut c, mut x) = set("|one\n|two\n|três");
    let mut h = History::default();
    for ch in ["é", "n", " "] {
        assert!(type_all(&mut s, &mut c, &mut x, &mut h, ch));
    }
    assert_eq!(shown(&s, &c, &x), "én |one\nén |two\nén |três");
    assert!(undo(&mut s, &mut c, &mut h));
    x = h.take_carets().unwrap().split_off(1);
    assert_eq!(shown(&s, &c, &x), "|one\n|two\n|três");
    assert!(!h.can_undo(), "a word and its space are one step");
    assert!(redo(&mut s, &mut c, &mut h));
    x = h.take_carets().unwrap().split_off(1);
    assert_eq!(shown(&s, &c, &x), "én |one\nén |two\nén |três");
}

#[test]
fn erasing_merges_carets_that_meet() {
    assert_eq!(press("a|b|c", key::BACKSPACE, 0), "|c");
    assert_eq!(press("a|b|c", key::DELETE, 0), "a|");
    assert_eq!(press("|a|a", key::BACKSPACE, 0), "|a");
    assert_eq!(press("on|e tw|o", key::BACKSPACE, MOD_CTRL), "|e |o");
    assert_eq!(press("o|n|e two", key::BACKSPACE, MOD_CTRL), "|e two");
    assert_eq!(press("é|ü|", key::BACKSPACE, 0), "|");
}

#[test]
fn movement_acts_on_all_and_joins_at_the_ends_of_the_text() {
    assert_eq!(press("a|b\nc|d", key::LEFT, 0), "|ab\n|cd");
    assert_eq!(press("|a|b", key::LEFT, 0), "|ab");
    assert_eq!(press("ab|\ncd|", key::HOME, 0), "|ab\n|cd");
    assert_eq!(press("|ab\n|cd", key::END, MOD_SHIFT), "[ab]\n[cd]");
    assert_eq!(press("one| two|", key::LEFT, MOD_CTRL), "|one |two");
}

#[test]
fn selections_that_overlap_become_one() {
    let (s, mut c, mut x) = set("[abc]def");
    x.push(Cursor { pos: 4, anchor: Some(2) });
    merge(&mut c, &mut x);
    assert_eq!(shown(&s, &c, &x), "[abcd]ef");
    let (s, mut c, mut x) = set("[ab][cd]");
    merge(&mut c, &mut x);
    assert_eq!(shown(&s, &c, &x), "[ab][cd]", "neighbours stay two");
}

#[test]
fn enter_keeps_each_lines_indentation() {
    assert_eq!(press("  a|\n\tb|", key::ENTER, 0), "  a\n  |\n\tb\n\t|");
}

#[test]
fn paste_gives_a_line_to_each_caret_when_the_numbers_match() {
    let paste = |marked: &str, clip: &str| {
        let (mut s, mut c, mut x) = set(marked);
        let mut h = History::default();
        paste_all(&mut s, &mut c, &mut x, &mut h, &mut Board(Some(String::from(clip))));
        shown(&s, &c, &x)
    };
    assert_eq!(paste("a|\nb|", "1\n2\n"), "a1|\nb2|");
    assert_eq!(paste("a|\nb|", "xy"), "axy|\nbxy|");
    assert_eq!(paste("a|\nb|", "1\n2\n3"), "a1\n2\n3|\nb1\n2\n3|");
}

#[test]
fn copy_and_cut_take_the_selections_in_the_order_of_the_text() {
    let (mut s, mut c, mut x) = set("[one] two [three]");
    core::mem::swap(&mut c, &mut x[0]);
    let mut h = History::default();
    let mut clip = Board(None);
    assert!(cut_all(&mut s, &mut c, &mut x, &mut h, &mut clip));
    assert_eq!((clip.0.as_deref(), shown(&s, &c, &x).as_str()), (Some("one\nthree"), "| two |"));
}

#[test]
fn ctrl_d_takes_the_word_then_the_next_matches_with_the_same_case() {
    let (s, mut c, mut x) = set("ab Ab a|b ab");
    let expect = ["ab Ab [ab] ab", "ab Ab [ab] [ab]", "[ab] Ab [ab] [ab]"];
    for want in expect {
        assert!(add_next_match(&s, &mut c, &mut x));
        assert_eq!(shown(&s, &c, &x), want);
    }
    assert!(!add_next_match(&s, &mut c, &mut x), "all are taken");
    assert_eq!(c.selection(), Some((0, 2)), "the newest is the primary caret");
    assert!(drop_last(&mut c, &mut x));
    assert_eq!(shown(&s, &c, &x), "ab Ab [ab] [ab]");
}

#[test]
fn all_matches_and_the_limit() {
    let (s, mut c, mut x) = set("[aa] aaaa");
    assert_eq!(select_all_matches(&s, &mut c, &mut x), Ok(3));
    assert_eq!(shown(&s, &c, &x), "[aa] [aa][aa]");
    let long = "a ".repeat(MAX_CARETS + 5);
    let (mut c, mut x) = (Cursor { pos: 1, anchor: Some(0) }, Vec::new());
    assert_eq!(select_all_matches(&long, &mut c, &mut x), Err(MAX_CARETS));
    assert!(!add(&mut c, &mut x, Cursor::at(long.len())));
}

#[test]
fn carets_above_and_below_keep_the_column_and_stop_at_the_ends() {
    let (s, mut c, mut x) = set("abc|d\nx\nefgh");
    assert!(!add_vertical(&s, &mut c, &mut x, false));
    assert!(add_vertical(&s, &mut c, &mut x, true));
    assert_eq!(shown(&s, &c, &x), "abc|d\nx|\nefgh");
    assert!(add_vertical(&s, &mut c, &mut x, true));
    assert_eq!(shown(&s, &c, &x), "abc|d\nx|\ne|fgh");
    assert!(!add_vertical(&s, &mut c, &mut x, true));
}

fn lines(marked: &str, command: LineCommand) -> String {
    let (mut s, mut c, mut x) = set(marked);
    let mut h = History::default();
    let before = shown(&s, &c, &x);
    if line_command(&mut s, &mut c, &mut x, &mut h, command) {
        let after = shown(&s, &c, &x);
        let (mut back, mut cursor) = (s.clone(), c);
        assert!(undo(&mut back, &mut cursor, &mut h));
        let mut carets = h.take_carets().unwrap();
        let first = carets.remove(0);
        assert_eq!(shown(&back, &first, &carets), before, "undo");
        return after;
    }
    before
}

#[test]
fn lines_move_up_and_down_and_stay_at_the_ends() {
    use LineCommand::*;
    assert_eq!(lines("one\ntw|o\nthree", MoveUp), "tw|o\none\nthree");
    assert_eq!(lines("one\ntw|o\nthree", MoveDown), "one\nthree\ntw|o");
    assert_eq!(lines("o|ne\ntwo", MoveUp), "o|ne\ntwo");
    assert_eq!(lines("one\ntw|o", MoveDown), "one\ntw|o");
    assert_eq!(lines("é\n|a\nb\n|c", MoveUp), "|a\né\n|c\nb");
    assert_eq!(lines("[a\nb\n]c", MoveDown), "c\n[a\nb]");
}

#[test]
fn lines_are_duplicated_and_deleted() {
    use LineCommand::*;
    assert_eq!(lines("a|b\ncd", Duplicate), "ab\na|b\ncd");
    assert_eq!(lines("a|\nx\nb|", Duplicate), "a\na|\nx\nb\nb|");
    assert_eq!(lines("ab\nc|d\nef", Delete), "ab\ne|f");
    assert_eq!(lines("ab\nc|d", Delete), "a|b");
    assert_eq!(lines("ab|", Delete), "|");
    assert_eq!(lines("a|1\nb\nc|1\nd", Delete), "b|\nd|");
}

#[test]
fn lines_are_indented_and_taken_back() {
    use LineCommand::*;
    assert_eq!(lines("[a\n\nb]\nc", Indent), "[    a\n\n    b]\nc");
    assert_eq!(lines("    a|\n  b|\n\tc|\nd|", Unindent), "a|\nb|\nc|\nd|");
    assert_eq!(lines("x|", Unindent), "x|");
}

#[test]
fn a_secret_takes_no_step_of_several_pieces() {
    let (mut s, mut c, mut x) = set("a|b|");
    let mut h = History::default();
    h.forbid_with_cap(16);
    assert!(!type_all(&mut s, &mut c, &mut x, &mut h, "z"));
    assert!(!line_command(&mut s, &mut c, &mut x, &mut h, LineCommand::Duplicate));
    assert_eq!(s, "ab");
}

#[test]
fn a_large_text_with_many_carets_is_one_pass() {
    let mut s = "0123456789abcde\n".repeat(1 << 20);
    let mut c = Cursor::at(0);
    let mut x: Vec<Cursor> = (1..1000).map(|i| Cursor::at(i * 16 * 1000)).collect();
    let mut h = History::default();
    let began = std::time::Instant::now();
    for _ in 0..10 {
        assert!(type_all(&mut s, &mut c, &mut x, &mut h, "q"));
    }
    assert!(began.elapsed().as_secs() < 5);
    assert_eq!(&s[..11], "qqqqqqqqqq0");
}

#[test]
fn alt_click_adds_a_caret_and_takes_it_away_but_never_the_last() {
    let (s, mut c, mut x) = set("a|bcd");
    assert!(toggle_at(&mut c, &mut x, 3));
    assert_eq!(shown(&s, &c, &x), "a|bc|d");
    assert!(!toggle_at(&mut c, &mut x, 1));
    assert_eq!(shown(&s, &c, &x), "abc|d");
    assert!(!toggle_at(&mut c, &mut x, 3));
    assert_eq!(shown(&s, &c, &x), "abc|d");
}

#[test]
fn a_column_skips_rows_that_end_before_it() {
    let s = "abcdé\nab\n\nabcdef";
    let rows = [(0, 6), (7, 9), (10, 10), (11, 17)];
    let (mut c, mut x) = (Cursor::default(), Vec::new());
    column_select(s, |i| rows[i], (0, 2), (3, 4), &mut c, &mut x);
    assert_eq!(shown(s, &c, &x), "ab[cd]é\nab|\n\nab[cd]ef");
    assert_eq!(c.selection(), Some((13, 15)), "the pointer's row");
    column_select(s, |i| rows[i], (3, 5), (0, 3), &mut c, &mut x);
    assert_eq!(shown(s, &c, &x), "abc[dé]\nab\n\nabc[de]f");
}

#[test]
fn dragged_text_moves_or_copies_as_one_step() {
    let go = |marked: &str, to: usize, copy: bool| {
        let (mut s, mut c, mut x) = set(marked);
        let mut h = History::default();
        let range = c.selection().unwrap();
        let done = drop_text(&mut s, &mut c, &mut x, &mut h, range, to, copy);
        let after = shown(&s, &c, &x);
        if done {
            assert!(undo(&mut s, &mut c, &mut h));
            assert!(!h.can_undo());
        }
        after
    };
    assert_eq!(go("[ab]cdef", 4, false), "cd[ab]ef");
    assert_eq!(go("abcd[ef]", 0, false), "[ef]abcd");
    assert_eq!(go("[ab]cd", 4, true), "abcd[ab]");
    assert_eq!(go("a[bcd]e", 2, false), "a[bcd]e", "inside itself");
    assert_eq!(go("a[bcd]e", 4, false), "a[bcd]e", "back where it was");
}

#[test]
fn every_caret_keeps_its_column_across_short_lines() {
    let s = "abcdef\nx\nabcdef\nabcdef\ny\nabcdef";
    let rows: Vec<(usize, usize)> = layout_rows(s, 0);
    let col = |p: usize| (p - line_start(s, p)) as i32;
    let down = |c: &mut Cursor, want: i32| {
        let (a, e) = rows[row_of(&rows, c.pos) + 1];
        c.pos = (a + want as usize).min(e);
    };
    let mut extra = [Cursor::at(3), Cursor::at(20)]; // column 3 of the first line, column 4 of the fourth
    let mut columns = Columns::default();
    columns.vertical(&mut extra, col, down);
    assert_eq!([col(extra[0].pos), col(extra[1].pos)], [1, 1], "the short lines");
    columns.vertical(&mut extra, col, down);
    assert_eq!([col(extra[0].pos), col(extra[1].pos)], [3, 4]);
}

#[test]
fn comments_toggle_on_every_touched_line_as_one_step() {
    let toggle = |marked: &str, signs: &Comment| {
        let (mut s, mut c, mut x) = set(marked);
        let mut h = History::default();
        toggle_comment(&mut s, &mut c, &mut x, &mut h, signs);
        let once = shown(&s, &c, &x);
        toggle_comment(&mut s, &mut c, &mut x, &mut h, signs);
        (once, shown(&s, &c, &x))
    };
    let line = Comment { line: Some("//"), block: None };
    let (on, off) = toggle("  [a\n\n    b]\nc", &line);
    assert_eq!(on, "  [// a\n\n  //   b]\nc", "the selection keeps what was put in front of it");
    assert_eq!(off, "  [a\n\n    b]\nc");
    let block = Comment { line: None, block: Some(("<!--", "-->")) };
    let (on, off) = toggle(" <p>|</p>", &block);
    assert_eq!(on, " <!-- <p>|</p> -->");
    assert_eq!(off, " <p>|</p>");
}

#[test]
fn a_language_indents_after_openings_and_takes_a_step_back_at_closers() {
    let rule = Rc::new(Indent { unit: String::from("  "), after: alloc::vec![String::from("{")], closers: alloc::vec!['}'] });
    let (mut s, mut c, mut x) = set("a {|\nb {|");
    let mut h = History::default();
    h.set_indent(Some(rule));
    assert!(enter_all(&mut s, &mut c, &mut x, &mut h));
    assert_eq!(shown(&s, &c, &x), "a {\n  |\nb {\n  |");
    assert!(type_all(&mut s, &mut c, &mut x, &mut h, "}"));
    assert_eq!(shown(&s, &c, &x), "a {\n}|\nb {\n}|");
}

#[test]
fn what_changed_is_reported_once_as_one_range() {
    let (mut s, mut c, mut x) = set("ab|\ncd|\nef");
    let mut h = History::default();
    h.sync_lines(&s);
    h.take_changed();
    assert!(type_all(&mut s, &mut c, &mut x, &mut h, "1"));
    assert_eq!(h.take_changed(), Some((2, 7)), "from the first caret to the last");
    assert_eq!(h.take_changed(), None);
    assert!(undo(&mut s, &mut c, &mut h));
    let (from, to) = h.take_changed().unwrap();
    assert!(from <= 2 && to >= 5);
}
