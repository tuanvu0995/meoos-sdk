/* sandbox.h - the permission sandbox for installed apps (see docs/sandbox-design.md).
 *
 * Every app carries a manifest that names it and lists the permissions it may ever ask for. The kernel keeps
 * one grant mask per app; the user switches the bits in System Settings > Privacy, or answers the
 * prompt that appears the first time an app uses a permission. Apps that ship in the read-only system image
 * are not sandboxed: every check answers "allowed" for them.
 *
 * Checks happen in one place, the system call gate: proc/syscall.c calls the hooks of include/perm.h
 * (perm_check, perm_check_path, ...), which kernel/sandbox.c implements on top of this API. Names here start
 * with sbx_/SBX_ so they do not collide with the gate's.
 *
 * The identity of the caller always comes from the kernel's own record of the process, never from the app.
 *
 * Three audiences share this header: the kernel, the C library for apps (user/lib/sandbox.c provides the
 * functions marked [app] on top of the system calls at the end), and the host tests. */
#pragma once
#include <stdint.h>
#include <stdbool.h>
#include <stddef.h>
#include "app_origin.h"

/* The numbers are part of the manifest and grant-store formats: append only, never renumber. */
enum sbx_perm {
    SBX_FILES_DOCUMENTS = 0,   /* <home>/Documents */
    SBX_FILES_ALL       = 1,   /* every file the Unix permission bits allow */
    SBX_NETWORK         = 2,
    SBX_CLIPBOARD       = 3,   /* read the clipboard (the focused app may always write to it) */
    SBX_LAUNCH          = 4,   /* start other apps */
    SBX_SETTINGS        = 5,   /* change system settings */
    SBX_SCREEN          = 6,   /* see the screen outside its own windows */
    SBX_INPUT           = 7,   /* see keys and pointer while it does not have the focus */
    SBX_NOTIFY          = 8,
    SBX_CAMERA          = 9,
    SBX_MICROPHONE      = 10,
    SBX_KEYCHAIN_OTHERS = 11,  /* ask the keychain app for a secret that another app stored (it still asks the user each time) */
    SBX_FILES_DOWNLOADS = 12,  /* <home>/Downloads */
    SBX_FILES_DESKTOP   = 13,  /* <home>/Desktop */
    SBX_BACKGROUND      = 14,  /* keep background tasks registered with the service manager (bit 0x4000) */
    SBX_NET_LISTEN      = 15,  /* accept incoming network connections (bit 0x8000); restricted */
    SBX_DEV_INSTALL     = 16,  /* install development builds (bit 0x10000); restricted */
    SBX_JIT             = 17,  /* run code created while running (bit 0x20000); see "the jit declaration" below */
    SBX_WINDOWS         = 18,  /* see which windows are open (bit 0x40000): no titles, no content */
    SBX_WINDOW_THUMBNAILS = 19, /* small pictures of the listed windows (bit 0x80000); needs SBX_WINDOWS too */
    SBX_GPU             = 20,  /* use the GPU (/dev/gpu0) (bit 0x100000) */
    SBX_CONTACTS        = 21,  /* read <home>/.appdata/contacts (bit 0x200000), docs/handoff.md */
    SBX_COUNT
};
/* Permissions that an app has by declaring them, until the user says no. The one switch: without a bit here the
 * app is asked at the first use. */
#define SBX_GRANTED_BY_DECLARING (SBX_BIT(SBX_GPU))
/* Restricted permissions: only an app of the OS vendor (APP_ORIGIN_FIRST_PARTY) or the system may hold them,
 * and only if its manifest declares them. A third-party app is never asked about them and never granted them,
 * whatever its manifest says. */
#define SBX_RESTRICTED (SBX_BIT(SBX_INPUT) | SBX_BIT(SBX_DEV_INSTALL))
/* A question about one port (SBX_NET_LISTEN): which, and whether any source may connect. 0: no port. */
#define SBX_PORT_DETAIL(port, proto, any) ((uint32_t)(port) | (uint32_t)(proto) << 16 | (uint32_t)((any) != 0) << 24)
#define SBX_DETAIL_PORT(d)   ((uint16_t)(d))
#define SBX_DETAIL_PROTO(d)  ((uint8_t)((d) >> 16))
#define SBX_DETAIL_ANY(d)    (((d) >> 24 & 1) != 0)

/* Where an app comes from: enum app_origin (include/app_origin.h, shared with the installer). Decided by the
 * kernel from facts only (where the program was loaded from, whose signature the installer verified), never
 * from the manifest. SYSTEM: in the read-only system image, not sandboxed. FIRST_PARTY: an installed package
 * signed with the OS vendor's key, sandboxed, may hold restricted permissions. THIRD_PARTY: everything else
 * (other packages, development builds, loose programs, anything unknown). */
