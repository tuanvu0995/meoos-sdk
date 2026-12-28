/* win.h - windows for apps. The display server (gui/compositor.c) owns the screen, draws the
 * frame (title bar, shadow, rounded corners) and delivers input; an app owns the pixels inside its window.
 *
 *     int w = win_create("Hello", 320, 200);              // client size; returns an id, or -1
 *     struct gfx_surface s; win_surface(w, &s);           // draw with gfx.h
 *     gfx_clear(&s, GFX_RGB(255,255,255));
 *     win_present(w);                                     // show what you drew
 *     struct win_event ev;
 *     while (win_wait(w, &ev, 1000) >= 0) { ... }         // 1 = event, 0 = timeout, -1 = window is gone
 *     win_close(w);
 *
 * A window is closed automatically when the app that created it ends.
 *
 * Every call may be made at any time, also before the display server has started and when there is no
 * display (win_available() is false): win_create then returns -1, so no window exists, and the other calls
 * behave as for a window that is gone (they return -1 or do nothing; the clipboard calls return -1). None of
 * them waits for a display. */
#pragma once
#include "gfx.h"

enum win_event_type {
    WIN_EV_NONE = 0,
    WIN_EV_CHAR,        /* ch = Unicode code point of typed text (Shift and Caps Lock applied; never sent with Ctrl or Alt) */
    WIN_EV_KEY,         /* key = WK_*, or with WIN_MOD_CTRL / WIN_MOD_ALT the key's unshifted ASCII character
                           ('c' for Ctrl+C and Ctrl+Shift+C); mods; down = 1/0 (repeats are down) */
    WIN_EV_MOUSE_MOVE,  /* x, y relative to the window's client area */
    WIN_EV_MOUSE_DOWN,  /* button = 1 primary (left unless the buttons are swapped), 2 secondary; mods = modifiers held
                           (Shift+click); key = click count: 2 for the second press of a double click, else 1 */
    WIN_EV_MOUSE_UP,
    WIN_EV_SCROLL,      /* y = lines, positive = up */
    WIN_EV_CLOSE,       /* the window is asked to close (the close button, or the system): call win_close().
                           key = why, WIN_CLOSE_*: only the display server sets it (docs/lifecycle.md) */
    WIN_EV_FOCUS,       /* down = 1 got focus, 0 lost it */
    WIN_EV_MENU,        /* a menu item of this app was chosen; key = its index in the spec given to win_set_menus */
    WIN_EV_RESIZE,      /* the client area now has size x by y: call win_surface() again and redraw */
    WIN_EV_MOVE,        /* the user finished dragging the window: x, y = its new position on the screen (top left
                           corner of the frame). Sent once per drag, and only if the position changed */
    WIN_EV_SESSION,     /* the screen was locked or unlocked: key = the new session_state(), all other fields 0.
                           Sent to every window, minimized ones included, and the only event a window gets
                           while the screen is locked apart from a close request of the system. A hint, not
                           a guarantee: it is dropped when the window's queue is full, so see
                           session_lock_count() (include/session.h), and what
                           must be safe while locked checks the state where it is enforced, not in the app */
    WIN_EV_MOUSE_LEAVE, /* the pointer is no longer over the client area of a window that was told it was (by
                           MOUSE_MOVE or MOUSE_DOWN): it moved to the desktop, the bar, a title or menu strip or
                           another window; a window, menu, toast or the lock screen came over it; or this
                           window moved, was resized or minimized. Sent once, all other fields 0, never marked as
                           injected. While a button pressed in the window is held it waits for the release. It
                           never takes the queue room kept for keys and buttons: when that is all that is left,
                           it comes later. Only the display server sends it */
    WIN_EV_OPEN = 14,   /* the app was launched again with an argument while it runs: fetch it with win_take_open().
                           All other fields 0. Only the display server sends it */
    /* 15 is taken by work that is not merged yet (media keys) */
    WIN_EV_THEME = 16,  /* the system's theme changed: down = 1 dark, 0 light; key = the accent color, 0xRRGGBB; all
                           other fields 0. Sent to every window, minimized ones included, once for a change of
                           ui.dark or ui.accent (other settings send nothing). At most one waits in a queue: a newer
                           change replaces it. It never takes the queue room kept for keys and buttons, and is not
                           sent while the screen is locked: it comes then, or after the unlock. Only the display
                           server sends it; an app that does not know it ignores it */
    WIN_EV_WINDOWS = 17,/* what win_list() answers has changed: a window was opened, closed, focused, minimized or
                           restored, or moved or resized (sent once, at the end of the drag). All other fields 0. Only
                           for windows of an app that called win_list and still has the permission; at most one
                           waits, and none is sent while the screen is locked */
    WIN_EV_HANDOFF = 24,/* another app handed something to this one: fetch it with handoff_take()
                           (include/handoff.h). All other fields 0 */
};

