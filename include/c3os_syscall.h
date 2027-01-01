/* c3os_syscall.h - the system call interface, shared by the kernel (proc/) and the user library (user/).
 *
 * Calling convention on ARM64: svc #0, number in x8, arguments in x0-x5, result in x0 (negative = -errno).
 * Numbers below 0x1000 are Linux's "generic" numbers (the arm64 table), with Linux's argument layouts, so
 * programs and C libraries written for Linux map onto them. MeoOS's own calls start at 0x1000. */
#pragma once
#include "win_scale.h"
#include <stdint.h>

/* ---- Linux calls that MeoOS implements ---- */
#define SYS_getcwd          17
#define SYS_pselect6        72
#define SYS_eventfd2        19      /* (initial, flags): C3_EFD_* */
#define SYS_dup             23
#define SYS_dup3            24
#define SYS_fcntl           25
#define SYS_ioctl           29
#define SYS_mknodat         33      /* a named pipe or an empty file; no devices */
#define SYS_mkdirat         34
#define SYS_unlinkat        35
#define SYS_symlinkat       36
#define SYS_linkat          37
#define SYS_renameat        38
#define SYS_statfs          43
#define SYS_ftruncate       46
#define SYS_fallocate       47
#define SYS_faccessat       48
#define SYS_chdir           49
#define SYS_fchdir          50
#define SYS_fchmodat        53
#define SYS_fchownat        54
#define SYS_openat          56
#define SYS_utimensat       88
#define SYS_close_range     436
#define SYS_openat2         437
#define SYS_fchmodat2       452
#define SYS_close           57
#define SYS_pipe2           59
#define SYS_getdents64      61
#define SYS_lseek           62
#define SYS_read            63
#define SYS_write           64
#define SYS_readv           65
#define SYS_writev          66
#define SYS_pread64         67
#define SYS_pwrite64        68
#define SYS_preadv          69
#define SYS_pwritev         70
#define SYS_ppoll           73      /* (struct pollfd *, n, const struct timespec *or NULL, sigmask: ignored) */
#define SYS_readlinkat      78
#define SYS_newfstatat      79
#define SYS_fstat           80
#define SYS_sync            81
#define SYS_fsync           82
#define SYS_fdatasync       83
#define SYS_exit            93
#define SYS_exit_group      94
#define SYS_set_tid_address 96
#define SYS_futex           98
#define SYS_set_robust_list 99
#define SYS_sched_setparam  118
#define SYS_sched_setscheduler 119
#define SYS_sched_getscheduler 120
#define SYS_sched_getparam  121
#define SYS_sched_setaffinity 122
#define SYS_sched_getaffinity 123
#define SYS_sched_get_priority_max 125
#define SYS_sched_get_priority_min 126
#define SYS_sched_setattr   274
#define SYS_sched_getattr   275
#define SYS_sigaltstack     132
#define SYS_clone           220
#define SYS_execve          221
#define SYS_nanosleep       101
#define SYS_clock_gettime   113
#define SYS_clock_getres    114
#define SYS_clock_nanosleep 115
#define SYS_sched_yield     124
#define SYS_kill            129
#define SYS_tkill           130
#define SYS_tgkill          131
#define SYS_rt_sigaction    134
#define SYS_rt_sigprocmask  135
#define SYS_setpriority     140
#define SYS_getpriority     141
#define SYS_uname           160
#define SYS_getrlimit       163
#define SYS_umask           166
#define SYS_gettimeofday    169
#define SYS_getpid          172
#define SYS_getppid         173
#define SYS_getuid          174
#define SYS_geteuid         175
#define SYS_getgid          176
#define SYS_getegid         177
#define SYS_gettid          178
#define SYS_sysinfo         179
#define SYS_brk             214
#define SYS_munmap          215
#define SYS_mremap          216
#define SYS_mmap            222
#define SYS_mprotect        226
#define SYS_msync           227
#define SYS_madvise         233
#define SYS_wait4           260
#define SYS_prlimit64       261
#define SYS_renameat2       276
#define SYS_getrandom       278