#define SBX_BIT(p)   (1u << (p))
#define SBX_ALL_BITS ((1u << SBX_COUNT) - 1)

enum { SBX_DENY = 0, SBX_ALLOW = 1, SBX_ASK = 2 };       /* SBX_ASK: the user has not decided yet */

#define SBX_APP_SYSTEM  (-1)   /* handle of everything that is not sandboxed: kernel, shell, system apps */
#define SBX_APP_NONE    (-2)   /* a sandboxed caller the table has no room for: everything is denied */
/* Slots of the app table: every program of the system image (about 30, about 60 in a test image), PKG_MAX_APPS
 * installed packages, and the programs run by path that run now or have a decision. About 100 bytes a slot. */
#define SBX_MAX_APPS    128
#define SBX_MAX_GRANTS  128    /* (user, app) pairs with a decision */

struct sbx_desc {
    const char *key;            /* stable name without dots: "documents" */
    const char *title;          /* "Documents" */
    const char *detail;         /* one sentence for Settings and the prompt: "read and change files in your home folder" */
    uint8_t     live;           /* 1 = the kernel enforces it today; 0 = reserved, there is nothing to guard yet */
};
const struct sbx_desc *sbx_describe(int perm);            /* [app] NULL if out of range */
int sbx_by_key(const char *key);                           /* [app] permission number, or -1 */

/* ---- manifest: what an app asks for. 16 bytes, little endian ----
 * It travels as the descriptor of an ELF note: owner "c3os", type SBX_NOTE_TYPE (the loader hands the kernel the
 * app's PT_NOTE bytes). It deliberately carries no name and no id: an app's identity is where the kernel loaded
 * it from (the folder /data/apps/<id>, or the system image), never something the app says about itself. */
#define SBX_NOTE_TYPE          1
#define SBX_NOTE_OWNER         "c3os"
#define SBX_NOTE_SIZE          36            /* 12-byte note header + "c3os\0" padded to 8 + 16-byte manifest */
#define SBX_MANIFEST_VERSION   1

/* The app may run more than once per user; without it, launching a running app brings it forward (docs/apps.md).
 * It asks for no permission. */
#define SBX_FLAG_MULTI_INSTANCE 1u
#define SBX_FLAGS_KNOWN         SBX_FLAG_MULTI_INSTANCE

struct sbx_manifest {
    uint16_t version;           /* SBX_MANIFEST_VERSION */
    uint16_t size;              /* 16; a later version may append fields */
    uint32_t request;           /* SBX_BIT()s the app may ask for; anything else is refused without asking */
    uint32_t flags;             /* SBX_FLAG_* */
    uint32_t reserved;          /* 0 */
};

enum { SBX_E_SIZE = -1, SBX_E_VERSION = -2, SBX_E_BITS = -3, SBX_E_ID = -4, SBX_E_NAME = -5, SBX_E_FULL = -6,
       SBX_E_NONE = -7,
       SBX_E_FILE = -8,
       SBX_E_AGAIN = -9 };      /* a table operation stopped because its listener has no room for more reports
                                   of a change (sbx_core_change_room): pass them on and call again */       /* a program file that cannot be read or is not well formed (kernel/sandbox.c) */
/* The one parser for the format (kernel, installer, Settings): no allocation, no kernel dependencies. */
int sbx_manifest_parse(const void *blob, size_t len, struct sbx_manifest *out);    /* 0, or a SBX_E_* code */
/* Look for the manifest in a block of ELF notes (the bytes of a PT_NOTE segment).
 * 0 = found and valid, SBX_E_NONE = the app has no manifest (it then may ask for nothing), else a SBX_E_* code. */
int sbx_note_find(const void *notes, size_t len, struct sbx_manifest *out);
bool sbx_setting_key_ok(const char *key);                   /* may a sandboxed app read (and, with the permission, change) this setting? */
bool sbx_launch_name(const char *line, char *name, size_t max);   /* a launch request of a sandboxed app: one program name only */
/* Look for the manifest in a program file (ELF64). rd reads n bytes at offset off: 0, or non-zero if they are
 * not all there. scratch: work space for one note segment (SBX_NOTE_SEGMENT_MAX is what the loader accepts).
 *   0             found and valid
 *   SBX_E_NONE    a well-formed program without a manifest: it declares nothing
 *   SBX_E_FILE    cannot be read, cut short, or not a program
 *   other SBX_E_* the manifest note is malformed (SBX_E_SIZE also for a note segment larger than scratch) */
