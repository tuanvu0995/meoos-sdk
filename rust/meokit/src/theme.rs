//! The look of every c3ui app: colors, the spacing scale and control sizes, under the names widgets and
//! apps use. This is the only theme module widgets and apps import.
//!
//! Nothing is defined here: every value is an alias of a design token in `theme_tokens.rs`, which
//! `tools/gentheme.py` generates from `include/uitheme.h` (`UI_DS_*`). What the tokens mean, and how each
//! widget uses them, is in docs/design-system.md. To change the look, change the header, run the tool and
//! update that document; do not write a color or a size here or in a widget.
//!
//! Colors that depend on the system settings (dark mode, accent) are functions, because they can change
//! while an app runs; `Ui` calls `refresh()` at the start of every frame.

use crate::gfx::Color;
use crate::theme_tokens as t;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

// ---- spacing scale (design-system.md section 5): the only paddings, margins and gaps ----
pub const SP0: i32 = t::DS_SP0;
pub const SP1: i32 = t::DS_SP1;
pub const SP2: i32 = t::DS_SP2;
pub const SP3: i32 = t::DS_SP3;
pub const SP4: i32 = t::DS_SP4;
pub const SP5: i32 = t::DS_SP5;
pub const SP6: i32 = t::DS_SP6;
pub const SP7: i32 = t::DS_SP7;

/// Advance of one character of the body face and of the small face: give widths in cells where text
/// decides them (a column of 10 characters is `10 * CELL_W` wide).
pub const CELL_W: i32 = t::DS_CELL_W;
pub const SMALL_CELL_W: i32 = t::DS_SMALL_CELL_W;
/// The face of window titles: SemiBold in the small cell.
pub const FONT_BAR: crate::gfx::Font = t::FONT_BAR;

// ---- borders and radii ----
/// Every outline and separator.
pub const BORDER: i32 = t::DS_BORDER;
/// Width of the keyboard focus ring, drawn inside the widget.
pub const FOCUS_RING: i32 = t::DS_FOCUS_RING;
/// Corner radius of controls (buttons, fields, segmented controls, swatches). Everything else is square.
pub const RADIUS: i32 = t::DS_RADIUS;
pub const CHECK_RADIUS: i32 = t::DS_CHECK_RADIUS;
pub const RADIUS_NONE: i32 = t::DS_RADIUS_NONE;
/// Corner radius of a window and of a dialog sheet.
pub const WIN_RADIUS: i32 = t::DS_WIN_RADIUS;

// ---- layout ----
/// Padding of window content that is not edge to edge: horizontal and vertical.
pub const PAD_X: i32 = t::DS_WIN_PAD_X;
pub const PAD_Y: i32 = t::DS_WIN_PAD_Y;
/// Gap between two controls side by side (a toolbar, a row of buttons).
pub const ROW_GAP: i32 = t::DS_CTRL_GAP;
/// Gap between stacked controls and between panels.
pub const GAP: i32 = t::DS_PANEL_GAP;
/// Caret of a text field, and of the text editor.
pub const CARET_W: i32 = t::DS_CARET_W;
pub const EDITOR_CARET_W: i32 = t::DS_EDITOR_CARET_W;
/// Sidebar of Files.
pub const FILES_SIDEBAR_W: i32 = t::DS_FILES_SIDEBAR_W;
/// Gap between the parts of one control (an icon and its text).
pub const PART_GAP: i32 = t::DS_SP2;
/// Gap between a control and its label.
pub const LABEL_GAP: i32 = t::DS_SP4;

// ---- heights (design-system.md section 6) ----
/// Push button, icon button, text field, segmented control.
pub const CTRL_H: i32 = t::DS_CTRL_H;
/// List row, sidebar row, label and control row.
pub const ROW_H: i32 = t::DS_ROW_H;
/// Table row and table header.
pub const TABLE_ROW_H: i32 = t::DS_TABLE_ROW_H;
pub const HEAD_H: i32 = t::DS_TABLE_ROW_H;
/// A table row that holds a button.
pub const ACTION_ROW_H: i32 = t::DS_ACTION_ROW_H;
/// Table row inside a panel; sidebar heading.
pub const DENSE_ROW_H: i32 = t::DS_DENSE_ROW_H;
/// Strips. Each has a 1 px line outside its height: under the toolbar and the tab strip, above the
/// status bar. `STATUS_BAR_H` is what a window reserves at its bottom for the status bar with its line.
pub const STATUS_H: i32 = t::DS_STATUS_H;
pub const CAPTURE_H: i32 = t::DS_CAPTURE_H;
pub const SHUTTER: i32 = t::DS_SHUTTER;
pub const STATUS_BAR_H: i32 = t::DS_STATUS_H + t::DS_BORDER;
pub const TOOLBAR_H: i32 = t::DS_TOOLBAR_H;
pub const TAB_H: i32 = t::DS_TAB_H;
pub const MENU_ROW_H: i32 = t::DS_MENU_ROW_H;
pub const METER_H: i32 = t::DS_METER_H;
pub const TAG_H: i32 = t::DS_TAG_H;
pub const BADGE_H: i32 = t::DS_BADGE_H;

