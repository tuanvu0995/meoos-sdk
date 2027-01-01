/* uitheme.h - the flat system style in one place: geometry, and the light and dark palettes used by the top
 * bar, popups and window frames. Used by the display server (soc/qemu-virt/compositor.c); the Rust toolkit
 * mirrors the same palette in rust/meokit/src/ui.rs (module `theme`).
 * Colors are 0xAARRGGBB. Sizes are pixels. The theme follows the setting `ui.dark` (System Settings). */
#pragma once

/* ---- geometry ---- */
#define UI_BAR_H        24      /* top bar height; cells and blocks fill it, with no margin, radius or border */
#define UI_BAR_CELL     UI_BAR_H /* width of an icon cell: logo, running app, bell, power (square) */
#define UI_BLOCK_PAD     8      /* left and right padding inside a status block */
#define UI_BLOCK_ICON_GAP 6     /* between a block's icon and its text */
#define UI_BLOCK_GAP     2      /* between status blocks; icon cells touch each other */
#define UI_BTN_H        20      /* small button in a panel (notification panel: Clear all) */
#define UI_BAR_EDGE      3      /* distance of a panel from the bar and from the screen edge */
#define UI_CHIP_RADIUS   4      /* corner radius of small buttons */
#define UI_GLYPH        12      /* icon size inside cells and blocks (logo 14) */
#define UI_TITLE_H      26      /* top of a window frame: the border, the 24 px title bar (UI_DS_TITLE_H) and the line under it */
#define UI_TB_DOT       10      /* window button (close, minimize, maximize) diameter */
#define UI_TB_X          9      /* x of the first button's left edge: the border and UI_DS_TB_X */
#define UI_TB_STEP      16      /* distance between button left edges */
#define UI_MENU_H       22      /* in-window menu strip */
#define UI_WIN_RADIUS    8      /* windows and dialogs */
#define UI_POPUP_RADIUS  0      /* menus, panels and toasts are square */
#define UI_ITEM_H       22      /* popup item */
#define UI_SEP_H         7
#define UI_PAD           6      /* inner padding of compact panels (notification toast and history) */
#define UI_NOTIFY_W     320     /* notification toast and history panel width */
/* fonts (gfx.h, all fixed-width): title and block text GFX_SMALL (7 px per character), menu and popup text
 * GFX_BODY (8 px per character). UI_FONT_BAR below is the heavier face of the bar and the titles. */

/* ---- dark palette: muted blue-grey with soft pastel colors (docs/design-system.md, section 3) ---- */
#define UI_DARK_BG        0xFF2B303Bu   /* window body, title bar */
#define UI_DARK_BG_ALT    0xFF343B48u   /* top bar, menu strip */
#define UI_DARK_SURFACE   0xFF2B303Bu   /* inputs, lists, popups */
#define UI_DARK_HIGHLIGHT 0xFF3B4252u   /* hover, inactive chips */
#define UI_DARK_LINE      0xFF4C566Au   /* borders, separators, inactive window buttons */
#define UI_DARK_TEXT      0xFFC0C5CEu
#define UI_DARK_TEXT2     0xFFA7ADBAu   /* secondary text, window title */
#define UI_DARK_COMMENT   0xFF65737Eu   /* disabled text, unfocused title */
#define UI_DARK_BLUE      0xFF81A1C1u
#define UI_DARK_CYAN      0xFF8FBCBBu
#define UI_DARK_GREEN     0xFFA3BE8Cu
#define UI_DARK_YELLOW    0xFFEBCB8Bu
#define UI_DARK_RED       0xFFBF616Au
#define UI_DARK_MAGENTA   0xFFC98FB0u
#define UI_DARK_ORANGE    0xFFEBCB8Bu
#define UI_DARK_TEAL      0xFF8FBCBBu
#define UI_DARK_ON_COLOR  0xFF2B303Bu   /* text on a pastel block or accent */
/* top bar: dark slate with flat pastel blocks (Nord style) */
#define UI_DARK_BAR_BG     0xFF2B303Bu
#define UI_DARK_BAR_TEXT   0xFFC0C5CEu  /* icons, and text of blocks without a fill */
#define UI_DARK_BAR_DIM    0xFF65737Eu  /* icon of a minimized window */
#define UI_DARK_BAR_HOVER  0xFF3B4252u  /* icon cell under the pointer */
#define UI_DARK_BAR_ACTIVE 0xFFC98FB0u  /* cell of the focused window or of an open menu, unread bell */
#define UI_DARK_BAR_TEAL   0xFF8FBCBBu  /* CPU block */
#define UI_DARK_BAR_YELLOW 0xFFEBCB8Bu  /* memory block */
#define UI_DARK_BAR_RED    0xFFBF616Au  /* power cell */
#define UI_DARK_BAR_ON     0xFF2B303Bu  /* icon and text on a filled cell or block */