typedef int (*sbx_read_fn)(void *ctx, uint64_t off, void *buf, uint32_t n);
#define SBX_NOTE_SEGMENT_MAX 1056
int sbx_elf_manifest(sbx_read_fn rd, void *ctx, uint8_t *scratch, size_t scratch_len, struct sbx_manifest *out);
bool sbx_multi_instance(const char *app_id);   /* kernel only, installed apps: from the table, no file is read */
bool sbx_id_ok(const char *id);                             /* [a-z0-9-]{1,31}, no leading dash: safe as a folder name */

/* ---- the jit declaration: which programs of a package may run code they create while running ----
 * The package file SBX_JIT_FILE, made by tools/c3pkg.py from the "jit" key of package.conf: one program per line,
 * "app.elf" or "libexec/<name>", each ended by a newline. It is covered by the package signature. A manifest note
 * cannot grant this: SBX_BIT(SBX_JIT) in a note is ignored, and only sbx_core_jit() opens the permission.
 * The vendor's apps start allowed, everybody else's undecided. Both functions take the whole file; a file with
 * anything wrong in it declares nothing. */
#define SBX_JIT_FILE  "app.jit"
#define SBX_JIT_BYTES 4800                  /* room for app.elf, 32 own helpers and 32 of libraries */
bool sbx_jit_declares(const char *text, size_t len);
/* Is exe (the path the loader resolved) exactly one of the listed programs of the installed app `id`? */
bool sbx_jit_listed(const char *text, size_t len, const char *id, const char *exe);
/* A helper of the library `lib`, run by an app: true only if exe is <lib>'s libexec/<name>, the app's own list
 * has "<lib>:libexec/<name>" and the library's list has "libexec/<name>". */
bool sbx_jit_listed_dep(const char *app_text, size_t app_len, const char *lib_text, size_t lib_len, const char *lib,
                        const char *exe);

/* ---- shared libraries (docs/packages.md, "Dependencies") ---- */
#define SBX_DEPS_MAX 4                      /* libraries of one app */
/* Is abs the folder of the installed package `id`, or something below it? abs is normalized. */
bool sbx_package_path(const char *abs, const char *id);
/* The name of the helper if abs is directly in the libexec/ folder of package `id`, or NULL */
const char *sbx_package_helper(const char *abs, const char *id);
/* The id of the package whose folder abs is or lies in, written to id (max bytes). Says nothing about whether
 * such a package is installed. */
bool   sbx_package_of(const char *abs, char *id, size_t max);

/* ---- folders: the one place that knows where a user's folders are ----
 * SBX_DIR_OWN is the app's private data folder, <home>/.appdata/<id> (what the loader passes as C3_APPDATA):
 * per user, always readable and writable by that app, closed to other apps. The others are the folders the
 * Documents, Downloads and Desktop permissions open. Length of the path, or -1 (no home, bad id, too long). */
enum { SBX_DIR_OWN, SBX_DIR_DOCUMENTS, SBX_DIR_DOWNLOADS, SBX_DIR_DESKTOP, SBX_DIR_DEVELOPER };

/* ---- the developer's tools (docs/sandbox-design.md, "Developer tools") ----
 * A process with the developer mark (proc_is_developer()) is one app, whatever program it runs. */
#define SBX_DEV_ID        "dev-tools"           /* no package may have it: "dev-" is reserved (pkg_id_reserved) */
#define SBX_DEV_SWITCH_ID "developer:switch"    /* a record of the grant store, no app: that user's switch is on */
#define SBX_APPDATA_NAME ".appdata"
#define SBX_TRASH_NAME   ".trash"              /* <home>/.trash: closed to every sandboxed app */
#define SBX_TRASH_VOLUME_PREFIX ".Trash-"      /* <mount>/.Trash-<uid> on other volumes: closed too */
int sbx_user_dir(const char *home, int which, const char *id, char *out, size_t max);
#define SBX_RETIRED_PREFIX ".retired-"         /* <home>/.appdata/.retired-<id>-<n>: data set aside by sbx_appdata_retire() */
bool sbx_retired_name(const char *name, const char *id);   /* is this folder name the retired data of exactly that id? */
int  sbx_retired_dir(const char *home, const char *id, unsigned n, char *out, size_t max);

/* ---- what Settings shows ---- */
struct sbx_app_info {
    char     id[32], name[32], cmd[32];    /* cmd: the name it is run by; for an installed app, its id */
    uint32_t request, granted, decided;     /* request: what it may hold (restricted permissions removed for third
                                               parties); granted, decided: of the user that was asked about */
    uint8_t  system;            /* not sandboxed: always allowed */
    uint8_t  installed;         /* 0 = only a saved record of an app that is not present now */
    uint8_t  origin;            /* enum app_origin */
};

