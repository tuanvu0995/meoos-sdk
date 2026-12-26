/* Alarm table: reminders that apps register and the system delivers as notifications, so that no app has
 * to run until the moment comes. Design: docs/services-design.md section 17; use: docs/alarms.md.
 *
 * The table and the store belong to the init task (kernel/alarm.c runs every change there, through the
 * request slot of include/service.h); the functions below may be called from any task, not from an
 * interrupt handler. Results are 0 (or a count) or a negative ALARM_E_* value. */
#pragma once
#include <stdint.h>

#define ALARM_KEY_MAX      32   /* bytes with the final 0: 1 to 31 characters, [a-z0-9-] */
#define ALARM_TITLE_MAX    48   /* bytes with the final 0, UTF-8 */
#define ALARM_BODY_MAX     96   /* bytes with the final 0, UTF-8 */
#define ALARM_APP_MAX      32   /* bytes of an app id with the final 0 */
#define ALARM_PER_APP      16   /* entries one app may hold for one user */
#define ALARM_PER_USER     64   /* entries in one user's store */
#define ALARM_ARMED        32   /* entries held in memory, system-wide */
#define ALARM_RING_SECONDS 300  /* a ringing ALERT entry that nobody answers becomes a missed one (planned) */

enum alarm_kind  { ALARM_WALL = 1, ALARM_RELATIVE = 2, ALARM_REPEAT = 3 };
enum alarm_flag  { ALARM_ALERT = 1, ALARM_SOUND = 2 };
enum alarm_state { ALARM_ARMED_ST = 1, ALARM_NO_CLOCK = 2, ALARM_RINGING = 3, ALARM_SNOOZED = 4 };

/* Negative errno values, as the system calls will return them */
#define ALARM_E_PERM   (-1)     /* the caller has no app identity */
#define ALARM_E_NOENT  (-2)     /* no entry with that key */
#define ALARM_E_IO     (-5)     /* the store could not be read or written; nothing was changed */
#define ALARM_E_INVAL  (-22)    /* a field is out of range */
#define ALARM_E_NOSPC  (-28)    /* the app has ALARM_PER_APP entries, or the user ALARM_PER_USER */

/* Where the program that owns an entry comes from. An entry belongs to an app id AND an origin, so a package
 * and a system program with the same id never share entries, and neither inherits the other's. The origin
 * is the kernel's own knowledge of the caller (the loader's rule, proc/exec.c), never an argument of an app. */
enum alarm_origin {
    ALARM_FROM_SYSTEM  = 1,     /* a program of the system image, a shell command, kernel code */
    ALARM_FROM_PACKAGE = 2,     /* /data/apps/<id>/app.elf */
    ALARM_FROM_FILE    = 3,     /* any other program file (its id is derived from its path) */
};

struct alarm {                  /* 192 bytes, little endian, no padding; also the record on disk */
    char     key[ALARM_KEY_MAX];        /* the app's own name for the entry; set replaces an entry with the same key */
    uint8_t  kind;                      /* enum alarm_kind */
    uint8_t  flags;                     /* enum alarm_flag bits; unknown bits are refused */
    uint8_t  weekdays;                  /* REPEAT: bit 0 = Sunday ... bit 6 = Saturday; 0 = once, at the next such time */
    uint8_t  snooze_min;                /* ALERT: minutes that Snooze adds, 1 to 60; 0 = no Snooze action */
    uint16_t minute_of_day;             /* REPEAT: local time, hour * 60 + minute, 0 to 1439 */
    uint8_t  state;                     /* list: enum alarm_state; ignored by set */
    uint8_t  reserved;                  /* 0 */
    uint64_t when;                      /* WALL: UTC seconds. RELATIVE: seconds from now when set.
                                           list: the next fire time in UTC seconds, 0 if not known */
    char     title[ALARM_TITLE_MAX];
    char     body[ALARM_BODY_MAX];
};

/* ---- for an app: the entries of the calling app and the user it runs as.
 * In a program these are the system calls below (user/lib/alarm.c; handlers in proc/sys_alarm.c, which take
 * the app from proc->app_id). Called inside the kernel, where apps are still kernel tasks, they are the
 * functions of kernel/alarm.c and the app is the name of the calling task. ---- */
#define C3_alarm_set      0x1080    /* (const struct alarm *a) */
#define C3_alarm_cancel   0x1081    /* (const char *key) */
#define C3_alarm_list     0x1082    /* (struct alarm *out, max): entries written */
#define C3_alarm_dismiss  0x1083    /* (const char *key, snooze) */
int  alarm_app_set(const struct alarm *a);              /* add, or replace the entry with the same key */
int  alarm_app_cancel(const char *key);
int  alarm_app_list(struct alarm *out, int max);        /* earliest first; returns how many were written */
int  alarm_app_dismiss(const char *key, int snooze);    /* stop (0) or snooze (1) a ringing entry */

/* ---- for the kernel: the same with the identity spelled out. These act for a system program (kernel code
 * and shell commands count as system); the _as forms are for the system call layer, which knows the origin
 * of the calling process. ---- */
int  alarm_set(const char *app_id, int uid, const struct alarm *a);
int  alarm_cancel(const char *app_id, int uid, const char *key);
int  alarm_list(const char *app_id, int uid, struct alarm *out, int max);
int  alarm_dismiss(const char *app_id, int uid, const char *key, int snooze);
int  alarm_set_as(const char *app_id, int origin, int uid, const struct alarm *a);
int  alarm_cancel_as(const char *app_id, int origin, int uid, const char *key);
int  alarm_list_as(const char *app_id, int origin, int uid, struct alarm *out, int max);
int  alarm_dismiss_as(const char *app_id, int origin, int uid, const char *key, int snooze);
/* A package was removed (not upgraded): delete its entries for every user, signed in or not. Entries of a
 * system program with the same id stay. The installer calls it when it finishes a removal (finish_removal()
 * in kernel/pkg.c). Safe to call twice, for an id without entries, and at boot from the init task
 * itself before any service runs (an interrupted removal that pkg_boot() finishes). */
void alarm_app_removed(const char *app_id);
/* Does a program with this id and origin still exist? 1 yes, 0 no, -1 cannot tell now (I/O error). The
 * process layer provides it (proc/sys_alarm.c); without one every system id exists. */
int  alarm_program_exists(const char *app_id, int origin);
/* May this owner's alarm be shown to the user `uid`? The kernel posts it, so the notification permission is
 * asked here and not at a system call. Always true for the system's own programs. */
bool alarm_may_notify(const char *app_id, int origin, int uid);
/* The alarm_* calls above run their work in the init task. Called from the init task itself (a hook that
 * runs during boot or while init serves a request of another kind) they do the work directly instead of
 * posting a request that init would wait for. */
/* The clock was set or the zone changed; safe wherever time_set_us() is. jumped_us: how far the clock was moved, 0
 * for a zone change or when the time was unknown before. Relative entries do not move with it. */
void alarm_clock_changed(int64_t jumped_us);
void alarm_session_start(int uid);      /* a user signed in: report missed entries, arm */
void alarm_session_end(int uid);        /* disarm; the store stays on disk */
void alarm_user_removed(int uid);       /* delete that user's store */

/* ---- for the init task only ---- */
void     alarm_boot(void);              /* arm for root; stands in for alarm_session_start until logins exist */
uint32_t alarm_poll(void);              /* fire what is due; milliseconds until the next one, 0 = none armed */