/* ---- MeoOS calls ---- (0x1000-0x103F: process layer; 0x1040+ are handed out to other subsystems) */
#define C3_BASE             0x1000
#define C3_batch            0x1000  /* (struct c3_call *calls, n): run n calls with one trap; returns how many ran */
#define C3_launch           0x1001  /* (const char *command_line): start an app; returns its pid */
#define C3_log              0x1002  /* (const char *text, n): one line in the system log, under the caller's app id.
                                       Always 0, also for a line dropped by the rate limit (apps: 32 at once,
                                       then 8 per second): logging never becomes an error path of an app */
#define C3_app_ctl          0x1003  /* (op, arg): C3_APP_* below */
#define C3_getchar          0x1004  /* (): one raw key from the terminal, -1 if there is none to wait for */
#define C3_time_format      0x1005  /* (char *out, n, uint32_t utc_seconds, utc): the kernel knows the time zone */
#define C3_readdir          0x1006  /* (fd, struct vdirent64 *out, max): as C3_readdir2 with the record of interface 1,
                                       whose name has 64 bytes: an entry with a longer name is left out. For programs
                                       built before names of 255 bytes */
#define C3_readdir2         0x100B  /* (fd, struct vdirent *out, max): whole entries with size and mode; count, 0 at the end */
#define C3_set_tls          0x1007  /* (value): the thread pointer of the calling thread (TPIDR_EL0 on ARM64, where a
                                       program may also write the register itself) */
#define C3_task_kill_serial 0x1008  /* (pid, serial): as kill(2), but only the task that has this serial (/proc/tasks);
                                       -ESRCH when the pid names another task by now */
#define C3_spawn            0x1009  /* (const struct c3_spawn *req, size): start a program; returns its pid. System
                                       apps: any program. An installed app: a helper of its own package
                                       (docs/helpers.md) */
#define C3_win_fd           0x100A  /* (): a descriptor that ppoll() finds readable while one of the caller's windows
                                       has an event or is gone (then C3_win_wait with timeout 0 says which) */
#define C3_win_take_open    0x1033  /* (char *out, max): the argument of a WIN_EV_OPEN, as win_take_open(); its length,
                                       0 none, -ERANGE */
#define C3_win_set_document 0x1034  /* (id, const char *path): the file the window shows ("" none), absolute */
#define C3_win_capture      0x1035  /* (const struct win_capture_req *req, void *dst, pitch, w, h, struct win_capture_info
                                       *out): as win_capture(); 0, or -EACCES (not allowed), -EBUSY (locked, or a
                                       password is asked), -EAGAIN, -ENOENT (no such target), -ERANGE (size), -EINVAL,
                                       -ENOMEM, -ENODEV */
#define C3_win_capture_targets 0x1036 /* (struct win_capture_target *out, max): their number, or as C3_win_capture */
#define C3_win_create       0x1010  /* (const char *title, w, h, struct c3_surface *out): window id */
#define C3_win_close        0x1011  /* (id) */
#define C3_win_present      0x1012  /* (id) */
#define C3_win_wait         0x1013  /* (id, struct win_event *ev, max, timeout_ms, flags): events copied; flags 1 = present first */
#define C3_win_set_title    0x1014  /* (id, const char *title) */
#define C3_win_set_menus    0x1015  /* (id, const char *spec) */
#define C3_win_surface      0x1018  /* (id, struct c3_surface *out): the current pixels (again after WIN_EV_RESIZE) */
#define C3_win_ctl          0x1019  /* (id, op, arg, arg2): 1 = the app handles WIN_EV_RESIZE, the window may be maximized;
                                       2 = what has the keyboard focus inside the window (arg: WIN_TEXT_*);
                                       3 = win_begin_move; 4 = win_resize (arg: w, arg2: h);
                                       5 = win_get_rect (arg: struct win_rect *out), returns 1 when the window is minimized;
                                       6 = returns the WIN_PTR_* bits (what is known about the pointer devices);
                                       7 = win_set_trusted (-EPERM unless the caller is a system program);
                                       8 = win_set_over (arg: the window of the caller that this question belongs to, or the
                                       one named in c3_spawn.over_win by the program that started the caller);
                                       9 = win_raise (-EPERM when it is refused);
                                       10 = win_set_min_size (arg: w, arg2: h);
                                       11 = win_present_rect (arg: x, arg2: y, then w and h): only this part changed;
                                       12 = returns 1 when the window is minimized, else 0;
                                       13 = win_hold_close (arg: const char *text);
                                       14 = win_set_no_capture (arg: 1 or 0);
                                       15 = win_set_cursor (arg: enum win_cursor),
                                       16 = win_set_recording (arg: 1 or 0; system programs only),
                                       17 = win_hide_pointer (full screen only);
                                       18 = win_set_tabs_width (arg: pixels; a window made with WIN_F_TITLE_TABS);
                                       19 = win_request_frame (arg: x, arg2: y, then w and h): the serial,
                                       20 = win_buffer_add, 21 = win_back (arg: struct c3_surface *out): generation,
                                       22 = win_flip (arg: generation, arg2: const struct win_rect *): the serial,
                                       23 = win_buffer_drop, 24 = win_frame_taken (arg: serial, arg2: longest wait, us): 1 or 0,
                                       25 = win_set_pointer_lock (arg: on),
                                       26 = win_gpu_attach (arg: const struct win_gpu_buffer *): the slot,
                                       27 = win_gpu_present (arg: const struct win_gpu_frame *): the serial,
                                       28 = win_gpu_detach (arg: slot, -1: all) */