// ---- paddings and sizes of components ----
/// Horizontal padding inside a push button and inside a tool button.
pub const BTN_PAD: i32 = t::DS_BTN_PAD;
pub const TOOL_PAD: i32 = t::DS_BTN_PAD;
/// Horizontal padding inside a text field, a list row and a table cell.
pub const CELL_PAD: i32 = t::DS_ROW_PAD;
pub const TOOLBAR_PAD_X: i32 = t::DS_TOOLBAR_PAD_X;
pub const TAB_PAD: i32 = t::DS_TAB_PAD;
pub const TAB_MARK: i32 = t::DS_TAB_MARK;
pub const MENU_PAD_Y: i32 = t::DS_MENU_PAD_Y;
pub const MENU_W: i32 = t::DS_MENU_W;
/// Room of a menu item's check mark, and the opacity (of 255) of a faded row (design-system.md, "Menu" and
/// "Hidden files").
pub const CHECK_SLOT: i32 = 10;
pub const FADED_ALPHA: u32 = 140;
pub const DIALOG_W: i32 = t::DS_DIALOG_W;
pub const DIALOG_PAD: i32 = t::DS_DIALOG_PAD;
pub const FORM_W: i32 = 360; // a dialog with fields
pub const FORM_BAR_H: i32 = 26; // its title bar with the frame above and the line below
pub const FORM_FOOT: i32 = 5; // the least space between the last row and the buttons
pub const FORM_DOT: i32 = 10; // the title bar's three dots, as on a window
pub const FORM_DOT_X: i32 = 9;
pub const FORM_DOT_STEP: i32 = 16;
/// The close and minimize dots of a window, for a sheet that draws a title bar of its own.
pub const WIN_CLOSE: u32 = t::DS_TB_CLOSE;
pub const WIN_MIN: u32 = t::DS_TB_MIN;
pub const PANEL_PAD_X: i32 = t::DS_PANEL_PAD_X;
pub const PANEL_PAD_TOP: i32 = t::DS_PANEL_PAD_TOP;
pub const PANEL_PAD_BOTTOM: i32 = t::DS_PANEL_PAD_BOTTOM;
pub const PANEL_GAP: i32 = t::DS_PANEL_GAP;
/// Width of the controls of label and control rows.
pub const FIELD_W: i32 = t::DS_FIELD_W;
pub const SEARCH_W: i32 = t::DS_SEARCH_W;
pub const SIDEBAR_W: i32 = t::DS_SIDEBAR_W;
pub const ICON_BTN_W: i32 = t::DS_ICON_BTN_W;
/// Scroll bar: track and thumb width.
pub const SCROLL_W: i32 = t::DS_SCROLL_W;
pub const SCROLL_THUMB: i32 = t::DS_SCROLL_THUMB;
/// Line glyphs (12 px grid), the colored tile of a row and the glyph on it.
pub const ICON: i32 = t::DS_ICON;
pub const ICON_TILE: i32 = t::DS_ICON_TILE;
pub const ICON_GLYPH: i32 = t::DS_ICON_GLYPH;
/// App icon sizes: lists and menus, grids.
pub const APP_ICON_S: i32 = t::DS_APP_ICON_S;
pub const APP_ICON_M: i32 = t::DS_APP_ICON_M;
pub const APPS_CELL: i32 = t::DS_APPS_CELL;
pub const CHECK: i32 = t::DS_CHECK;
pub const RADIO_DOT: i32 = t::DS_RADIO_DOT;
pub const SWITCH_W: i32 = t::DS_SWITCH_W;
pub const SWITCH_H: i32 = t::DS_SWITCH_H;
pub const SWITCH_KNOB: i32 = t::DS_SWITCH_KNOB;
/// A switch pinned under a list (`Ui::footer_switch`): its height with the line above it, and its side padding.
pub const FOOTER_SWITCH_H: i32 = 24;
pub const FOOTER_PAD: i32 = 8;
pub const SWATCH: i32 = t::DS_SWATCH;
pub const SLIDER_TRACK: i32 = t::DS_SLIDER_TRACK;
pub const SLIDER_KNOB: i32 = t::DS_SLIDER_KNOB;
pub const STATUS_DOT: i32 = t::DS_STATUS_DOT;
/// Line-number gutter of the text editor.
pub const GUTTER_W: i32 = t::DS_GUTTER_W;