/* ---- the table (kernel/sandbox_core.c: no kernel dependencies, tested on the host) ---- */
void   sbx_core_reset(void);
/* id: the folder name under /data/apps (or the name in the system image). name, cmd: may be NULL (the id is used).
 * m: NULL for an app without a manifest, which may then ask for nothing. Returns a handle (>= 0) or a SBX_E_* code. */
/* ---- who may capture the screen or inject input (kernel/sandbox_core.c): the rule without the facts, which
 * kernel/sandbox.c collects ---- */
struct sbx_caller {
    bool system;                /* a kernel task or a system app */
    int  origin;                /* enum app_origin; not looked at for the system */
    int  standing;              /* SBX_ALLOW, SBX_DENY or SBX_ASK: the restricted permission, for the caller's user */
    int  uid;
};
struct sbx_screen_state {
    bool remote_dev;            /* the switch "Remote development" in Privacy */
    bool signed_in;             /* somebody is signed in on the screen (true without the login work) */
    bool unlocked;              /* ... and the screen is not locked */
    int  uid;                   /* that user; the caller's own where there is no session to compare with */
};
/* The system, or an app of the vendor that was allowed: an undecided permission is a refusal */
bool   sbx_rule_may(const struct sbx_caller *c);
/* May the user `uid` reach the screen from outside: the switch is on, somebody is signed in and it is this user.
 * A locked screen refuses unless `even_locked` (it may be seen, never be typed into) */
bool   sbx_rule_remote(int uid, const struct sbx_screen_state *s, bool even_locked);
bool   sbx_rule_screenshot(const struct sbx_caller *c, const struct sbx_screen_state *s);
bool   sbx_rule_capture(const struct sbx_caller *c, const struct sbx_screen_state *s);
bool   sbx_rule_inject(const struct sbx_caller *c, const struct sbx_screen_state *s);

int    sbx_core_register(const char *id, const char *name, const char *cmd, const struct sbx_manifest *m, bool from_system_image);
int    sbx_core_refresh(int app, const struct sbx_manifest *m);   /* the app was started again: take its current manifest */
int    sbx_core_forget(const char *id);                    /* uninstall: drop the app and its grants */
int    sbx_core_find(const char *id);                      /* handle or -1 */
int    sbx_core_find_cmd(const char *cmd);
int    sbx_core_count(void);
int    sbx_core_room(void);                              /* slots a new app can still take: empty ones and saved records */
int    sbx_core_info(int app, int uid, struct sbx_app_info *out);     /* with that user's grants */
bool   sbx_core_is(int app, const char *id);               /* does the slot (still) hold that app? */
bool   sbx_core_installed(int app);
bool   sbx_core_multi_instance(int app);                        /* its manifest has SBX_FLAG_MULTI_INSTANCE */
/* What the installed package declares (sbx_jit_declares). Call it after registering and before sbx_core_trust():
 * a registration forgets it, and a decision is kept only while it is declared. 0 or SBX_E_AGAIN. */
int    sbx_core_jit(int app, bool declared);
int    sbx_core_trust(int app, bool first_party);          /* the installer verified the vendor's signature (or not): third party until told */
int    sbx_core_origin(int app);                           /* enum app_origin; third party for anything unknown */
int    sbx_core_retire(int app);                           /* a loose program ended: forget it, or keep only its decisions */
bool   sbx_core_sandboxed(int app);
int    sbx_core_check(int app, int uid, int perm);         /* SBX_ALLOW, SBX_DENY or SBX_ASK: grants are per user */
int    sbx_core_set(int app, int uid, int perm, bool allow);   /* 0, or -1 (not requested by the app, system app, bad argument, no room) */
int    sbx_core_clear(int app, int uid);                   /* back to "not decided" for every permission, for that user */
int    sbx_core_unset(int app, int uid, int perm);         /* one answer back to "not decided" */
int    sbx_core_clear_user(int uid);                       /* every answer of that user, for all apps; 0 or SBX_E_AGAIN */
/* Called whenever what a user allowed an app changes (set, clear, a manifest that shrank, forget): the masks of
 * allowed permissions before and after. Inside the operation: the listener only takes a note.
 * sbx_core_change_room(n): the listener can take n more notes; an operation that would need more stops with
 * SBX_E_AGAIN, having done part of its work, and is simply called again (every operation here may be repeated).
 * -1 (the start value): no limit. */