#define C3_win_create_ex    0x101F  /* (const struct win_opts *opts, struct c3_surface *out): window id; -EINVAL for a
                                       size outside WIN_OPTS_MIN..WIN_OPTS_MAX, an unknown flag or option */
#define C3_clip_has         0x100C  /* (): 1 there is text to paste, 0 none, or -EACCES (not the focused app); no
                                       permission, unlike C3_clip_get and C3_clip_size outside a paste */
#define C3_drop_gpu         0x100D  /* (): the calling process, and every process it starts from now on, never
                                       opens /dev/gpu0 or maps a GPU buffer again; 0, also when it was so already.
                                       -EBUSY with more than one thread, or while it holds a GPU, buffer or fence
                                       descriptor or a GPU mapping (docs/gpu-device.md, "Giving up the GPU") */
#define C3_clip_set         0x1016  /* (const char *text, n): 0, or -EACCES (not the focused app, too large, not UTF-8) */
#define C3_clip_get         0x1017  /* (char *out, max): bytes copied, or -EACCES (not the focused app) */
#define C3_clip_size        0x101A  /* (): bytes of text on the clipboard, or -EACCES */
#define C3_notify_post      0x101B  /* (const char *title, title_len, const char *body, body_len, kind): NOTIFY_*
                                       (notify.h), or -EACCES without the Notifications permission (the library
                                       answers NOTIFY_DENIED); kind is enum notify_kind, anything else = info */
#define C3_clip_set_secret  0x101C  /* (const char *text, n, ttl_ms): as C3_clip_set, removed by the system after ttl_ms */
#define C3_clip_clear_own   0x101D  /* (): remove the secret this app put there; 1 removed, 0 it was gone already */
#define C3_notify_ctl       0x101E  /* (op, a, b): C3_NOTIFY_* below */
#define C3_setting_get_int  0x1020  /* (const char *key, def) */
#define C3_setting_get_str  0x1021  /* (const char *key, char *out, max) */
#define C3_setting_set_int  0x1022  /* (const char *key, value) */
#define C3_setting_set_str  0x1023  /* (const char *key, const char *value) */
#define C3_settings_ctl     0x1024  /* (op, ...): 0 flush (settings write); 1 reset to defaults (system);
                                       2 (index, char *key, max): the index-th key the caller may read, -ENOENT
                                       past the last one */
#define C3_setting_changed  0x1025  /* (const char *key): version at which the key last changed */
#ifdef C3OS_TEST
#define C3_test_text        0x10FE  /* (x, y, w, h, const char *text, n): TEST=1 builds only, see gui/test_hooks.c */
#endif
#define C3_tz_table         0x1038  /* (void *out, max): the time zone table of the system image (include/tz.h): copies
                                       at most max bytes, returns the size of the whole table. No permission: it is
                                       public data, the same in every system. 0x1035-0x1037: screen capture */
#define C3_win_list         0x1039  /* (struct win_list_item *out, max): as win_list(); permission "windows" */
#define C3_win_list_icon    0x103A  /* (id, void *out, max): as win_list_icon(); permission "windows" */
#define C3_win_thumbnail    0x103B  /* (id, uint32_t *pixels, max bytes, int size[2]): as win_thumbnail();
                                       permissions "windows" and "window-thumbnails" */