/* ---- light palette: warm, slightly yellow backgrounds; the same pastel fills with dark text on them ---- */
#define UI_LIGHT_BG        0xFFF2EFE6u
#define UI_LIGHT_BG_ALT    0xFFE8E4D8u
#define UI_LIGHT_SURFACE   0xFFEBE7DBu
#define UI_LIGHT_HIGHLIGHT 0xFFDCD6C6u
#define UI_LIGHT_LINE      0xFFC2BBA8u
#define UI_LIGHT_TEXT      0xFF3B4252u
#define UI_LIGHT_TEXT2     0xFF505A6Bu
#define UI_LIGHT_COMMENT   0xFF9AA5B8u
#define UI_LIGHT_BLUE      0xFF81A1C1u
#define UI_LIGHT_CYAN      0xFF8FBCBBu
#define UI_LIGHT_GREEN     0xFFA3BE8Cu
#define UI_LIGHT_YELLOW    0xFFEBCB8Bu
#define UI_LIGHT_RED       0xFFBF616Au
#define UI_LIGHT_MAGENTA   0xFFC98FB0u
#define UI_LIGHT_ORANGE    0xFFEBCB8Bu
#define UI_LIGHT_TEAL      0xFF8FBCBBu
#define UI_LIGHT_ON_COLOR  0xFF2E3440u
/* top bar: the same pastel blocks on a light strip */
#define UI_LIGHT_BAR_BG     0xFFEBE7DBu
#define UI_LIGHT_BAR_TEXT   0xFF3B4252u
#define UI_LIGHT_BAR_DIM    0xFF9AA5B8u
#define UI_LIGHT_BAR_HOVER  0xFFDCD6C6u
#define UI_LIGHT_BAR_ACTIVE 0xFFC98FB0u
#define UI_LIGHT_BAR_TEAL   0xFF8FBCBBu
#define UI_LIGHT_BAR_YELLOW 0xFFEBCB8Bu
#define UI_LIGHT_BAR_RED    0xFFBF616Au
#define UI_LIGHT_BAR_ON     0xFF2E3440u


/* ---- top bar ----
 * Left: icon cells (logo, then running apps). Right: bell cell, CPU block (teal), memory block (yellow),
 * network and clock blocks (no fill, UI_*_BAR_TEXT on the bar), power cell (red). Filled cells and blocks use
 * UI_*_BAR_ON for their icon and text in both themes.
 * Window buttons: close = pink, minimize = blue, maximize = teal (UI_DS_TB_CLOSE, _MIN, _MAX). */

/* ---- login and lock screen (gui/session.c); colors come from the palettes above ---- */
#define UI_LOGIN_CARD_W    248
#define UI_LOGIN_PAD        12
#define UI_LOGIN_FIELD_H    26
#define UI_LOGIN_AVATAR     44
#define UI_LOGIN_BTN_W      24      /* go button in the field, and the two buttons that pick the account */
#define UI_LOGIN_VEIL     0xC8u         /* opacity of the BG_ALT veil over the desktop color */

