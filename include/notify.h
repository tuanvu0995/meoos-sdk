/* notify.h - desktop notifications (gui/notify.c, see docs/notifications.md).
 *
 *     notify_post("Saved", "notes.txt was written");       // from an app: shown under the app's name
 *     notify_post_kind(NOTIFY_ERROR, "Save failed", "The disk is full");
 *     notify_system("Disk", "The data partition is almost full");   // from the kernel or a service
 *
 * A notification is a short title, one short body line and a kind (info, success, warning, error) that
 * picks the color of its strip. The display server shows it as a small toast
 * below the top bar for a few seconds and keeps the most recent NOTIFY_HISTORY of them for the history
 * panel (the bell in the top bar). Posting never waits for the display: the text is copied into a fixed
 * ring and the call returns. Over-long text is cut (at a UTF-8 character boundary). */
#pragma once
#include <stdint.h>
#include <stdbool.h>
#include "gfx.h"
#include "display.h"

#define NOTIFY_APP_MAX     32      /* bytes, including the terminating 0: a full app id (31 characters) or a task name */
#define NOTIFY_TITLE_MAX   48
#define NOTIFY_BODY_MAX    96
#define NOTIFY_HISTORY     32      /* notifications kept for the history panel */
#define NOTIFY_TOAST_MS    4000    /* a toast hides itself after this long */
#define NOTIFY_RATE_BURST  3       /* an app may post this many ... */
#define NOTIFY_RATE_MS     5000    /* ... within this window; the rest are dropped */
#define NOTIFY_APP_PREFIX  "app:"  /* in front of an installed app's name wherever a name is shown or typed */
#define NOTIFY_SHOWN_MAX   (sizeof(NOTIFY_APP_PREFIX) - 1 + NOTIFY_APP_MAX)    /* buffer for notify_shown_name() */
#define NOTIFY_KEY_MAX     (sizeof("notify.mute.") - 1 + NOTIFY_APP_MAX)   /* buffer for the longest mute key */
#define NOTIFY_DND_KEY     "notify.dnd"    /* setting, 1 = Do Not Disturb: no toasts, the history still fills */

enum {
    NOTIFY_OK       =  0,
    NOTIFY_EMPTY    = -1,          /* no title */
    NOTIFY_DENIED   = -2,          /* the app has no permission to post (notify_allowed) */
    NOTIFY_MUTED    = -3,          /* the user switched this app's notifications off */
    NOTIFY_LIMITED  = -4,          /* too many in a short time: dropped */
    NOTIFY_FULL     = -5,          /* notify_post_ex(): no place now, try again later */
    NOTIFY_INVAL    = -6,          /* notify_post_ex(): the request is wrong */
};

/* What a notification is about. It only selects the color of the strip; an unknown value counts as info. */
enum notify_kind {
    NOTIFY_INFO     = 0,           /* the default */
    NOTIFY_SUCCESS  = 1,
    NOTIFY_WARNING  = 2,
    NOTIFY_ERROR    = 3,
    NOTIFY_KINDS
};

/* Who posted is the pair (app, system). "system" is the kernel's own knowledge (struct proc.is_system: started
 * from the read-only system image; kernel tasks count as system), never something the poster said. An installed
 * app may have any id, "system" included, so the name alone identifies nobody: every function below that takes
 * a name takes the flag too. Rust copy of the struct: rust/c3apps/src/notify.rs. */
struct notify_item {
    char     app[NOTIFY_APP_MAX];
    char     title[NOTIFY_TITLE_MAX];
    char     body[NOTIFY_BODY_MAX];
    uint32_t at_s;                 /* seconds since boot when it was posted */
    uint8_t  kind;                 /* enum notify_kind */
    uint8_t  system;               /* 1 = the system or one of its programs, 0 = an installed app */
    uint8_t  reserved[2];          /* 0 */
};

/* ---- posting ----
 * The calls without a kind post an info notification. notify_post(), notify_post_kind() and notify_post_n()
 * inside the kernel are for kernel tasks and name the task; a process posts through C3_notify_post, which takes
 * the identity from its struct proc. */