#define C3_app_list_abi10   0x103C  /* C3_app_list as programs built for ABI 10 and older call it: a struct win_app
                                       whose icon[] holds APPICON_V2_BYTES; an icon of format 3 is left out */
#define C3_win_set_fullscreen 0x103D  /* (id, on): as win_set_fullscreen(); 0 or -errno */
#define C3_win_work_area    0x103E  /* (struct win_rect *out): as win_work_area(); 0 or -EFAULT */
#define C3_show_in_files    0x103F  /* (int fd): open Files at this open folder, or at the folder of this open file with
                                       the file selected (docs/sandbox-design.md, "Show in Files"). The caller may
                                       read its path without a question; only while a window of the caller has the
                                       focus and within a second of a real click or key press in it, once for each;
                                       not while the screen is locked or a question of the system is up. 0, or
                                       -EACCES for every refusal */
#define C3_sys_ctl          0x1030  /* (op, a, b): C3_SYS_* below; needs the "system" permission */
#define C3_win_wait_any     0x1032  /* (const int *ids, n, timeout_ms): a window of the list that has an event or is
                                       gone, 0 on timeout; own windows only (-ENOENT), n 1..8 (-EINVAL) */
#define C3_update           0x1031  /* (op, arg): C3_UPDATE_* below, the app interface of include/update.h */
#define C3_sbx_restrict     0x105B  /* (level): the caller gives up, for good, all but what proc/restrict.c leaves a
                                       process of that level (docs/sandbox-design.md, "Restricted processes"). The
                                       one level a program may ask for is C3_RESTRICT_PLAYER. 0 (also when it is
                                       restricted that way already), -EINVAL another level, -EBUSY a descriptor is
                                       open that it may not keep (then nothing changes) */
#define C3_app_exists       0x105C  /* (const char *name): 1 when there is a program of this name to launch; system apps only */
#define C3_RESTRICT_PLAYER  2
#define C3_realpath         0x105D  /* (const char *path, char *out, max, flags): the absolute path of an existing
                                     * file with no symbolic link in it, after the check of an open for reading
                                     * (flags C3_REALPATH_WRITE: for writing). Returns the bytes written with the
                                     * final 0; -ERANGE: max is too small */
#define C3_REALPATH_WRITE   1u
#define C3_test_object      0x10F0  /* kernels built with TESTS=1 only (proc/proc_test.c): (0) map a test object of two
                                       pages whose page() sleeps, returns its address; (1) references on it;
                                       (2) pages asked for; (3) other threads of the caller that sleep while they
                                       hold pages of its memory (user_pin);
                                       (4) map it so that it may never be written */
#define C3_trash            0x10A0  /* (const char *path): move the item to the Trash of its volume (docs/trash.md):
                                       0, -ENOENT, -EACCES (refused or not allowed), -EROFS (no usable trash
                                       there), -ENOSPC. 0x10A1-0x10A3 are kept for the Trash. */

/* Drag and drop (include/win.h, "Drag and drop"): block 0x1100-0x110F */
#define C3_win_drag_begin   0x1100  /* (id, const struct win_drag_desc *): 0, -ENOENT not the caller's window, -EINVAL a
                                       bad description, -EPERM refused */
#define C3_win_drag_answer  0x1101  /* (id, op, word): 0, -ENOENT not the caller's window, -EINVAL refused */
#define C3_win_drag_take    0x1102  /* (token, void *out, max): as win_drag_take(); -ENOENT no such token */
#define C3_win_drag_open    0x1103  /* (token, index): a read-only descriptor, or -errno */
#define C3_win_drag_peek    0x1104  /* (serial, void *out, max): as win_drag_peek(); -EPERM refused */

/* Hand-off between apps (include/handoff.h): block 0x1110-0x111F */
#define C3_handoff          0x1110  /* (const struct c3_handoff *): as handoff_send() */
#define C3_handoff_take     0x1111  /* (struct c3_handoff_item *out, void *data, max): as handoff_take() */