/* Why a window is asked to close: the key of WIN_EV_CLOSE */
enum win_close_reason {
    WIN_CLOSE_WINDOW = 0,   /* the window only: its close button */
    WIN_CLOSE_SIGN_OUT,     /* the user is logging out */
    WIN_CLOSE_SHUTDOWN,     /* the machine is being switched off */
    WIN_CLOSE_RESTART,      /* the machine is restarting */
};

/* The mods byte of an event: modifier bits (test them with &, mask with WIN_MOD_MASK; never compare the whole
 * byte), and in bit 7 the mark of injected input: the display server sets WIN_EV_INJECTED on the events that
 * win_inject() input produces (CHAR, KEY, MOUSE_MOVE, MOUSE_DOWN, MOUSE_UP, SCROLL) and on the FOCUS, CLOSE,
 * MENU and MOVE events such input causes. Events from the input devices never carry it, and neither does an event
 * that is not about input (RESIZE, and any type that is not about input). See "Injected input" below. */
enum { WIN_MOD_SHIFT = 1, WIN_MOD_CTRL = 2, WIN_MOD_ALT = 4, WIN_MOD_MASK = 0x0F, WIN_EV_INJECTED = 0x80 };

enum win_key {
    WK_BACKSPACE = 0x100, WK_TAB, WK_ENTER, WK_ESC, WK_DELETE, WK_LEFT, WK_RIGHT, WK_UP, WK_DOWN,
    WK_HOME, WK_END, WK_PGUP, WK_PGDN, WK_INSERT,
    WK_F1 = 0x120,      /* WK_F1 + n - 1 is Fn, up to F12 */
};

struct win_event {
    uint8_t  type;
    uint8_t  button;
    uint8_t  mods;
    uint8_t  down;
    int32_t  x, y;
    uint32_t key;       /* WK_* or ASCII (with CTRL) */
    uint32_t ch;
};

/* id, or -1: no display, no free slot, no memory, or the app already has as many windows as one app may */
int  win_create(const char *title, int w, int h);

/* win_create with options. Set size to sizeof(struct win_opts) and every field you do not use to 0
 * (x and y: WIN_POS_AUTO). The struct may grow at its end: the server accepts any size from WIN_OPTS_MIN to
 * WIN_OPTS_MAX and refuses a call whose bytes beyond the fields it knows are not all 0, so a program built
 * against a newer header fails cleanly on an older system instead of having an option ignored. */