// ---- settings: dark mode and accent ----
static DARK_ON: AtomicBool = AtomicBool::new(false);
static ACCENT: AtomicU32 = AtomicU32::new(t::DS_PINK);
static SEEN: AtomicU32 = AtomicU32::new(0);
static KEPT: AtomicBool = AtomicBool::new(false);

/// Take the settings as they are now and never read them again: for a process that restricts itself
/// (`sandbox::restrict_player`), which may not read settings afterwards and would fall back to the defaults.
pub fn keep() {
    refresh();
    KEPT.store(true, Ordering::Relaxed);
}

/// Re-read dark mode (`ui.dark`) and the accent color (`ui.accent`) if a setting changed.
pub fn refresh() {
    if KEPT.load(Ordering::Relaxed) {
        return;
    }
    let v = crate::settings::version();
    if SEEN.swap(v, Ordering::Relaxed) != v {
        DARK_ON.store(crate::settings::get_bool("ui.dark", false), Ordering::Relaxed);
        ACCENT.store(0xFF00_0000 | crate::settings::accent_rgb(), Ordering::Relaxed);
    }
}
pub fn is_dark() -> bool {
    DARK_ON.load(Ordering::Relaxed)
}
fn pick(dark: Color, light: Color) -> Color {
    if is_dark() {
        dark
    } else {
        light
    }
}

// ---- colors (design-system.md section 3) ----
/// Window body, lists, tables, editors, text fields, the active tab (`BG`).
/// The colour of the desktop without a picture.
pub fn desktop() -> Color { pick(t::DS_DARK_DESKTOP, t::DS_LIGHT_DESKTOP) }
pub fn bg() -> Color { pick(t::DS_DARK_BG, t::DS_LIGHT_BG) }
/// Content surfaces. The design gives them the window body color, so this is `bg()`; it stays as a name
/// for "what holds content" so that widgets say what they mean.
pub fn surface() -> Color { bg() }
/// A camera's flash: the same in both themes.
pub fn flash() -> Color { t::DS_FLASH }
/// The bars around a picture that does not fill its area: the same in both themes.
pub fn picture_bg() -> Color { t::DS_PICTURE_BG }
/// Toolbar, sidebar, status bar, inactive tab, tracks (`SURFACE`).
pub fn bar_bg() -> Color { pick(t::DS_DARK_SURFACE, t::DS_LIGHT_SURFACE) }
/// Fill of a normal button and of a closed dropdown (`SURFACE`).
pub fn ctrl() -> Color { bar_bg() }
/// Menus and popups (`BAR_BG`).
pub fn menu_bg() -> Color { pick(t::DS_DARK_BAR_BG, t::DS_LIGHT_BAR_BG) }
/// Borders and separators; a pressed control; a selection that is not active (`LINE`).
pub fn line() -> Color { pick(t::DS_DARK_LINE, t::DS_LIGHT_LINE) }
/// Text and icons (`TEXT`).
pub fn fg() -> Color { pick(t::DS_DARK_TEXT, t::DS_LIGHT_TEXT) }
/// Secondary text, table headers, shortcuts, status bar, placeholders (`DIM`).
pub fn text2() -> Color { pick(t::DS_DARK_DIM, t::DS_LIGHT_DIM) }
/// Disabled text and icons (`DISABLED`).
pub fn disabled_fg() -> Color { pick(t::DS_DARK_DISABLED, t::DS_LIGHT_DISABLED) }
/// The default (accent) button while it is disabled: fill and border, and its label.
pub fn default_disabled() -> Color { pick(t::DS_DARK_DEFAULT_DISABLED, t::DS_LIGHT_DEFAULT_DISABLED) }
pub fn on_default_disabled() -> Color { pick(t::DS_DARK_ON_DEFAULT_DISABLED, t::DS_LIGHT_ON_DEFAULT_DISABLED) }
/// A row or control under the pointer; the current line of an editor (`HOVER`).
pub fn hover_bg() -> Color { pick(t::DS_DARK_HOVER, t::DS_LIGHT_HOVER) }