/* The Open dialog for sandboxed apps (include/filepick.h): block 0x1140-0x114F */
#define C3_file_pick        0x1140  /* (win, const struct c3_file_pick *, 0) as file_pick(); (win, NULL, request) cancels */
#define C3_file_pick_take   0x1141  /* (win, struct c3_file_picked *): as file_pick_take() */
#define C3_file_pick_answer 0x1142  /* (fd or -1, path or NULL, replace): the chooser started for the request only */
#define C3_file_pick_info   0x1143  /* (struct c3_file_pick_info *): the same */
#define C3_file_pick_attach 0x1144  /* (win): the same */
#define C3_file_pick_commit 0x1145  /* (fd, keep): as file_pick_commit() (keep 1) and file_pick_discard() (0) */

/* The calls that hand out app icons, since ABI 11, where an icon became larger. The numbers they had before
 * (C3_app_list_abi10, C3_pkg_*_abi10 in pkg.h) stay for programs built earlier and never write more than such a
 * program has room for (docs/app-kernel-split.md, "Old programs"). */
#define C3_app_list         0x1130  /* (index, struct win_app *out): as win_app_list_at(); system apps only */
/* 0x1131-0x1133: C3_pkg_install, C3_pkg_icon and C3_pkg_progress (pkg.h) */

/* C3_spawn. The child gets exactly the listed descriptors; 0, 1 and 2 that are not listed read as empty and
 * discard what is written. */
#define C3_SPAWN_FDS    16          /* entries of fds */
#define C3_SPAWN_ENVC   32          /* environment strings ... */
#define C3_SPAWN_ENVB   4096        /* ... and their bytes, terminators included */
#define C3_SPAWN_CHILDREN 16        /* children of one process, running and ended but not yet waited for */
#define C3_SPAWN_CHILDREN_MANY 64   /* ... of a system program or one with the developer mark: builds run many */
/* c3_spawn.flags. NO_PERMS: the child has no permission at all and is never asked about one. It can compute and
 * use the descriptors it was given (the terminal cannot be one: -EINVAL); every system call outside proc/restrict.c
 * fails with -EPERM. The child cannot clear this. For helpers that read files nobody should trust. */
#define C3_SPAWN_NO_PERMS 1u
/* The rights mask (docs/helpers.md): each flag takes away a group of calls for good, and the child's own children
 * inherit it. A masked process has only the calls proc/restrict.c lists for it. */
#define C3_SPAWN_NO_FILES   2u      /* no path: open, list, make, rename, remove */
#define C3_SPAWN_NO_NET     4u      /* no socket, no resolver */
#define C3_SPAWN_NO_WINDOWS 8u      /* no window, clipboard or setting */
#define C3_SPAWN_NO_SPAWN   16u     /* no C3_spawn */
#define C3_SPAWN_MASK       (C3_SPAWN_NO_FILES | C3_SPAWN_NO_NET | C3_SPAWN_NO_WINDOWS | C3_SPAWN_NO_SPAWN)
#define C3_SPAWN_APP_HELPERS 24     /* processes one installed app has made for one user, by whatever call, ended and
                                       not yet waited for included */
#define C3_SPAWN_SLOT_RESERVE 24    /* free task slots that installed apps and developer programs cannot take */
struct c3_spawn_fd { int32_t parent_fd, child_fd; };
struct c3_spawn {
    const char *program;            /* name or path of a program, never a shell line */
    const char *const *argv;        /* ends with NULL; argv[0] is the program's name for itself */
    const char *const *envp;        /* ends with NULL, or NULL. PATH is added when missing; USER, HOME,
                                       C3_APPDATA and XDG_CACHE_HOME are always the system's */
    const struct c3_spawn_fd *fds;
    const char *cwd;                /* NULL: the caller's */
    const char *label;              /* NULL, or up to 15 characters of a-z, 0-9 and '-' */
    uint32_t fd_count;
    uint32_t mem_max_kb;            /* 0: no limit of its own */
    uint32_t flags;                 /* C3_SPAWN_* */
    uint32_t over_win;              /* 0, or a window of the caller: the child may put one window of its own over it
                                       (C3_win_ctl 8), e.g. the file chooser */
    int32_t group;                  /* process group: 0 the caller's, C3_SPAWN_NEW_GROUP one the child leads, or a
                                       group of the caller's own to join (-EPERM). Older requests end before it */
};
#define C3_SPAWN_NEW_GROUP (-1)

/* eventfd2 */
#define C3_EFD_SEMAPHORE 1
#define C3_EFD_NONBLOCK  04000
#define C3_EFD_CLOEXEC   02000000