enum {
    WIN_F_FRAMELESS = 1,    /* no title bar and no buttons: the client area inside a 1 pixel border, with
                               the corners of every window. The app offers its own way to move (win_begin_move) and to close, and
                               still gets WIN_EV_CLOSE when the system asks the window to close. The menus
                               of win_set_menus are not shown in the window */
    WIN_F_NO_CHIP   = 2,    /* no chip on the top bar. Clicking a chip of the same app brings these windows
                               forward with it. If no window of the app has a chip, its oldest window gets
                               one anyway, so that a window can always be reached */
    WIN_F_NO_FOCUS  = 4,    /* open without taking the keyboard focus: the window is placed directly below
                               the focused window, or on top (still without focus) if no window has it.
                               A click on it later focuses and raises it like any window */
    WIN_F_POPUP     = 8,    /* with WIN_F_FRAMELESS, for a menu: square corners, and the 1 pixel border in the
                               normal border color also while the window has the focus */
    WIN_F_BOTTOM    = 16,   /* the desktop: the window under all others, covering the screen below the top bar.
                               No frame, no cell in the bar, never moved, resized or raised; x, y, w, h are
                               ignored. It gets the keyboard focus only when it is clicked. There is at most
                               one at a time, and only a system process (or kernel code) may make it */
    WIN_F_TITLE_TABS = 256, /* tabs in the title bar (docs/ui-guide.md, "Tabs in the title bar"): the client area
                               begins at the top of the frame, so every size of this window includes the 26 rows of
                               the bar. The system draws the bar; of those rows it shows and sends input for only a
                               strip from column 64, as wide as win_set_tabs_width says, always leaving the last 48
                               columns free. In full screen there is no bar. Not with a flag above; such a window is
                               never a question (win_set_over) or a trusted one */
};
#define WIN_POS_AUTO  (-0x7FFFFFFF - 1)    /* x or y: the server picks the place, as for win_create */
#define WIN_OPTS_MIN  32          /* bytes: the first version of struct win_opts */
#define WIN_OPTS_MAX  128         /* bytes: more than this is refused */
struct win_opts {
    uint32_t size;          /* sizeof(struct win_opts) as the caller was built */
    uint32_t flags;         /* WIN_F_*; an unknown bit is refused */
    const char *title;      /* NULL = "" */
    int32_t  x, y;          /* top left corner of the frame on the screen, or WIN_POS_AUTO. A given position
                               is moved as needed to keep the whole window on the screen, below the top bar */
    int32_t  w, h;          /* client size, clamped like win_create's */
};
int  win_create_ex(const struct win_opts *opts);            /* id, or -1 (also: bad size, unknown flag) */
/* Let the user drag the window, as a press on the title bar does: call it when a WIN_EV_MOUSE_DOWN of the
 * left button arrived in the part of the window that should act as a handle. Works only while that button
 * is still held after a press in this window and the window is not maximized; else -1. Until the button is
 * released the window follows the pointer and gets no WIN_EV_MOUSE_MOVE; then come WIN_EV_MOVE (if the
 * position changed) and the WIN_EV_MOUSE_UP. */
int  win_begin_move(int id);
struct win_rect { int32_t x, y, w, h; };                    /* x, y: frame on the screen; w, h: client size */
int  win_get_rect(int id, struct win_rect *out);            /* 0, or -1 if the window is gone */
/* Give the window a new client size, clamped to the smallest window (80 x 40) and to the screen. The app gets
 * WIN_EV_RESIZE and handles it as after a maximize (win_set_resizable is not needed for this call). A
 * maximized window stops being maximized and returns to the place it had before, with the new size. The
 * window is moved if it would no longer fit on the screen. 0, or -1 (window gone, no memory). */
int  win_resize(int id, int w, int h);
void win_close(int id);                                     /* nothing happens if the window is gone */
int  win_surface(int id, struct gfx_surface *out);          /* 0, or -1 if the window is gone */
#ifndef C3_USER
/* Kernel only, for the process layer: as win_surface, and every page of the pixel buffer gets one more
 * reference (win_px_ref) before the display server's lock is released. The caller maps the pages or gives
 * the references back with page_free_n(). -1: the window is gone or its pages are; nothing was referenced. */
int  win_surface_ref(int id, struct gfx_surface *out);
/* One window of the top bar, as the display server knows it: for win_list() and for whatever else of the
 * system shows windows. */
struct win_view {
    int id;
    int x, y, w, h;
    bool active, minimized;
    char app[32];                   /* proc.app_id of its program */
};
/* Who is to get WIN_EV_WINDOWS: the application `ref` (include/perm.h) named `app`, for as long as
 * perm_windows_allowed() says so. */
struct win_watch { int ref; const char *app; };
/* The listed windows of user `uid`, back to front: how many were written. None while the screen is locked, or
 * when `uid` is not the signed-in user. With `watch`, the calling task's windows are told from now on when this
 * answer would be another. */
int  win_views(int uid, struct win_view *out, int max, const struct win_watch *watch);
/* win_thumbnail() for user `uid`, into a kernel buffer of WIN_THUMB_BYTES. */
int  win_picture(int uid, int id, uint32_t *pixels, int *w, int *h);
#endif
void win_present(int id);                                   /* the whole client area changed */
/* Only this part of the client area changed: x, y, w, h in pixels from the client area's top left corner,
 * clipped to it. Never waits. Shown with the display server's next frame; several calls before that frame
 * are joined into one rectangle around them. See "App present contract" in docs/compositor-perf.md. */
void win_present_rect(int id, int x, int y, int w, int h);
/* Wait for the next event of the window. timeout_ms: 0 = poll (return at once), WIN_WAIT_FOREVER, or a
 * time in milliseconds. Returns 1 = *ev is an event, 0 = nothing within the time, -1 = the window is gone, or
 * it would have to sleep and WIN_MAX_WAITERS other tasks already sleep on this window. */