/* ==== design system tokens (docs/design-system.md) ====
 * The look that every part of the interface shares (approved 2026-12-24). The values above already carry
 * these colors under their older names; code moves to the UI_DS_ names area by area. The Rust
 * toolkit gets every value of this file from rust/meokit/src/theme_tokens.rs, which tools/gentheme.py
 * generates (run it after each change here; `tools/gentheme.py --check` verifies it). The generator reads
 * plain `#define UI_NAME value` lines only. */

/* ---- type: one fixed-width family (JetBrains Mono); a face is a cell of advance x line height ---- */
#define UI_DS_CELL_W        8   /* body and bold: advance */
#define UI_DS_LINE_H       20   /* body and bold: line height */
#define UI_DS_SMALL_CELL_W  7   /* small: advance */
#define UI_DS_SMALL_LINE_H 18   /* small: line height */
#define UI_DS_LARGE_CELL_W 16   /* large: advance */
#define UI_DS_LARGE_LINE_H 38   /* large: line height */
#define UI_FONT_BAR GFX_SEMIBOLD /* top bar, window titles, dock: SemiBold in the small cell */

/* ---- spacing scale: every margin, padding and gap is one of these ---- */
#define UI_DS_SP0           0
#define UI_DS_SP1           2
#define UI_DS_SP2           4   /* half a body cell */
#define UI_DS_SP3           6
#define UI_DS_SP4           8   /* one body cell */
#define UI_DS_SP5          12
#define UI_DS_SP6          16   /* two body cells */
#define UI_DS_SP7          24   /* three body cells */

/* ---- borders and radii ---- */
#define UI_DS_BORDER        1   /* every outline and separator */
#define UI_DS_FOCUS_RING    2   /* keyboard focus ring, drawn inside the widget bounds */
#define UI_DS_RADIUS        4   /* controls: buttons, fields, dropdowns, segmented controls, swatches, tags */
#define UI_DS_CHECK_RADIUS  3   /* check box */
#define UI_DS_WIN_RADIUS    8   /* windows and dialogs, all four corners; a maximized window too */
#define UI_DS_RADIUS_NONE   0   /* everything else: panels, menus, rows, bar cells, toasts */

/* ---- top bar ---- */
#define UI_DS_BAR_H        24   /* flat strip; cells and blocks fill its height */
#define UI_DS_BAR_CELL     24   /* square icon cell: logo, running app, bell, power */
#define UI_DS_BAR_LOGO     20   /* the logo in its cell: larger than the other icons, 2 px from each side */
#define UI_DS_BLOCK_PAD     8   /* left and right padding inside a status block */
#define UI_DS_BLOCK_GAP     2   /* between status blocks; icon cells touch each other */
#define UI_DS_BAR_MARK       2   /* height of the accent line at the bottom of the cell of a running app */
#define UI_DS_BAR_MARK_W     8   /* its width; it is centred in the cell */
#define UI_DS_BAR_DOT        6   /* unread dot on the bell cell */
#define UI_DS_PRIVACY_W    208   /* the popup of the privacy signs */
#define UI_DS_ICON          12   /* icon grid; strokes are 1.4 px */
#define UI_DS_START_W     208   /* start menu width; it hangs under the logo cell */
#define UI_DS_START_ROW_H   24   /* a row of the start menu: taller than a menu row, for its 16 px icon */
#define UI_DS_APPS_W      416   /* "All apps" view of the start menu: 4 columns */
#define UI_DS_APPS_CELL    64   /* height of one app in that grid: a 32 px icon and its name */
#define UI_DS_APPS_CELL_W  98   /* its width */
#define UI_DS_APPS_GAP      2   /* between two cells, both ways */
#define UI_DS_APPS_ICON    32
#define UI_DS_APPS_ICON_Y   5   /* from the top of the cell to the icon */
#define UI_DS_APPS_LABEL_Y 41   /* and to the line of the name: 4 under the icon */
#define UI_DS_QUICK_W     288   /* quick controls panel under the right end of the bar */
#define UI_DS_QUICK_PAD     8
#define UI_DS_QUICK_GAP     6
#define UI_DS_QUICK_TILE_H 36   /* toggle tile in the quick controls: two columns, radius UI_DS_RADIUS */
#define UI_DS_QUICK_LINE   16   /* line height of the two text lines in a tile */

