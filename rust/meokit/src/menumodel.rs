//! The app's menus as data: what `Ui::menubar` takes, the text the display server gets for it
//! (`win_set_menus`, include/win.h) and which key press a shortcut text stands for. No system calls, so it
//! is also tested on the development computer (tools/test-input.sh).

use crate::textmodel::{key, Key, MOD_ALT, MOD_CTRL, MOD_LEADER, MOD_SHIFT};
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Default)]
struct Item {
    label: String,
    shortcut: String,
    sep: bool,
    /// The shortcut also triggers the item; `false`: a widget handles those keys itself.
    handled: bool,
    disabled: bool,
    /// `None`: the item cannot be checked.
    check: Option<bool>,
}

/// One menu of an app, built as `Menu::new("File").item("Save", "Ctrl+S").sep().item("Close", "Ctrl+W")` (see
/// `Ui::menubar`). The system takes 7 menus, "File", "Window" and "Help" included, and 20 lines in one menu,
/// separators included (docs/ui-guide.md, section 8).
///
/// SDK: stable (window)
pub struct Menu {
    title: String,
    items: Vec<Item>,
}

impl Menu {
    /// An empty menu.
    ///
    /// SDK: stable (window)
    pub fn new(title: &str) -> Menu {
        Menu { title: String::from(title), items: Vec::new() }
    }
    /// Adds an item. `shortcut`, such as "Ctrl+S", is shown in the menu and also chooses the item.
    ///
    /// SDK: stable (window)
    pub fn item(self, label: &str, shortcut: &str) -> Menu {
        self.push(label, shortcut, true, None)
    }
    /// An item whose shortcut is only displayed (a widget handles the keys itself, e.g. Copy/Paste).
    ///
    /// SDK: stable (window)
    pub fn item_hint(self, label: &str, shortcut: &str) -> Menu {
        self.push(label, shortcut, false, None)
    }
    /// Adds an item with a check mark in front of it while `on`.
    ///
    /// SDK: stable (window)
    pub fn check(self, label: &str, shortcut: &str, on: bool) -> Menu {
        self.push(label, shortcut, true, Some(on))
    }
    /// Says whether the item added last can be chosen; one that cannot is dimmed and its shortcut does nothing.
    ///
    /// SDK: stable (window)
    pub fn enabled(mut self, on: bool) -> Menu {
        if let Some(i) = self.items.last_mut() {
            i.disabled = !on;
        }
        self
    }
    /// Adds a divider.
    ///
    /// SDK: stable (window)
    pub fn sep(mut self) -> Menu {
        self.items.push(Item { sep: true, ..Item::default() });
        self
    }

    fn push(mut self, label: &str, shortcut: &str, handled: bool, check: Option<bool>) -> Menu {
        let (label, shortcut) = (String::from(label), String::from(shortcut));
        self.items.push(Item { label, shortcut, handled, check, ..Item::default() });
        self
    }
}

/// An item as the app refers to it: "Menu/Item", with the shortcut that triggers it ("" = none). A separator
/// and a disabled item have an empty path, so nothing matches them.
pub struct Entry {
    pub path: String,
    pub shortcut: String,
}

/// The description for `win_set_menus`, and one entry per item line in the same order: `WIN_EV_MENU` reports
/// the line's number.
pub fn describe(app: &str, menus: &[Menu]) -> (String, Vec<Entry>) {
    let mut spec = String::from("@");
    spec.push_str(app);
    spec.push('\n');
    let mut entries = Vec::new();
    for m in menus {
        spec.push_str(&m.title);
        spec.push('\n');
        for i in &m.items {
            spec.push('\t');
            if i.disabled {
                spec.push('!');
            }
            spec.push_str(if i.sep { "-" } else { &i.label });
            // "Paste" is declared as the paste item: the system then trusts a click on it (include/win.h)
            let paste = !i.sep && i.check.is_none() && i.label == "Paste";
            if !i.shortcut.is_empty() || i.check.is_some() || paste {
                spec.push('\t');
                spec.push_str(&i.shortcut);
            }
            if paste {
                spec.push_str("\tp");
            } else if let Some(on) = i.check {
                spec.push_str(if on { "\tc" } else { "\tu" });
            }
            spec.push('\n');
            let mut e = Entry { path: String::new(), shortcut: String::new() };
            if !i.sep && !i.disabled {
                e.path = alloc::format!("{}/{}", m.title, i.label);
                if i.handled {
                    e.shortcut = i.shortcut.clone();
                }
            }
            entries.push(e);
        }
    }
    (spec, entries)
}