#define WIN_WAIT_FOREVER 0xFFFFFFFFu
#define WIN_MAX_WAITERS 4
int  win_wait(int id, struct win_event *ev, uint32_t timeout_ms);
int  win_poll(int id, struct win_event *ev);                 /* like win_wait but never waits: 1, 0 = nothing queued, -1 */
/* For a poll op (poll.h): watches the window, then says whether an event is queued (1), none is (0) or the
 * window is gone (-1). Takes no lock. */
int  win_pending(int id);

/* Sleep until one of the n windows ids[0..n-1] has an event or is gone, for an app with several windows.
 * Returns the id of such a window (the first gone one, else the first with an event; take its events with
 * win_wait or win_poll, which return -1 for one that is gone, and leave it out of the next call), 0 when
 * nothing happened in time, or
 * -1: n is not 1..WIN_WAIT_ANY_MAX, an id is listed twice, or WIN_MAX_WAITERS tasks already sleep on one of
 * the windows. timeout_ms as for win_wait; 0 only looks. A process may list its own windows only: to its C library
 * any other id is a window that is gone (the system call itself refuses it with -ENOENT). */
#define WIN_WAIT_ANY_MAX 8
int  win_wait_any(const int *ids, int n, uint32_t timeout_ms);
void win_set_title(int id, const char *title);
/* Declare the menus of a window. spec is text, one line each:
 *   "@AppName"            optional first line; nothing shows it
 *   "File"                a line that does not start with a tab starts a menu
 *   "\tSave\tCtrl+S"      a line that starts with a tab is an item: label, then optionally a tab and a shortcut
 *                         text (shown only: the app acts on its keys)
 *   "\tSizes\t\tc"        a third field marks an item that can be checked: "c" checked, "u" unchecked
 *   "\t-"                 separator
 *   "\t!Paste\tCtrl+V"    a "!" in front of the label: the item is shown dimmed and cannot be chosen
 * Choosing an item sends WIN_EV_MENU with key = the line's number among the item lines of spec (separators
 * count), also when lines before it were left out. Limits (gui/appmenu.h): 7 menus, of which 4 with a title
 * other than "File", "Window" and "Help" and those titles at most 34 characters together; 12 characters per
 * title; 20 item lines per menu and 64 in all; a label of 39 bytes and a shortcut text of 15. What goes beyond
 * is left out. From a process, a spec of 4096 bytes or more is refused as a whole. */
void win_set_menus(int id, const char *spec);
/* Windows can be maximized only after the app calls this: it promises to handle WIN_EV_RESIZE. */
void win_set_resizable(int id);
/* A resizable window can also be dragged by any edge or corner (not while maximized, not a question set with
 * win_set_over, not a trusted prompt). This is the smallest client size the user can drag it to; without the
 * call it is 240 x 160, or the size the window was created with if that is smaller. */
void win_set_min_size(int id, int w, int h);
/* Is one of the caller's own windows minimized? For an app that can leave out drawing nobody sees. */
bool win_minimized(int id);
/* The window `id` is a question of the window `base`, both of the caller: it has no cell of its own in the top
 * bar, stands centred over `base`, and the two are raised and minimized together. */
int  win_set_over(int id, int base);     /* 0, or -1: refused (no such window, a question of a question, a circle) */
#ifndef C3_USER
/* Kernel only, for the system call behind win_set_over: `id` belongs to a system program that another one started,
 * `base` is the window that one named when it started it. As win_set_over, and `base` takes no input while
 * `id` is there, `id` moves with it and is asked to close when `base` goes away. A trusted prompt stays above.
 * 0, or -1: refused (no such window, `base` is itself a question or trusted). */
int  win_set_over_guest(int id, int base);
#endif
/* Bring one of the caller's own windows to the front, restoring it if it is minimized, with its questions
 * (win_set_over), and give it (or the question on top of it) the focus. Only the app that already has the
 * focused window may do this, so that a program in the background cannot take the keyboard. 0; -1 no such
 * window; WIN_ERR_PERM refused: not the caller's window, the focus is elsewhere or nowhere, the window or
 * one of its questions is trusted, a trusted window is on screen, or the session is not active. */
int  win_raise(int id);
/* The argument of the oldest launch of this app that was handed to the running instance (WIN_EV_OPEN): the
 * rest of the command line after the program's name, quoted as it was given, and after its NUL the directory
 * of the caller if the first word is a relative path, else "". Returns the length of the argument, 0 when none
 * waits, -1 when `max` is too small (it stays; 288 bytes always suffice). */