typedef void (*sbx_core_change_fn)(const char *id, int uid, uint32_t was_granted, uint32_t now_granted);
void   sbx_core_on_change(sbx_core_change_fn fn);
void   sbx_core_change_room(int n);
/* The optional codecs (docs/codecs.md): closed to every sandboxed app, whatever was granted, but for SBX_CODEC_LIBS */
#define SBX_CODEC_ROOT "/data/codecs"
/* The optional codec libraries in it: read like the system's libraries. The rest of SBX_CODEC_ROOT stays closed */
#define SBX_CODEC_LIBS SBX_CODEC_ROOT "/ffmpeg63/lib"
/* The library folder of the codec folder that the system program `exe` (/system/apps/<name>) may read although it
 * was started without the files right, NULL for every other program. The caller has to know that the process was
 * loaded from the system image. */
const char *sbx_codec_folder(const char *exe);
/* Is abs that folder or in it? The caller checks sbx_system_trusted() too. */
bool   sbx_codec_path(const char *exe, const char *abs);

/* Which permission does a file access need? */
#define SBX_PATH_OK     (-1)   /* no permission needed (own folder, /proc, ...) or already granted */
#define SBX_PATH_NEVER  (-2)   /* never, whatever was granted (the grant store, the keychain vault) */
#define SBX_VAULT_PATH  "/data/keyapp"     /* the keychain app's vault: closed to every sandboxed app */
bool   sbx_core_closed(const char *id, const char *abs, const char *home);               /* no grant opens it */
/* Is abs (resolved) a folder above the app's data folder of this user or above its program folder? Strictly
 * above: not the folder itself. Such a folder may be stat()ed and nothing else. */
bool   sbx_core_ancestor(int app, const char *abs, const char *home);
bool   sbx_core_drop_closed(const char *id, const char *abs, const char *home);          /* nor a drop hands over */
int    sbx_core_path(int app, int uid, const char *abs, const char *home, bool write);     /* SBX_PATH_* or the permission to ask for */
/* What every program may read without a permission: shared libraries and the files the C library reads at start
 * (docs/sandbox-design.md, "System libraries"). `abs` is absolute and normalized. sbx_system_trusted() says
 * whether what is there is the system's: every existing part of the path belongs to root and nobody else may
 * write it; a part that does not exist is fine, there is nothing to read. `look` answers 0 with the owner and
 * mode of a path, 1 when there is nothing there, anything else when it cannot tell. */
typedef int (*sbx_look_fn)(void *ctx, const char *path, unsigned *uid, unsigned *mode);
bool   sbx_system_path(const char *abs);
bool   sbx_system_trusted(const char *abs, sbx_look_fn look, void *ctx);
/* May the app read abs because it is one of the system's graphics driver descriptions (the Vulkan loader's
 * /usr/share/vulkan/icd.d) and the app may use the GPU now? The caller checks sbx_system_trusted() too. */
bool   sbx_core_gpu_file(int app, int uid, const char *abs);
/* May the app read abs because it is /etc/resolv.conf (the DNS servers, for programs that resolve names by
 * themselves) and the app declares the network permission, not refused? The caller checks sbx_system_trusted(). */
bool   sbx_core_net_file(int app, int uid, const char *abs);
/* Names of files, for a program in the sandbox (docs/sandbox-design.md, "Second names of a file"). own is its data
 * folder, without a slash at the end; from and to are resolved paths. */
bool   sbx_core_link_ok(const char *from, const char *to, const char *own);
/* May it rename from to `to`? dir: from is a folder; nlink: the names of from (0 = unknown or not there). */
bool   sbx_core_move_ok(const char *from, const char *to, const char *own, bool dir, unsigned nlink);
/* A marked process's path rule, which replaces sbx_core_path(): SBX_PATH_OK or SBX_PATH_NEVER, never a
 * question. home/Developer is its own, for files of user `uid` or root; of the system it reads what is root's
 * alone (both looked up with `look`). */