/* ---- window frame ---- */
#define UI_DS_TITLE_H      24   /* title bar on the surface color with a 1 px bottom border */
#define UI_DS_TB_DOT       10   /* window button diameter */
#define UI_DS_TB_X          8   /* inset of the first button from the left edge */
#define UI_DS_TB_GAP        6   /* between window buttons */
#define UI_DS_DIALOG_PAD     8   /* content padding of a dialog window */
#define UI_DS_WIN_PAD_X     8   /* window content padding, left and right */
#define UI_DS_WIN_PAD_Y     6   /* window content padding, top and bottom */

/* ---- controls ---- */
#define UI_DS_CTRL_H       20   /* push button, text field, dropdown, segmented control */
#define UI_DS_BTN_PAD      10   /* left and right padding inside a control */
#define UI_DS_CTRL_GAP      4   /* between two controls side by side */
#define UI_DS_SWITCH_W     30   /* switch: a pill */
#define UI_DS_SWITCH_H     16
#define UI_DS_SWITCH_KNOB  14
#define UI_DS_CHECK        14   /* check box and radio button */
#define UI_DS_RADIO_DOT      6   /* dot inside a chosen radio button */
#define UI_DS_SLIDER_TRACK   4
#define UI_DS_SLIDER_KNOB   12
#define UI_DS_STEPPER_W     48   /* number field of a stepper; its two buttons are UI_DS_CTRL_H square */
#define UI_DS_FIELD_W      168   /* control column of a label and control row: 24 small cells */
#define UI_DS_STATUS_DOT     8
#define UI_DS_BADGE_H       16   /* count badge: a pill */
#define UI_DS_TAG_H         18   /* outlined tag */
#define UI_DS_SWATCH       16   /* accent color swatch */
#define UI_DS_SCROLL_W      8   /* scroll bar track */
#define UI_DS_SCROLL_THUMB   6   /* thumb width, rounded ends */
#define UI_DS_METER_H       8   /* meter and progress bar thickness */
#define UI_DS_TIP_H        20   /* tooltip */
#define UI_DS_DIALOG_W    320   /* dialog width: 40 body cells */
#define UI_DS_ICON_BTN_W   22   /* toolbar button that holds only an icon */
#define UI_DS_SEARCH_W    136   /* search field in a toolbar */
#define UI_DS_CARET_W       1   /* text caret in a field */
#define UI_DS_EDITOR_CARET_W 2  /* text caret in a text editor */
#define UI_DS_TERM_CARET_H 16   /* block caret of the Terminal: one body cell wide, centred in the line */
#define UI_DS_GUTTER_W     32   /* line-number gutter of a text editor: 4 body cells */

/* ---- rows ---- */
#define UI_DS_ROW_H        24   /* list row, sidebar row, label and value row */
#define UI_DS_TABLE_ROW_H  22   /* table row and table header */
#define UI_DS_DENSE_ROW_H  20   /* table row inside a panel (Task Manager), sidebar section heading */
#define UI_DS_ACTION_ROW_H 26   /* table row that holds a push button */
#define UI_DS_ROW_PAD       8   /* left and right padding of a row */
#define UI_DS_ICON_TILE    16   /* square colored tile in front of a row label */
#define UI_DS_ICON_GLYPH   10   /* glyph inside the tile */

/* ---- menus (popup, context, start menu) ---- */
#define UI_DS_MENU_ROW_H   22
#define UI_DS_MENU_PAD_Y    4   /* above the first and below the last item; margin of a separator */
#define UI_DS_MENU_W      184   /* default width; grows to fit the longest item */