int  win_take_open(char *out, int max);
/* The file the window `id` of the caller shows (an absolute path, "" for none): a launch of the app with that
 * file then raises this window instead of starting another instance. 0; -1 no such window or path too long. */
int  win_set_document(int id, const char *path);
/* What keeps the window open, in a few words ("notes.txt is not saved"): shown beside the app's name when
 * the user is asked whether to log out, shut down or restart anyway. NULL or "" clears it, as does the user's
 * "Cancel". Control and direction characters are removed and the text is cut to WIN_HOLD_MAX - 1 bytes. It
 * holds nothing back by itself: an app that wants to stay open does not call win_close(). 0, or -1 (window
 * gone). */
#define WIN_HOLD_MAX 96             /* bytes, with the terminating 0 */
int  win_hold_close(int id, const char *text);
/* WIN_F_TITLE_TABS: the width in pixels of the app's strip in the title bar; 0, the start, gives the app none of
 * the bar and the window's title is shown. A narrower strip applies at once, a wider one with the window's next
 * present: set the width, then present. 0, or -1 (window gone, or made without the flag). */
int  win_set_tabs_width(int id, int width);
/* Whether the window covers the screen now (docs/gui.md, "Full screen"). */
bool win_is_fullscreen(int win);
void win_screen_size(int *w, int *h);
#ifndef C3_USER
/* Kernel only, for system_shutdown() (kernel/power.c, which has empty stand-ins for a build without a display
 * server). needed: is there a window to ask, other than those of the app task `skip`, and is the caller not
 * the display server, which has asked already? all: ask them to close and wait at most 5 s. */
bool win_end_needed(int skip);
void win_end_all(bool restart, int skip);
/* For system_shutdown_request(): ask as the menus do (a WIN_CLOSE_SHUTDOWN or _RESTART reason). It returns at
 * once and the machine goes down when the apps have closed or the user says so. False: there is no desktop
 * to ask on (no display, or the screen is not unlocked). */
bool win_end_request(int reason);
#endif

/* The open windows of the signed-in user, for a program with the "See open windows" permission: those with a
 * chip on the top bar, back to front. There is no title and nothing of the content. Trusted windows are never
 * listed, and nothing is listed while the screen is locked. A sandboxed app is asked about the permission by
 * the first call. After a call made while the app has a window, its windows, later ones too, get
 * WIN_EV_WINDOWS. A program of another user than the signed-in one gets an empty list and no event. */
#define WIN_LIST_MAX 32
struct win_list_item {
    int32_t id;                     /* names the window in win_list_icon(); it is not a handle to act on it */
    uint8_t active;                 /* it has the keyboard focus */
    uint8_t minimized;
    uint8_t reserved[2];            /* 0 */
    int32_t x, y, w, h;             /* as struct win_rect: the frame's corner on the screen and the client size */
    char app_id[32];
    char app_name[32];              /* the name the system has for the app, not one the app gave itself */
};
int win_list(struct win_list_item *out, int max);     /* how many were written, or -1: no permission */
/* The icon of the app that owns a listed window (include/appicon.h, APPICON_BYTES bytes) into out[max]. The
 * number of bytes, or -1: not listed, the app has none, or `max` is too small. */
int win_list_icon(int id, void *out, int max);

/* A small picture of a listed window, for a program that has "See open windows" and also "See window
 * thumbnails". The long side is at most WIN_THUMB_SIDE and the picture is reduced at least 4 times, by area
 * averaging, so that body text cannot be read; the caller cannot ask for more. */
#define WIN_THUMB_SIDE 240
#define WIN_THUMB_BYTES (WIN_THUMB_SIDE * WIN_THUMB_SIDE * 4)       /* always enough room */
enum { WIN_THUMB_REFUSED = -1, WIN_THUMB_LATER = -2 };
/* The picture of window `id` (from win_list) into pixels[max bytes], 0x00RRGGBB, `*w` by `*h`. 0, or
 * WIN_THUMB_REFUSED (no permission, not listed, the screen locked, a trusted prompt, or the window keeps its
 * content to itself: see win_set_no_capture), or WIN_THUMB_LATER (ask again after a frame). A window gives a
 * new picture about once a second. */