int    sbx_core_dev_path(const char *abs, int uid, const char *home, bool write, sbx_look_fn look, void *ctx);
bool   sbx_core_dev_ancestor(const char *abs, const char *home);     /* a folder above home/Developer: may be stat'ed */
/* The per-user Developer switch. Root never has it. 0, or -1 (bad user, or SBX_DEV_USERS have it already). */
bool   sbx_core_developer(int uid);
int    sbx_core_set_developer(int uid, bool on);
/* Grant store image: header + one record per (user, app) that has a decision. */
#define SBX_DEV_USERS   8                  /* users who can have the Developer switch on at the same time */
#define SBX_STORE_RECS  (SBX_MAX_GRANTS + SBX_DEV_USERS)
#define SBX_STORE_MAX   (16 + SBX_STORE_RECS * 48)
struct sbx_store_rec { char id[32]; uint32_t granted, decided; uint16_t uid; };
size_t sbx_core_snapshot(struct sbx_store_rec *out, size_t max);   /* the records to save, copied as they are (quick) */
size_t sbx_core_format(const struct sbx_store_rec *recs, size_t count, uint8_t *buf, size_t max);  /* the image: bytes, or 0 */
size_t sbx_core_save(uint8_t *buf, size_t max);            /* both in one: bytes written, 0 if it does not fit */
int    sbx_core_load(const uint8_t *buf, size_t len);      /* records taken, or -1: damaged, nothing was changed */
uint32_t sbx_crc32(const uint8_t *p, size_t n);
/* The queue of first-use questions (rules: kernel/sandbox_core.c). Times are milliseconds that may wrap. */
#define SBX_PQ_MAX        8         /* questions waiting, the one on the screen included */
#define SBX_PQ_ALONE_MS   120000    /* a question nobody answers, with no other waiting */
#define SBX_PQ_SHARED_MS  30000     /* ... when others wait: it gives way */
#define SBX_PQ_STALE_MS   2000      /* an asker that stopped polling has ended */
#define SBX_PQ_STRIKES    2         /* unanswered questions in a row before an app is kept quiet */
#define SBX_PQ_BACKOFF_MS 300000    /* ... for this long, or until it has a new process */
enum { SBX_PQ_QUEUED = 0, SBX_PQ_FULL = -1, SBX_PQ_BUSY = -2, SBX_PQ_BACKOFF = -3 };       /* sbx_pq_ask */
enum { SBX_PQ_WAITING = 0, SBX_PQ_ANSWERED = 1, SBX_PQ_EXPIRED = 2 };                      /* sbx_pq_poll */
struct sbx_pq_item { uint32_t serial; int app, uid, perm; bool delivered; uint32_t detail; };
void sbx_pq_reset(void);
int  sbx_pq_ask(int app, int uid, int perm, uint32_t now, uint32_t *serial);
int  sbx_pq_poll(uint32_t serial, uint32_t now, int *answer);      /* the asker, at least once a second; answer: 1, 0, -1 dismissed */
void sbx_pq_cancel(uint32_t serial);                               /* the asker gives up */
void sbx_pq_detail(uint32_t serial, uint32_t detail);              /* SBX_PORT_DETAIL of that question */
bool sbx_pq_front(uint32_t now, struct sbx_pq_item *out);          /* the question to show, if any */
void sbx_pq_delivered(uint32_t serial, bool yes);                  /* the prompt app has picked it up (or must again) */
bool sbx_pq_answer(uint32_t serial, int answer);                   /* only for the question on the screen */
void sbx_pq_new_process(int app, int uid);                         /* a fresh process may ask again */
int  sbx_pq_count(void);

#define SBX_STORE_PATH  "/etc/sandbox.db"
#define SBX_APP_ROOT    "/data/apps"       /* an installed app lives in SBX_APP_ROOT/<id>: read-only to itself */

/* ---- kernel side (kernel/sandbox.c) ----
 * These trust their caller: they are for kernel code. What a process may call is decided by the system calls
 * below. [app] marks the functions the C library for apps offers under the same name. */
struct proc;
enum app_origin app_origin_of(const struct proc *p);       /* the one lookup: system, first party or third party */
enum app_origin app_origin_of_id(const char *app_id);      /* the same by id, for lists (third party if unknown) */
/* The installer's question before it installs a staged program: 0 (also for a well-formed program without a
 * manifest: it declares nothing), or a negative errno: -EACCES if the package is not the vendor's and its
 * manifest declares a restricted permission, -EINVAL for a malformed manifest, -EIO if the file cannot be
 * opened or read, is cut short or is not a program. "Cannot tell" is never an approval. */
int  pkg_install_check(const char *staged_elf_path, bool vendor, uint32_t *request);   /* *request: what it declares */
int  sbx_current(void);                                    /* [app] handle of the calling process's app, or SBX_APP_SYSTEM */
int  sbx_check(int app, int uid, int perm);                /* SBX_ALLOW / SBX_DENY / SBX_ASK: a table lookup */
bool sbx_ask(int perm);                                    /* [app] calling process: allowed? asks the user on first use (blocks) */
/* May the app open this port (SBX_PORT_DETAIL)? Asks the user every time it is called (blocks), also when
 * SBX_NET_LISTEN is allowed already; a yes allows the permission too. SBX_ALLOW, SBX_DENY, or SBX_ASK if nobody
 * answered. */
int  sbx_ask_port(int app, int uid, uint32_t detail);
int  sbx_register(const char *id, const char *name, const char *cmd, const void *notes, size_t notes_len, bool from_system_image);
                                                            /* the installer: a new or updated app (notes = its PT_NOTE bytes, or NULL) */
void pkg_installed(const char *id);                         /* the installer: /data/apps/<id>/app.elf was installed or upgraded */
int  pkg_removed(const char *id);                           /* the installer, for a real removal: forget the grants of every user.
                                                               0, or a negative VE_* code if the store could not be saved (call again) */