/* ---- strips of an app window ---- */
#define UI_DS_TOOLBAR_H    28   /* a control with UI_DS_SP2 above and below; 1 px bottom border */
#define UI_DS_TOOLBAR_PAD_X 8
#define UI_DS_TAB_H        22   /* tab strip */
#define UI_DS_TAB_PAD       12   /* left and right padding of a tab */
#define UI_DS_SIDEBAR_W    208   /* sidebar of System Settings; same as the start menu */
#define UI_DS_FILES_SIDEBAR_W 152 /* sidebar of Files, its divider not included */
#define UI_DS_KEYAPP_SIDEBAR_W 128 /* category sidebar of KeyApp */
#define UI_DS_KEYAPP_LIST_W 232 /* item list of KeyApp, its right border included */
#define UI_DS_SETTINGS_W   720   /* smallest System Settings window */
#define UI_DS_SETTINGS_H   480
#define UI_DS_TASKMGR_W    500   /* Task Manager window */
#define UI_DS_TASKMGR_H    480
#define UI_DS_TASKMGR_METER_LABEL_W 40 /* label column of its meters */
#define UI_DS_TASKMGR_PID_W  48  /* fixed columns of its process table; the name takes the rest */
#define UI_DS_TASKMGR_CPU_W  64
#define UI_DS_TASKMGR_MEM_W  72
#define UI_DS_TASKMGR_GRAPH_H 40 /* a history graph in a panel (View > Show Details) */
#define UI_DS_TAB_MARK      2   /* accent line on top of the active tab */
#define UI_DS_STATUS_H     20   /* status bar; 1 px top border */
#define UI_DS_CAPTURE_H    44   /* capture strip of Camera; 1 px top border */
#define UI_DS_PICTURE_BG   0xFF000000u /* around a camera's picture, as around a video, in both themes */
#define UI_DS_SHUTTER      32   /* its round shutter button */
#define UI_DS_FLASH        0xFFFFFFFFu /* the preview at the moment a photo is taken, in both themes */

/* ---- panels (outlined box with its title set into the top border) ---- */
#define UI_DS_PANEL_PAD_X       8
#define UI_DS_PANEL_PAD_TOP     2
#define UI_DS_PANEL_PAD_BOTTOM  6
#define UI_DS_PANEL_GAP         6   /* between panels stacked in a column */

/* ---- app icons: a rounded tile in one accent with a two-color glyph, the same in both themes ---- */
#define UI_DS_APP_ICON_S   16   /* bar, menus, lists */
#define UI_DS_APP_ICON_M   32   /* "All apps" grid */
#define UI_DS_APP_ICON_L   64   /* About, install dialogs */
#define UI_DS_APP_ICON_DARK  0xFF2B303Bu
#define UI_DS_APP_ICON_LIGHT 0xFFF7F4ECu

/* ---- notifications ---- */
#define UI_DS_NOTIFY_W    280
#define UI_DS_NOTIFY_STRIP  4   /* accent strip on the left edge */
#define UI_DS_NOTIFY_EDGE   8   /* distance of a toast from the bar and from the screen edge */
#define UI_DS_NOTIFY_PANEL_W 288 /* notification panel; its right edge is the right edge of the bell cell */
#define UI_DS_NOTIFY_HEAD_H  32 /* its header */
#define UI_DS_NOTIFY_ROW_H   48 /* one entry in it */

/* ---- login and lock screen ---- */
#define UI_DS_LOGIN_BOX_W 264
#define UI_DS_LOGIN_PAD    12
#define UI_DS_LOGIN_AVATAR 48   /* square accent tile with the user's initial */

/* ---- colors ----
 * There are no derived shades (pressed, subtle, soft line, current line): pressed is LINE, the current line
 * of an editor is HOVER. Selection is a solid PINK fill with ON_ACCENT content. No color has alpha. */