/// The part of a shortcut text that a menu draws after the paw of the Leader key, or `None` for one that is
/// written in words. The rule of the menu bar (gui/appmenu.c, `appmenu_leader_text`): "Leader..." and Ctrl,
/// with or without Shift, and one character.
pub fn leader_text(shortcut: &str) -> Option<&str> {
    if let Some(rest) = shortcut.strip_prefix("Leader") {
        return Some(rest);
    }
    let key = shortcut.strip_prefix("Ctrl+")?;
    let key = key.strip_prefix("Shift+").unwrap_or(key);
    (key.len() == 1).then(|| &shortcut[4..])
}

/// Is `k` the key press that the shortcut text names? The form is `[Ctrl+][Alt+][Shift+]key`, or `Leader+key`
/// for a key that only the paw may press (an app is given it as Ctrl with the Leader bit), the key being
/// one character, `F1`..`F12`, `Delete`, `Insert`, `Enter`, `Home`, `End`, `PgUp` or `PgDn`. The modifiers
/// must be exactly those. A character needs Ctrl or Alt: without one it is typed text, not a shortcut.
pub fn shortcut_matches(shortcut: &str, k: Key) -> bool {
    let (mut name, mut mods) = (shortcut, 0);
    if let Some(rest) = name.strip_prefix("Leader+") {
        if k.mods & MOD_LEADER == 0 {
            return false;
        }
        (name, mods) = (rest, MOD_CTRL);
    }
    for (prefix, bit) in [("Ctrl+", MOD_CTRL), ("Alt+", MOD_ALT), ("Shift+", MOD_SHIFT)] {
        if let Some(rest) = name.strip_prefix(prefix) {
            name = rest;
            mods |= bit;
        }
    }
    if k.mods & (MOD_CTRL | MOD_ALT | MOD_SHIFT) != mods {
        return false;
    }
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return mods & (MOD_CTRL | MOD_ALT) != 0 && k.code == c.to_ascii_lowercase() as u32;
    }
    let code = match name {
        "Delete" => key::DELETE,
        "Insert" => key::INSERT,
        "Enter" => key::ENTER,
        "Home" => key::HOME,
        "End" => key::END,
        "PgUp" => key::PGUP,
        "PgDn" => key::PGDN,
        _ => match name.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
            Some(n @ 1..=12) => key::F1 + n - 1,
            _ => return false,
        },
    };
    k.code == code
}

/// Width and height of one cell of a popup menu's row of pictures.
pub const PICTURE_CELL: i32 = 28;

/// The cell of a row of `len` pictures at (`dx`, `dy`), counted from the row's top left corner.
pub fn row_cell(dx: i32, dy: i32, len: usize) -> Option<usize> {
    if dx < 0 || !(0..PICTURE_CELL).contains(&dy) {
        return None;
    }
    Some((dx / PICTURE_CELL) as usize).filter(|&i| i < len)
}

/// What a key does where the row of pictures is concerned.
#[derive(Debug, PartialEq)]
pub enum RowStep {
    /// The keyboard is on this picture now.
    Picture(usize),
    FirstItem,
    LastItem,
    Choose(usize),
}