int win_thumbnail(int id, uint32_t *pixels, int max, int *w, int *h);
/* Keep the content of the caller's window `id` out of thumbnails (and, later, out of screen captures): set it
 * before the secret is drawn. It holds at once; taking it back holds from the next present on. The window it
 * is a question of, and the questions over it, are kept out too. The toolkit does this for password fields.
 * 0, or -1: not the caller's window. */
int win_set_no_capture(int id, bool on);
/* What is known about the pointer devices (WIN_PTR_* bits), or -1 if the window is gone. Run-time state, not
 * a setting: it starts at 0 with every boot. Cheap; an app may ask every frame. */
enum { WIN_PTR_RELATIVE = 1 };      /* a relative pointer (a mouse) has moved, so mouse.speed has an effect */
int  win_pointer_info(int id);
int  win_launch(const char *command_line);                  /* start an app as a background task, e.g. "editor /notes.txt" */
int  win_app_exists(const char *name);                      /* 1: win_launch would find a program of this name; system apps only, else 0 */
bool win_available(void);                                   /* is there a display? */
/* Kernel only: the task the display server runs in (false until it is up, or if that task is gone) */
bool win_server_task(int *id, uint32_t *serial);
/* Tell the display server what has the keyboard focus inside the window, so that input methods only
 * work on text. The default is WIN_TEXT_NONE: keys arrive raw. The c3ui text widgets call this themselves. */
enum { WIN_TEXT_NONE = 0, WIN_TEXT_NORMAL = 1, WIN_TEXT_PASSWORD = 2 };
void win_text_input(int id, int mode);
/* System clipboard (include/clipboard.h), UTF-8 text up to CLIP_MAX bytes. Only the app that owns the
 * focused window may use it: from any other task (so also from every task when there is no display) set
 * does nothing and get and size return -1. A sandboxed app without the clipboard permission reads 0. */
int  win_clip_set(const char *text, int bytes);              /* 0, or -1 (not focused, too large, not UTF-8) */
/* The same for a secret such as a password: the system removes it after ttl_ms milliseconds (0 = never, at
 * most CLIP_TTL_MAX_MS, more is refused) whatever has the focus then, and marks it CLIP_SECRET. */
int  win_clip_set_secret(const char *text, int bytes, uint32_t ttl_ms);
/* Remove the secret this app put with win_clip_set_secret, if it is still the clipboard's item. Works
 * without the focus. 1 = removed, 0 = it was not there any more (expired, or something else was copied). */
int  win_clip_clear_own(void);
int  win_clip_get(char *out, int max);                      /* bytes copied (whole characters), or -1 */
int  win_clip_size(void);                                   /* bytes of text on the clipboard, or -1 */

/* ---- Injected input and trusted windows (docs/gui.md, "Injected input and trusted windows") ----
 * win_inject() is the one way to feed input that does not come from an input device (a remote agent, a
 * script). The event is queued (64 entries) and handled by the display server exactly like device input
 * (hit-testing, focus, dragging, menus), except that the events it produces carry WIN_EV_INJECTED in mods
 * and that policy may drop it: while the session is not active, a pointer event aimed at a trusted window,
 * and a key while any trusted window is on screen. The caller gives no flag, so it can neither clear nor
 * forge the mark. A drop by policy is not reported to the caller: win_inject() has returned 0 by then, and
 * only win_inject_dropped() counts it. Injected keys do not auto-repeat, and injected modifier keys apply
 * to injected keys only.
 *   WIN_INJ_POINTER  move the pointer to x, y (screen pixels)
 *   WIN_INJ_BUTTON   code = 1 left, 2 right; down = 1 press, 0 release (at the pointer position)
 *   WIN_INJ_KEY      code = Linux evdev key code (1..255, what the keyboard driver delivers); down = 1 / 0
 *   WIN_INJ_SCROLL   y = lines, positive = up (-100..100, not 0)
 * Call it from a task, not from an interrupt handler. Who may call it is decided by win_inject_allowed()
 * (include/sandbox.h), which gets the uid of the calling task. */
enum { WIN_INJ_POINTER = 1, WIN_INJ_BUTTON, WIN_INJ_KEY, WIN_INJ_SCROLL };
enum { WIN_INJ_NODISPLAY = -1,      /* there is no display server */
       WIN_INJ_DENIED = -2,         /* win_inject_allowed() refused the caller */
       WIN_INJ_FULL = -3,           /* the queue is full: try again in a moment */
       WIN_INJ_BAD = -4 };          /* unknown type, or a value out of range */