/* wait4 */
#define C3_WNOHANG 1
#define C3_O_NONBLOCK 04000         /* pipe2 and F_SETFL (Linux's value) */

enum { C3_APP_BACKGROUND = 1, C3_APP_IN_BACKGROUND, C3_APP_RAW, C3_APP_KEY_PRESSED, C3_APP_INPUT_ENDED };
/* C3_notify_ctl. GET and SET_MUTED are for system apps (the history shows what other apps posted); MUTED about
 * another app than the caller is, too. "system" goes with every name: 1 = the system or a program of its image,
 * 0 = an installed app (include/notify.h) */
enum { C3_NOTIFY_GET = 1,           /* (index, struct notify_item *out): 1 = filled in, 0 = no such entry */
       C3_NOTIFY_MUTED,             /* (const char *app, system): 1 = the user switched this app's notifications off.
                                       NULL or "" asks about the calling app itself ("system" is ignored) */
       C3_NOTIFY_SET_MUTED };       /* (const char *app, muted, system): 0 or -EINVAL */
/* C3_update. APPLY and RESTART are for system apps. APPLY needs an administrator's consent (include/update.h);
 * RESTART is allowed to root and to the user at the unlocked screen */
enum { C3_UPDATE_INFO = 1,          /* (struct update_info *out) */
       C3_UPDATE_PROGRESS,          /* (struct update_progress *out) */
       C3_UPDATE_APPLY,             /* (const char *path): update_apply_start() */
       C3_UPDATE_RESTART };         /* (): update_restart() */
enum { C3_SYS_SET_TIME_LOCAL = 1, C3_SYS_USER_ADD, C3_SYS_USER_PASSWORD, C3_SYS_TZ_RELOAD, C3_SYS_POWEROFF, C3_SYS_REBOOT,
       C3_SYS_USER_DELETE, C3_SYS_USER_ADMIN,
                                /* 9 is not used: it was the zone table, now C3_tz_table */
       C3_SYS_USER_CREATE = 10,
       C3_SYS_USER_FULL_NAME = 11, C3_SYS_USER_AUTOLOGIN = 13,
       C3_SYS_USER_PICTURE = 14,
       C3_SYS_END_REQUEST = 12,
       C3_SYS_USER_PICTURE_IMAGE = 15,    /* (name, AVATAR_OWN_BYTES of pixels) */
       C3_SYS_TIME_SYNC = 16,             /* (now): ask the time server now if now != 0; returns TIME_SYNC_* */
       C3_SYS_TIME_SERVER = 17 };         /* (const char *server): write /etc/ntp.conf and ask it */
/* What the last run of the time synchronisation came to */
enum { TIME_SYNC_IDLE, TIME_SYNC_RUNNING, TIME_SYNC_OK, TIME_SYNC_FAILED };
/* C3_SYS_END_REQUEST (restart): as POWEROFF and REBOOT, but the apps and the person are asked first */

/* One entry of C3_batch. The kernel fills in result. A batch stops at the first failing call when
 * C3_BATCH_STOP is set in flags. */
struct c3_call { uint64_t nr; uint64_t arg[6]; int64_t result; uint64_t flags; };
#define C3_BATCH_STOP 1
#define C3_BATCH_MAX  64

/* A window's pixels, mapped into the process: the app draws here, the display server reads the same pages. */
struct c3_surface { uint64_t px; int32_t w, h, stride, id; };
/* C3_win_surface_scaled: s.w, s.h and s.stride are real pixels, scale the percent, w and h the logical client
 * size. For any window: one without WIN_F_REAL_PIXELS has scale 100. */
struct c3_surface_scaled { struct c3_surface s; int32_t scale, w, h; };
#define C3_win_surface_scaled C3_WIN_SURFACE_SCALED_NR  /* (id, struct c3_surface_scaled *out): as C3_win_surface */
#define C3_ui_scale_prepare   C3_UI_SCALE_PREPARE_NR    /* (percent): 0, or -ENOMEM (docs/ui-scale.md) */

/* One page that every process can read at C3_SYSPAGE (arch/<arch>/abi.h): what an app would otherwise ask the kernel for again
 * and again. Reading it costs nothing. The kernel keeps it up to date. */