int  notify_post(const char *title, const char *body);
int  notify_post_kind(int kind, const char *title, const char *body);
int  notify_post_n(int kind, const char *title, int title_len, const char *body, int body_len);   /* not 0-terminated (Rust) */
int  notify_system(const char *title, const char *body);     /* posted as "system"; kernel and services only */
int  notify_system_kind(int kind, const char *title, const char *body);
int  notify_post_as(const char *app, bool system, int kind, const char *title, const char *body);    /* trusted
                                                                callers only: the system call handler, the shell */
const char *notify_kind_name(int kind);                      /* "info", "success", "warning", "error" */

/* ---- notifications with actions (docs/notifications.md, "Notifications with actions") ----
 * For kernel code only (the alarm table); there is no system call and no Rust call for it.
 *
 *     static void answered(uint32_t id, int action, void *ctx) { ... }        // record it, wake a task
 *     struct notify_req r = { .app = "clock", .system = true, .flags = NOTIFY_F_STICKY | NOTIFY_F_ALARM,
 *                             .title = "Wake up", .body = "07:00", .action = { "Snooze", "Stop" },
 *                             .open_args = "--alarm a1", .on_action = answered };
 *     uint32_t id;
 *     if (notify_post_ex(&r, &id) == NOTIFY_FULL) ...                         // try again later
 *
 * The entry goes into the history like any other and is live until the user answers it, notify_close()
 * removes it or, without NOTIFY_F_STICKY, its 4 seconds on screen are over. */
#define NOTIFY_F_STICKY  1         /* stays until it is answered or closed; not rate limited */
#define NOTIFY_F_ALARM   2         /* shown even under Do Not Disturb */

#define NOTIFY_ACT_OPEN  2         /* on_action: a click on the notification itself, not on button 0 or 1 */

#define NOTIFY_LABEL_MAX    16     /* bytes of a button label, including the terminating 0 */
#define NOTIFY_ARGS_MAX     48     /* bytes of open_args, including the terminating 0 */
#define NOTIFY_LIVE_VISIBLE 3      /* live entries on screen, stacked, the oldest on top */
#define NOTIFY_LIVE_WAITING 5      /* ... and behind them, in order, until a place is free */
#define NOTIFY_LIVE_MAX     (NOTIFY_LIVE_VISIBLE + NOTIFY_LIVE_WAITING)

struct notify_req {
    const char *app;               /* the app it belongs to: its name, mute switch and what a click starts */
    bool        system;            /* the kernel's knowledge of where that program comes from (struct
                                      proc.is_system), never something the app said */
    uint8_t     kind;              /* enum notify_kind */
    uint8_t     flags;             /* NOTIFY_F_* */
    const char *title, *body;      /* cut like the texts of notify_post; body may be NULL */
    const char *action[2];         /* button labels, 1 to 15 bytes, or NULL; the last one given is the default button */
    const char *open_args;         /* NULL, or: a click on the notification starts the app with these arguments.
                                      Words of a-z 0-9 - with single spaces, up to 47 bytes */
    void      (*on_action)(uint32_t id, int action, void *ctx);     /* may be NULL */
    void       *ctx;
};

/* Every string is copied. NOTIFY_OK; NOTIFY_MUTED: dropped, do not retry; NOTIFY_FULL: NOTIFY_LIVE_MAX entries
 * are live, or (only without NOTIFY_F_STICKY) the app is over the rate limit: retry later; NOTIFY_INVAL.
 * id_out (may be NULL) is set before on_action can run, and to 0 when nothing is live: on an error, or when Do
 * Not Disturb sent an entry without flags straight to the history.
 *
 * on_action runs in the display server's task, at most once per entry, after the entry is gone (a press on a
 * card, or notify_alarm_press() from the lock screen). No notification lock is held, but the display server's
 * own lock is: it must be short and must not wait for a task that may be inside a win_* call. It may call
 * notify_close(); it must not post. It does not run when an entry is closed or times out. */
int  notify_post_ex(const struct notify_req *r, uint32_t *id_out);
/* Take a live entry away without calling on_action. True if it was still live. False: it is gone, and its
 * on_action has run or is just about to, so what ctx points to must stay valid (use static memory). */
bool notify_close(uint32_t id);
/* Log out: forget the history and every live entry; no on_action runs. */
void notify_session_end(void);

/* ---- ringing alarms on the lock screen (docs/notifications.md, "Alarms on the lock screen") ----
 * For kernel code only: no system call, no Rust call. These two calls see the live entries with NOTIFY_F_ALARM and
 * nothing else, so that a lock screen can show and answer them without access to the other notifications. */