struct win_inject { uint8_t type; uint8_t down; uint16_t code; int32_t x, y; };    /* plain data, 12 bytes */
int      win_inject(const struct win_inject *ev);           /* 0, or a WIN_INJ_* error */
uint32_t win_inject_dropped(void);                          /* injected events dropped by policy so far; only grows */
/* Mark a window as trusted input (a permission prompt, a password dialog): injected input never reaches it,
 * and it stays above every ordinary window. The window is centred on the screen, raised and gets the focus. Only a system process
 * (win_caller_is_system(), include/sandbox.h) may mark a window, and only its own. The mark cannot be
 * removed; it ends with the window. */
#define WIN_ERR_PERM (-2)
int  win_set_trusted(int id);                               /* 0; -1 no such window; WIN_ERR_PERM the caller may not */
#ifndef C3_USER
/* Kernel only: is a trusted window on screen (not minimized)? When there is one and out is not NULL, it gets the
 * whole frame of the topmost: x, y on the screen, w and h with border and title bar (unlike win_get_rect, whose
 * size is the client area). Read from the windows themselves, so it ends when the window is closed or its
 * process is gone. */
bool win_trusted_showing(struct win_rect *out);
#endif
/* For the display server's own files: may the input event that is being handled right now trigger this
 * session or system action? False (and counted by win_inject_dropped()) for injected input, except for
 * INPUT_ACT_LOCK. EVERY handler of such an action (menu item, button, shortcut) must ask before it acts;
 * it is only meaningful in the display server task while it handles an input event. */
enum { INPUT_ACT_RESTART = 1, INPUT_ACT_SHUTDOWN, INPUT_ACT_LOGOUT, INPUT_ACT_LOCK };
bool input_may(int action);

/* ---- Screenshot (docs/gui.md, "Screenshots") ----
 * Copy the composed screen into dst: XRGB8888, dst_pitch bytes per row (a multiple of 4, at least dst_w * 4),
 * room for dst_w x dst_h pixels. The picture is placed at the top left and clipped to the smaller of the
 * screen and dst; the rest of dst is not written. It is the display server's back buffer: windows, top bar
 * and open menu, WITHOUT the pointer and without the notification overlay (bell, toast, panel).
 * flags: WIN_SHOT_REMOTE for a picture that leaves the machine or goes to an agent: every trusted window is
 * a flat block of WIN_SHOT_BLANK, and the whole picture is WIN_SHOT_BLANK while the session is not active.
 * Without it the picture is complete. The call waits for a pending redraw (up to about half a second) so
 * that the picture is never older than the window layout; call it from a task. */
#define WIN_SHOT_REMOTE 1u
#define WIN_SHOT_BLANK  0x00808080u
enum { WIN_SHOT_NODISPLAY = -1,     /* there is no display server */
       WIN_SHOT_DENIED = -2,        /* win_screenshot_allowed() refused the caller */
       WIN_SHOT_BUSY = -3,          /* the screen was being redrawn the whole time: try again */
       WIN_SHOT_BAD = -4 };         /* dst is NULL, a size is not positive, bad pitch, unknown flag */
int  win_screenshot(uint32_t *dst, int dst_pitch, int dst_w, int dst_h, uint32_t flags);   /* 0, or a WIN_SHOT_* error */
/* Weak hook in the display server: may the calling task (uid of its app or task) take a screenshot?
 * Default: system callers only (win_caller_is_system()). */
bool win_screenshot_allowed(int caller_uid);
/* Who owns the open windows, one entry per window, minimised ones included (menus, popups and tooltips are not
 * windows): the task and its serial. Returns the number of entries. Takes the display server's lock. */
#define WIN_OWNERS_MAX 16
struct win_owner { int task; uint32_t serial; };
int win_owners(struct win_owner *out, int max);

#ifdef INPUT_INJECT_TEST            /* only in the test image of tools/inject-test.py, never in a normal build */
#define WIN_INJ_TEST_MAY 100        /* win_inject type: print what input_may() answers for an injected event */
extern int win_test_session;        /* other than SESSION_ACTIVE: what session_state() pretends */
extern int win_test_not_system;     /* 1: win_set_trusted() treats the caller as not system, the screenshot
                                       and injection hooks as another maker's app */
void win_test_queue_bytes(int *live, int *free_slots);     /* non-zero bytes in the event queues: windows in use, free slots */

#endif