#define C3_SYSPAGE_MAGIC 0x53593343u        /* "C3YS" */
struct c3_font_info { uint64_t glyphs, bits; int32_t count, ascent, descent, advance; };
struct c3_syspage {
    uint32_t magic, abi;
    uint64_t timer_hz;                      /* frequency of the CPU counter (CNTVCT_EL0 on ARM64) */
    volatile int64_t  realtime_offset_us;   /* UTC = uptime + this; valid when clock_known */
    volatile uint32_t clock_known;
    volatile uint32_t settings_version;     /* changes whenever a setting changes */
    uint32_t reserved;
    int32_t  screen_w, screen_h;
    uint32_t gui;                           /* a display server is running */
    struct c3_font_info fonts[5];           /* the shared font atlas (user addresses) */
    /* The atlases and icon masks of the interface sizes 90, 125 and 150 % (include/gfx.h): unpacked by the
     * first read (proc/atlas.c). Added at the end: a program built before does not read them, and zeros mean
     * there are none. */
    struct c3_font_info scaled[3][5];
    uint64_t icons_scaled;                  /* user address of the icon masks */
    uint32_t atlas_failed;                  /* blocks that could not be unpacked (gfx_atlas_failed, gfx.h) */
    volatile uint32_t ui_scale;             /* the interface size in effect, percent (docs/ui-scale.md) */
    uint64_t appicons;                      /* the icon art, struct appicon_art (include/appicon.h); 0: none.
                                             * Added at the end, as above. */
};

/* Driver modules (docs/missing-drivers.md): system apps with the "system" permission only, never a confined process.
 * Both take effect at the next start and need an administrator's consent (include/session.h) unless root asks.
 * 0, or -errno: -EPERM with the reason as a text in `why` (max bytes with its NUL; may be NULL), -ENOSYS: this
 * kernel has no modules. */
#define C3_driver_install   0x10B4  /* (const char *path, char *why, max, const char *repo) */
#define C3_driver_remove    0x10B5  /* (const char *name, char *why, max) */
/* Device firmware (docs/firmware.md): keep the file at path as /data/firmware/name. For a caller that is not root
 * an administrator's consent "firmware-install" to these bytes and this name; only root removes. */
#define C3_firmware_install 0x10BA  /* (const char *path, const char *name, char *why, max) */
#define C3_firmware_remove  0x10BB  /* (const char *name, char *why, max) */
/* repo: the id of the added repository the file comes from, whose signers then count too; NULL: the vendor's only */
int c3_firmware_install(const char *path, const char *name, char *why, int max);
int c3_firmware_remove(const char *name, char *why, int max);
int c3_driver_install(const char *path, const char *repo, char *why, int max);
int c3_driver_remove(const char *name, char *why, int max);
/* The driver repository of MeoOS: its address ("" = this build has none) and the key that signs
 * its driver list. Set by the build (DRIVER_REPO, DRIVER_REPO_PUBKEY). In the C library, not in the kernel. */
extern const char driver_repo_url[];
extern const uint8_t driver_repo_key[32];

/* errno values (Linux's) */
#define C3_EPERM 1
#define C3_ENOENT 2
#define C3_ESRCH 3
#define C3_EINTR 4
#define C3_EIO 5
#define C3_ENXIO 6
#define C3_E2BIG 7
#define C3_ENOEXEC 8
#define C3_EBADF 9
#define C3_ECHILD 10
#define C3_EAGAIN 11
#define C3_ENOMEM 12
#define C3_EACCES 13
#define C3_EFAULT 14
#define C3_EBUSY 16
#define C3_EEXIST 17
#define C3_EXDEV 18
#define C3_ENODEV 19
#define C3_ENOTDIR 20
#define C3_EISDIR 21
#define C3_EINVAL 22
#define C3_EMFILE 24
#define C3_ENOTTY 25
#define C3_EFBIG 27
#define C3_ENOSPC 28
#define C3_ESPIPE 29
#define C3_EPIPE 32
#define C3_ERANGE 34
#define C3_ETIME 62
#define C3_ELOOP 40
#define C3_ENAMETOOLONG 36
#define C3_ENOSYS 38
#define C3_EOPNOTSUPP 95
#define C3_ETIMEDOUT 110
#define C3_ECANCELED 125