/* ---- colors, dark theme ---- */
#define UI_DS_DARK_BG          0xFF2B303Bu  /* window body */
#define UI_DS_DARK_SURFACE     0xFF343B48u  /* title bar, sidebar, normal button, meter track */
#define UI_DS_DARK_LINE        0xFF4C566Au  /* borders and separators */
#define UI_DS_DARK_TEXT        0xFFC0C5CEu
#define UI_DS_DARK_DIM         0xFFA7ADBAu  /* secondary text, table headers, inactive window title */
#define UI_DS_DARK_DISABLED    0xFF65737Eu  /* disabled text and icons */
#define UI_DS_DARK_TERM_BRIGHT_BLACK 0xFF818C9Au  /* the Terminal's ANSI color 8: hints and suggestions of programs */
#define UI_DS_DARK_HOVER       0xFF3B4252u  /* row, cell or control under the pointer */
#define UI_DS_DARK_DESKTOP     0xFF20242Cu  /* desktop background */
#define UI_DS_DARK_BAR_BG      0xFF2B303Bu  /* top bar, menus, notifications */
#define UI_DS_DARK_ON_ACCENT   0xFF2B303Bu  /* text and icons on a filled accent */
#define UI_DS_DARK_DANGER      0xFFD9828Au  /* fill of a danger button */
#define UI_DS_DARK_ON_DANGER   0xFF2B303Bu  /* its label */
#define UI_DS_DARK_DEFAULT_DISABLED    0xFF725B70u  /* fill and border of a disabled default button */
#define UI_DS_DARK_ON_DEFAULT_DISABLED 0xFF2B303Bu  /* its label */
#define UI_DS_DARK_DANGER_DISABLED     0xFF79565Du  /* fill and border of a disabled danger button */
#define UI_DS_DARK_ON_DANGER_DISABLED  0xFF2B303Bu  /* its label */
#define UI_DS_DARK_DEFAULT_HOVER       0xFFD6A5C1u  /* fill of a default button under the pointer */
#define UI_DS_DARK_DEFAULT_PRESSED     0xFFB57A9Cu  /* and while pressed */
#define UI_DS_DARK_DANGER_HOVER        0xFFCC7780u  /* fill of a danger button under the pointer; its label stays ON_DANGER */
#define UI_DS_DARK_DANGER_PRESSED      0xFFA9525Bu  /* and while pressed */
#define UI_DS_DARK_BUTTON_DISABLED     0xFF303642u  /* fill of a disabled normal button */
#define UI_DS_DARK_BUTTON_DISABLED_LINE 0xFF3D4555u /* its border */
#define UI_DS_DARK_ON_BUTTON_DISABLED  0xFF6F7581u  /* its label */

/* ---- colors, light theme: warm, slightly yellow backgrounds ---- */
#define UI_DS_LIGHT_BG          0xFFF2EFE6u
#define UI_DS_LIGHT_SURFACE     0xFFE8E4D8u
#define UI_DS_LIGHT_LINE        0xFFC2BBA8u
#define UI_DS_LIGHT_TEXT        0xFF3B4252u
#define UI_DS_LIGHT_DIM         0xFF505A6Bu
#define UI_DS_LIGHT_DISABLED    0xFF9AA5B8u
#define UI_DS_LIGHT_TERM_BRIGHT_BLACK 0xFF6F7787u  /* the Terminal's ANSI color 8: hints and suggestions of programs */
#define UI_DS_LIGHT_HOVER       0xFFDCD6C6u
#define UI_DS_LIGHT_DESKTOP     0xFFDAD4C3u
#define UI_DS_LIGHT_BAR_BG      0xFFEBE7DBu
#define UI_DS_LIGHT_ON_ACCENT   0xFF2E3440u
#define UI_DS_LIGHT_DANGER      0xFFA2434Du
#define UI_DS_LIGHT_ON_DANGER   0xFFFFFFFFu
#define UI_DS_LIGHT_DEFAULT_DISABLED    0xFFE0C4CEu
#define UI_DS_LIGHT_ON_DEFAULT_DISABLED 0xFF9A9B9Bu
#define UI_DS_LIGHT_DANGER_DISABLED     0xFFCEA2A2u
#define UI_DS_LIGHT_ON_DANGER_DISABLED  0xFFF2EFE6u
#define UI_DS_LIGHT_DEFAULT_HOVER       0xFFBD7FA2u
#define UI_DS_LIGHT_DEFAULT_PRESSED     0xFFAB6E92u
#define UI_DS_LIGHT_DANGER_HOVER        0xFFB5535Du
#define UI_DS_LIGHT_DANGER_PRESSED      0xFF8C3841u
#define UI_DS_LIGHT_BUTTON_DISABLED     0xFFECE9DEu
#define UI_DS_LIGHT_BUTTON_DISABLED_LINE 0xFFD8D2C4u
#define UI_DS_LIGHT_ON_BUTTON_DISABLED  0xFF999DA2u