struct notify_alarm {
    uint32_t id;                                /* for notify_alarm_press() */
    char     app[NOTIFY_APP_MAX];               /* who it belongs to: the pair (app, system), */
    bool     system;                            /* as in struct notify_item; see notify_shown_name() */
    char     title[NOTIFY_TITLE_MAX];
    char     body[NOTIFY_BODY_MAX];
    char     action[2][NOTIFY_LABEL_MAX];       /* button labels, "" = no such button */
};
/* Copy the live alarm entries to out[0 .. max-1], the oldest first (the order of the stack on screen: the oldest
 * on top), those still waiting for a place included. Returns how many were written; NOTIFY_LIVE_MAX holds all.
 * Any task; never waits. Reading does not start the time of an entry without NOTIFY_F_STICKY. */
int  notify_alarms(struct notify_alarm *out, int max);
/* Press button 0 or 1 of a live alarm entry: it closes and its on_action runs, once, in the calling task, before
 * the call returns. open_args is ignored: nothing is started. False, and nothing happens: the entry is gone, is
 * not an alarm or has no such button. Call it where on_action expects to run: from the display server's task
 * with its lock (gui_lock) held. No notification lock is held during on_action; it never waits itself. */
bool notify_alarm_press(uint32_t id, int button);

/* ---- policy ----
 * notify_allowed() is the single place where an app permission plugs in (the sandbox's SBX_NOTIFY); today
 * it allows everything. Mute is the user's switch, stored in the settings registry as "notify.mute.<app>"
 * for the system's own posters and "notify.mute:<app id>" for installed apps (1 = muted), so it is saved with
 * the other settings and any settings UI can list and change it. */
bool notify_allowed(const char *app);
bool notify_muted(const char *app, bool system);             /* in an app, "" asks about the app itself */
int  notify_set_muted(const char *app, bool system, bool muted);     /* 0, or -1 (bad name, settings table full) */
void notify_mute_key(char *key, int max, const char *app, bool system);      /* the settings key of that switch */
void notify_shown_name(char *out, int max, const char *app, bool system);    /* "files", or "app:files" if installed */

/* ---- history ---- */
int  notify_count(void);                                     /* notifications in the history (0..NOTIFY_HISTORY) */
bool notify_get(int index, struct notify_item *out);         /* index 0 = newest */
void notify_clear(void);

/* ---- display server hooks (called only by the compositor task, with its lock held) ----
 * The overlay (bell, toast, history panel) is a layer above the composed scene: the display server paints it
 * over the scene just before pixels go to the screen and takes it off again, so showing or hiding a toast
 * presents only its own rectangle. */
#define NOTIFY_OVERLAY_RECTS  3                              /* the bell, the toast or panel, the stack of live entries */
void notify_set_bell(int x, int y, int w, int h);            /* the slot the top bar reserves for the bell */
void notify_set_inset(int right);                            /* toasts keep this far from the right edge */
void notify_set_full(bool on);                                /* a window covers the screen: only the cards of
                                                             * alarms are shown, and only their buttons act */
bool notify_tick(uint32_t now_ms);                           /* true if the overlay changed; cheap when idle */
uint32_t notify_next_ms(uint32_t now_ms);                    /* until it has something to do by itself */
int  notify_layout(struct display_rect out[NOTIFY_OVERLAY_RECTS]);  /* lay out, return how many rectangles of
                                                                the screen the overlay covers */
void notify_draw(struct gfx_surface *s);                     /* draw it as last laid out, inside s's clip */
/* The bell alone, its slot moved by (-ox, -oy): for a picture of the screen, which must not show the cards */
void notify_paint_bell(struct gfx_surface *s, int ox, int oy);
bool notify_press(int x, int y, int button);                 /* pointer press; true = handled, do not pass it on */
bool notify_scroll(int x, int y, int lines);                 /* wheel; true = handled */
bool notify_covers(int x, int y);                            /* is the toast or the panel there? */
bool notify_hover(int x, int y);                             /* the pointer moved to x, y: true if the hovered item of
                                                                the overlay (bell cell, panel row, button) changed and
                                                                the overlay must be repainted. Optional: the display
                                                                server has a default that returns false */