/// The accent (setting `ui.accent`; the design's accent is pink): selection, default button, chosen
/// segment. Always a fill, with `on_accent()` content.
pub fn accent() -> Color { ACCENT.load(Ordering::Relaxed) }
/// The default button under the pointer and pressed. The design defines these shades for pink only; with
/// another accent the fill does not change.
pub fn accent_hover() -> Color {
    if accent() == t::DS_PINK { pick(t::DS_DARK_DEFAULT_HOVER, t::DS_LIGHT_DEFAULT_HOVER) } else { accent() }
}
pub fn accent_down() -> Color {
    if accent() == t::DS_PINK { pick(t::DS_DARK_DEFAULT_PRESSED, t::DS_LIGHT_DEFAULT_PRESSED) } else { accent() }
}
/// Text and icons on a filled accent (`ON_ACCENT`).
pub fn on_accent() -> Color { pick(t::DS_DARK_ON_ACCENT, t::DS_LIGHT_ON_ACCENT) }
/// Selected text and selected rows: a solid accent fill; write on it with `on_accent()`.
pub fn select() -> Color { accent() }
/// Thin accent lines: the focus ring, the mark of the active tab, the border of a focused field and of a
/// sheet. They follow the accent; in the light theme they take its text variant, which stays readable.
pub fn accent_line() -> Color {
    let a = accent();
    if a == t::DS_PINK {
        text_pink()
    } else if a == t::DS_TEAL {
        text_teal()
    } else if a == t::DS_YELLOW {
        text_yellow()
    } else if a == t::DS_RED {
        text_red()
    } else if a == t::DS_GREEN {
        text_green()
    } else if a == t::DS_BLUE {
        text_blue()
    } else {
        a
    }
}
/// The keyboard focus ring (`on_accent_bg`: drawn on an accent-filled widget).
pub fn focus_ring(on_accent_bg: bool) -> Color { if on_accent_bg { on_accent() } else { accent_line() } }

/// Fill of a danger button, and its label (`DANGER`, `ON_DANGER`).
pub fn danger() -> Color { pick(t::DS_DARK_DANGER, t::DS_LIGHT_DANGER) }
pub fn on_danger() -> Color { pick(t::DS_DARK_ON_DANGER, t::DS_LIGHT_ON_DANGER) }
/// A danger button under the pointer, pressed, and disabled with its label.
pub fn danger_hover() -> Color { pick(t::DS_DARK_DANGER_HOVER, t::DS_LIGHT_DANGER_HOVER) }
pub fn danger_down() -> Color { pick(t::DS_DARK_DANGER_PRESSED, t::DS_LIGHT_DANGER_PRESSED) }
pub fn danger_disabled() -> Color { pick(t::DS_DARK_DANGER_DISABLED, t::DS_LIGHT_DANGER_DISABLED) }
pub fn on_danger_disabled() -> Color { pick(t::DS_DARK_ON_DANGER_DISABLED, t::DS_LIGHT_ON_DANGER_DISABLED) }
/// A disabled normal button: fill, border and label.
pub fn ctrl_disabled() -> Color { pick(t::DS_DARK_BUTTON_DISABLED, t::DS_LIGHT_BUTTON_DISABLED) }
pub fn ctrl_disabled_line() -> Color { pick(t::DS_DARK_BUTTON_DISABLED_LINE, t::DS_LIGHT_BUTTON_DISABLED_LINE) }
pub fn on_ctrl_disabled() -> Color { pick(t::DS_DARK_ON_BUTTON_DISABLED, t::DS_LIGHT_ON_BUTTON_DISABLED) }

// Accent fills, the same in both themes; content on them is `on_accent()`. Meaning is fixed: red is error
// or danger (a mark, never with text), yellow warning or waiting, green success, teal information.
pub fn pink() -> Color { t::DS_PINK }
pub fn teal() -> Color { t::DS_TEAL }
pub fn yellow() -> Color { t::DS_YELLOW }
pub fn red() -> Color { t::DS_RED }
pub fn green() -> Color { t::DS_GREEN }
pub fn blue() -> Color { t::DS_BLUE }
/// The data-series colors, in the order the design gives them.
pub fn series(i: usize) -> Color { [teal(), yellow(), pink(), green(), blue()][i % 5] }

// The same colors for text and thin lines on a background (`TEXT_*`).
pub fn text_pink() -> Color { pick(t::DS_DARK_TEXT_PINK, t::DS_LIGHT_TEXT_PINK) }
pub fn text_teal() -> Color { pick(t::DS_DARK_TEXT_TEAL, t::DS_LIGHT_TEXT_TEAL) }
pub fn text_yellow() -> Color { pick(t::DS_DARK_TEXT_YELLOW, t::DS_LIGHT_TEXT_YELLOW) }
pub fn text_red() -> Color { pick(t::DS_DARK_TEXT_RED, t::DS_LIGHT_TEXT_RED) }
pub fn text_green() -> Color { pick(t::DS_DARK_TEXT_GREEN, t::DS_LIGHT_TEXT_GREEN) }
pub fn text_blue() -> Color { pick(t::DS_DARK_TEXT_BLUE, t::DS_LIGHT_TEXT_BLUE) }

/// The two colors of an app icon's glyph, the same in both themes.
pub fn icon_dark() -> Color { t::DS_APP_ICON_DARK }
pub fn icon_light() -> Color { t::DS_APP_ICON_LIGHT }

/// The top of a window frame with a title bar: what the display server draws over the content.
pub const TITLE_H: i32 = t::TITLE_H;