/// The keys of a popup menu with a row of `len` pictures over `items` rows that can be chosen. `row` is the
/// picture the keyboard is on, `item` the chosen row otherwise. `None`: the items handle the key as usual.
/// Up and Down go round through the row.
pub fn row_key(code: u32, row: Option<usize>, item: Option<usize>, len: usize, items: usize) -> Option<RowStep> {
    if len == 0 {
        return None;
    }
    Some(match (row, code) {
        (Some(i), key::LEFT) => RowStep::Picture((i + len - 1) % len),
        (Some(i), key::RIGHT) => RowStep::Picture((i + 1) % len),
        (Some(i), key::ENTER) => RowStep::Choose(i),
        (Some(_), key::DOWN) if items > 0 => RowStep::FirstItem,
        (Some(_), key::UP) if items > 0 => RowStep::LastItem,
        (None, key::UP) if item == Some(0) => RowStep::Picture(0),
        (None, key::DOWN) if item.is_some_and(|i| i + 1 == items) => RowStep::Picture(0),
        (None, key::DOWN | key::RIGHT) if item.is_none() => RowStep::Picture(0),
        (None, key::LEFT) if item.is_none() => RowStep::Picture(len - 1),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_is_in_one_cell_of_the_picture_row() {
        assert_eq!(row_cell(0, 0, 6), Some(0));
        assert_eq!(row_cell(PICTURE_CELL, 27, 6), Some(1));
        assert_eq!(row_cell(6 * PICTURE_CELL - 1, 0, 6), Some(5));
        assert_eq!(row_cell(6 * PICTURE_CELL, 0, 6), None);
        assert_eq!(row_cell(-1, 0, 6), None);
        assert_eq!(row_cell(0, PICTURE_CELL, 6), None);
    }

    #[test]
    fn the_keys_move_in_and_around_the_picture_row() {
        use RowStep::*;
        assert_eq!(row_key(key::RIGHT, Some(5), None, 6, 3), Some(Picture(0)));
        assert_eq!(row_key(key::LEFT, Some(0), None, 6, 3), Some(Picture(5)));
        assert_eq!(row_key(key::DOWN, Some(2), None, 6, 3), Some(FirstItem));
        assert_eq!(row_key(key::UP, Some(2), None, 6, 3), Some(LastItem));
        assert_eq!(row_key(key::ENTER, Some(2), None, 6, 3), Some(Choose(2)));
        assert_eq!(row_key(key::UP, None, Some(0), 6, 3), Some(Picture(0)));
        assert_eq!(row_key(key::DOWN, None, Some(2), 6, 3), Some(Picture(0)));
        assert_eq!(row_key(key::DOWN, None, None, 6, 3), Some(Picture(0)));
        assert_eq!(row_key(key::DOWN, None, Some(0), 6, 3), None);
        assert_eq!(row_key(key::ENTER, None, Some(0), 6, 3), None);
        assert_eq!(row_key(key::DOWN, None, None, 0, 3), None);
    }

    fn press(code: u32, mods: u8) -> Key {
        Key { code, mods }
    }

    #[test]
    fn shortcuts_need_exactly_their_modifiers() {
        let s = press('s' as u32, MOD_CTRL);
        assert!(shortcut_matches("Ctrl+S", s));
        assert!(!shortcut_matches("Ctrl+Shift+S", s));
        assert!(!shortcut_matches("Ctrl+S", press('s' as u32, MOD_CTRL | MOD_SHIFT)));
        assert!(shortcut_matches("Ctrl+Shift+S", press('s' as u32, MOD_CTRL | MOD_SHIFT)));
        assert!(shortcut_matches("Ctrl++", press('+' as u32, MOD_CTRL)));
    }

    #[test]
    fn a_leader_key_needs_the_paw() {
        assert!(shortcut_matches("Leader+W", press('w' as u32, MOD_CTRL | MOD_LEADER)));
        assert!(!shortcut_matches("Leader+W", press('w' as u32, MOD_CTRL)));
        assert!(!shortcut_matches("Leader+W", press('w' as u32, MOD_CTRL | MOD_SHIFT | MOD_LEADER)));
    }

    #[test]
    fn leader_shortcuts_are_drawn_with_the_paw() {
        assert_eq!(leader_text("Ctrl+C"), Some("+C"));
        assert_eq!(leader_text("Ctrl+Shift+N"), Some("+Shift+N"));
        assert_eq!(leader_text("Leader+L"), Some("+L"));
        assert_eq!(leader_text("Ctrl+PgDn"), None);
        assert_eq!(leader_text("Alt+Home"), None);
        assert_eq!(leader_text("F2"), None);
    }

    #[test]
    fn named_keys() {
        assert!(shortcut_matches("Delete", press(key::DELETE, 0)));
        assert!(shortcut_matches("F2", press(key::F1 + 1, 0)));
        assert!(shortcut_matches("Alt+Enter", press(key::ENTER, MOD_ALT)));
        assert!(!shortcut_matches("F13", press(key::F1 + 12, 0)));
        assert!(!shortcut_matches("", press(key::F1, 0)));
        assert!(!shortcut_matches("s", press('s' as u32, 0)));
    }

    #[test]
    fn paste_is_declared_as_the_paste_item() {
        let edit = Menu::new("Edit").item("Paste", "Ctrl+V").item_hint("Paste", "").item("Paste row", "");
        let (spec, _) = describe("App", &[edit]);
        assert_eq!(spec, "@App\nEdit\n\tPaste\tCtrl+V\tp\n\tPaste\t\tp\n\tPaste row\n");
    }

    #[test]
    fn description_and_entries_line_up() {
        let file = Menu::new("File").item("Save", "Ctrl+S").sep().item("Print", "Ctrl+P").enabled(false);
        let view = Menu::new("View").check("Sizes", "", true).check("Dates", "", false).item_hint("Copy", "Ctrl+C");
        let (spec, entries) = describe("App", &[file, view]);
        assert_eq!(spec, "@App\nFile\n\tSave\tCtrl+S\n\t-\n\t!Print\tCtrl+P\nView\n\tSizes\t\tc\n\tDates\t\tu\n\tCopy\tCtrl+C\n");
        assert_eq!(entries.len(), 6);
        assert_eq!((entries[0].path.as_str(), entries[0].shortcut.as_str()), ("File/Save", "Ctrl+S"));
        assert!(entries[1].path.is_empty() && entries[2].path.is_empty() && entries[2].shortcut.is_empty());
        assert_eq!((entries[5].path.as_str(), entries[5].shortcut.as_str()), ("View/Copy", ""));
    }
}