/* Purge: delete the data folder of an app for every user (<home>/.appdata/<id> of each account). Grants are
 * cleared by pkg_removed(), not here. 0, or a negative VE_* code; VE_INVAL for an id that is not a folder name. */
int  sbx_appdata_purge(const char *id);                    /* also removes the folders that sbx_appdata_retire() set aside for that id */
/* An id changed hands (a system update ships a program named like an installed package): set the old owner's
 * data aside for every user, <home>/.appdata/<id> -> <home>/.appdata/.retired-<id>-<n> (first free n), and
 * delete the grants of that id for every user (watchers are told). Works at boot, before any session or
 * display. 0 (also when nothing was there: it may be called again), or a negative VE_* code if a folder could
 * not be renamed for some user; the other users are still done. VE_INVAL for an id that is not a folder name. */
int  sbx_appdata_retire(const char *id);
/* For system services that guard something of their own (the keychain app, notifications): where does another
 * app stand, and ask the user on its behalf. */
int  sbx_find(const char *app_id);                         /* handle, or -1 */
int  sbx_app_room(void);                                   /* how many new apps the table can still take */
#ifdef C3_USER      /* in a process the user is implied: the caller's own */
/* Give up, for good, all but the windows, the playback stream, the pipes and the read-only files already open
 * (docs/sandbox-design.md, "Restricted processes"). 0, or a negative errno: -EBUSY something else is open. */
int  sbx_restrict_player(void);
int  sbx_query(const char *app_id, int perm);              /* [app] SBX_ALLOW / SBX_DENY / SBX_ASK; SBX_DENY for an unknown app */
int  sbx_request_for(const char *app_id, int perm);        /* [app] like sbx_query, but shows the first-use prompt instead of answering SBX_ASK */
#else               /* grants are per user: kernel code names the user */
int  sbx_query(const char *app_id, int uid, int perm);     /* SBX_ALLOW / SBX_DENY / SBX_ASK, never a prompt; SBX_DENY for an unknown app */
int  sbx_request_for(const char *app_id, int uid, int perm);   /* like sbx_query, but shows the first-use prompt instead of answering SBX_ASK */
#endif
int  sbx_set(int app, int uid, int perm, bool allow);      /* 0, or -1 (the app does not ask for it); saved at once */
int  sbx_unset(int app, int uid, int perm);                /* forget one answer: that permission is "ask" again */
int  sbx_reset(int app, int uid);                          /* forget every decision of that user for the app */
void sbx_reset_user(int uid);                              /* forget every decision of that user, for all apps */
uint32_t sbx_version(void);                                /* [app] generation counter: changes whenever a grant or the app table changes */
/* Be told when a grant changed (a switch, a prompt answer, a reset, an upgrade that asks for less, the removal
 * of the app): cb(app_id, uid, perm, allowed), where "allowed" is that user's standing after the change.
 * The contract:
 *   - called after the change is in effect, in the task that made it (task context, interrupts on)
 *   - no sandbox lock is held: the callback may call sbx_query() and may take locks of its own
 *   - it must be short: the task that made the change waits for it
 *   - two changes in quick succession (two tasks, two cores) may arrive in either order: read the standing
 *     again with sbx_query() instead of trusting `allowed` alone
 * Up to SBX_MAX_WATCHERS, never removed. 0, or -1 if full. */
#define SBX_MAX_WATCHERS 8
typedef void (*sbx_change_fn)(const char *app_id, int uid, int perm, bool allowed);
int  sbx_on_change(sbx_change_fn cb);
int  sbx_app_count(void);
int  sbx_app_info(int index, int uid, struct sbx_app_info *out);   /* with that user's grants; 0, or -1 past the end; an empty slot has id[0] == 0 */
int  sbx_own_dir(char *out, int max);                      /* the same folder, not created: for the rules below */
int  sbx_app_dir(char *out, int max);                      /* [app] data folder of the calling app, created if missing; length, or -1 */
int  sbx_home(char *out, int max);                         /* [app] home folder of the user running the caller */
/* Remote development: may the remote user `uid` see the screen (what = SBX_SCREEN) or send input (SBX_INPUT)?
 * False unless the "Remote development" switch is on and `uid` is signed in on the unlocked screen. */
bool sbx_remote_allowed(int uid, int what);
/* The Developer switch (kernel only). Off needs nobody's word; on goes through sbx_developer_on(), which uses up
 * an administrator's consent. Both save: 0, or a negative error. */