/* black over everything else while a trusted prompt (administrator dialog, permission prompt) is shown */
#define UI_DS_PROMPT_DIM    0x80u   /* opacity, of 255 */

/* ---- accents: the same fills in both themes, always with UI_DS_*_ON_ACCENT content ---- */
#define UI_DS_PINK   0xFFC98FB0u    /* selection, default button, active window border, focus ring */
#define UI_DS_TEAL   0xFF8FBCBBu    /* CPU block, panel titles (dark) */
#define UI_DS_YELLOW 0xFFEBCB8Bu    /* memory block, warning */
#define UI_DS_RED    0xFFBF616Au    /* marks without text: power cell, failed dot, error strip */
#define UI_DS_GREEN  0xFFA3BE8Cu    /* success, switch on */
#define UI_DS_BLUE   0xFF81A1C1u    /* links, extra data series */

/* ---- window buttons: the same in both themes; they do not follow the accent setting ---- */
#define UI_DS_TB_CLOSE 0xFFC98FB0u  /* pink */
#define UI_DS_TB_MIN   0xFF81A1C1u  /* blue */
#define UI_DS_TB_MAX   0xFF8FBCBBu  /* teal */

/* ---- colored text: an accent used as text or as a thin line on a background ----
 * The dark theme uses the accents themselves; the light theme needs deeper variants to stay readable. */
#define UI_DS_DARK_TEXT_PINK    0xFFC98FB0u
#define UI_DS_DARK_TEXT_TEAL    0xFF8FBCBBu     /* also panel titles */
#define UI_DS_DARK_TEXT_YELLOW  0xFFEBCB8Bu
#define UI_DS_DARK_TEXT_RED     0xFFD9828Au     /* lighter than the red fill, to stay readable */
#define UI_DS_DARK_TEXT_GREEN   0xFFA3BE8Cu
#define UI_DS_DARK_TEXT_BLUE    0xFF81A1C1u
#define UI_DS_LIGHT_TEXT_PINK   0xFF8C4A70u
#define UI_DS_LIGHT_TEXT_TEAL   0xFF3F6F6Eu
#define UI_DS_LIGHT_TEXT_YELLOW 0xFF7A5A12u
#define UI_DS_LIGHT_TEXT_RED    0xFFA2434Du
#define UI_DS_LIGHT_TEXT_GREEN  0xFF4E6B3Au
#define UI_DS_LIGHT_TEXT_BLUE   0xFF3F6490u
/* a small mark of something under way, on the bar's background: the dot of Wi-Fi while it joins */
#define UI_DS_DARK_BUSY_MARK    0xFFEBCB8Bu
#define UI_DS_LIGHT_BUSY_MARK   0xFFA8741Au

/* ---- accent colors (setting ui.accent 0-6: pink, blue, teal, green, yellow, red, graphite) ----
 * The same fills in both themes; 0, pink, is the default. A saved setting keeps its number. */
#define UI_ACCENTS_DARK  { UI_DS_PINK & 0xFFFFFF, UI_DS_BLUE & 0xFFFFFF, UI_DS_TEAL & 0xFFFFFF, UI_DS_GREEN & 0xFFFFFF, UI_DS_YELLOW & 0xFFFFFF, UI_DS_DARK_DANGER & 0xFFFFFF, UI_DS_DARK_DIM & 0xFFFFFF }
#define UI_ACCENTS_LIGHT { UI_DS_PINK & 0xFFFFFF, UI_DS_BLUE & 0xFFFFFF, UI_DS_TEAL & 0xFFFFFF, UI_DS_GREEN & 0xFFFFFF, UI_DS_YELLOW & 0xFFFFFF, UI_DS_DARK_DANGER & 0xFFFFFF, UI_DS_DARK_DIM & 0xFFFFFF }