int  sbx_set_developer(int uid, bool on);
int  sbx_developer_on(void);
/* [kernel] Where the calling process may give a file a second name: its data folder, or for a developer tool
 * <home>/Developer. Length, or -1. */
int  sbx_link_dir(char *out, int max);
bool win_caller_is_system(void);                           /* for the display server: is the caller the system (not sandboxed)? */
bool win_inject_allowed(int caller_uid);                   /* for the display server: may this caller inject input events? */
bool win_screenshot_allowed(int caller_uid);               /* ... take a screenshot? (also behind a locked screen: the display
                                                              server then gives the lock screen's own picture only) */
#define SBX_SETTING_REMOTE "privacy.remote_dev"     /* the switch (a setting, default 1) */
/* the prompt service (the system app permd shows the question) */
struct sbx_prompt { uint32_t serial; int32_t perm; char app_name[32]; char app_id[32]; uint32_t detail; /* SBX_PORT_DETAIL or 0 */ };
int  sbx_prompt_wait(struct sbx_prompt *out, uint32_t timeout_ms);    /* [app] 1 = a question is waiting, 0 = timeout */
bool sbx_prompt_pending(uint32_t serial);                  /* [app] is that question still open? (the asking app may have ended) */
void sbx_prompt_answer(uint32_t serial, int allow);        /* [app] allow: 1 yes, 0 no, -1 dismissed (ask again next time) */

/* ---- system calls of the sandbox (0x1050-0x105F; kernel/sandbox_sys.c, user/lib/sandbox.c) ----
 * "system apps only" calls answer -EACCES to everyone else. */
/* Grants are per user: every call means the user the caller runs as. */
#define C3_sbx_status       0x1050  /* (perm): the caller's own standing: SBX_DENY, SBX_ALLOW or SBX_ASK */
#define C3_sbx_request      0x1051  /* (perm): like status, but asks the user if not decided; SBX_DENY or SBX_ALLOW */
#define C3_sbx_apps         0x1052  /* (struct sbx_app_info *out, max): the app table, one record per slot (empty: id[0] == 0);
                                       returns the number of slots; system apps only */
#define C3_sbx_set          0x1053  /* (const char *app_id, perm, state): SBX_DENY, SBX_ALLOW, or SBX_ASK to forget that
                                       one answer; System Settings only */
#define C3_sbx_reset        0x1054  /* (const char *app_id): System Settings only */
#define C3_sbx_query        0x1055  /* (const char *app_id, perm): SBX_DENY, SBX_ALLOW or SBX_ASK; system apps only */
#define C3_sbx_request_for  0x1056  /* (const char *app_id, perm): asks the user on that app's behalf; system apps only */
#define C3_sbx_prompt_wait  0x1057  /* (struct sbx_prompt *out, timeout_ms): the prompt service only */
#define C3_sbx_prompt_answer 0x1058 /* (serial, answer): the prompt service only */
#define C3_sbx_info         0x1059  /* (what, char *out, max | serial): SBX_INFO_* below */
#define C3_sbx_reset_all    0x105A  /* (): forget every answer of the calling user, for all apps; System Settings only */
#define C3_sbx_developer    0x105F  /* (op): SBX_DEV_*. GET: 1 if the caller's user has the switch on; ON (after an
                                       administrator's consent to "developer-on") and OFF: System Settings only */
enum { SBX_DEV_GET, SBX_DEV_ON, SBX_DEV_OFF };
enum { SBX_INFO_SELF = 0,           /* 1 if the caller is sandboxed, 0 if it is a system app */
       SBX_INFO_VERSION,            /* changes whenever a grant or the app table changes */
       SBX_INFO_APP_DIR,            /* out: the caller's data folder (created if missing); -ENOENT if it has none */
       SBX_INFO_HOME,               /* out: home folder of the user running the caller */
       SBX_INFO_PROMPT_PENDING };   /* (serial): 1 while that question is open; the prompt service only */
/* user/lib/sandbox.c only (a process names apps by id; the kernel's sbx_set/sbx_reset take a handle): */
int  sbx_status(int perm);                                 /* the caller's own standing, without asking */
int  sbx_apps(struct sbx_app_info *out, int max);          /* the app table; number of slots */
int  sbx_set_id(const char *app_id, int perm, int state);  /* SBX_DENY, SBX_ALLOW or SBX_ASK */
int  sbx_developer(void);                                  /* 1: the caller's user has the Developer switch on */
int  sbx_developer_set(bool on);                           /* System Settings; on: ask admin_request("developer-on") first */
int  sbx_reset_all(void);
int  sbx_reset_id(const char *app_id);
#define SBX_APP_SETTINGS "prefs"    /* the system app that may change grants */
#define SBX_APP_PROMPT   "permd"    /* the system app that shows the first-use prompt */
