/* pkg.h - installable apps: signed .c3pkg files unpacked into /data/apps/<id>/ (docs/packages.md).
 *
 * A package is one file:   header (128 bytes) | for every file: entry (80 bytes), contents | signature (64 bytes)
 * A package that is a shared library or needs one says so in its first entry, app.deps, and in the header's flags.
 * The other entries are sorted by path, so the whole package is checked and unpacked front to back with one entry in memory.
 * The signature is Ed25519 over the text "c3os-package", a zero byte and the SHA-256 of everything before it,
 * made with tools/c3pkg.py. The keys the system trusts are compiled into the image (kernel/pkg_keys.c).
 * A system app update (header flag PKG_HF_SYSAPP) is the same file with exactly two entries, app.elf and app.sys:
 * a newer copy of a program of the system image (docs/packages.md, "System app updates").
 *
 * Nothing here depends on the CPU architecture except pkg_native_arch(). All integers are little endian. */
#pragma once
#include <stdint.h>
#include <stdbool.h>
#include <stddef.h>

#define PKG_MAGIC      0x47503343u          /* "C3PG" */
#define PKG_FORMAT     2
#define PKG_SIG_LEN    64
#define PKG_MAX_FILES  4096
#define PKG_MAX_APPS   24                   /* installed at the same time */
#define PKG_MAX_SIZE   (1024u * 1024 * 1024)  /* bytes, the whole file */
#define PKG_ID_MAX     32                   /* including the NUL */
#define PKG_PATH_MAX   108                  /* the path field of a file entry, including the NUL */
/* A file is unpacked to "/data/apps/.staging-<id>/<path>", which with its NUL must fit the system's path limit
 * (VPATH_MAX, kernel/pkg.c checks that the two agree). So the longest path depends on the id: 105 bytes for an id of
 * one character, 75 for one of 31 (pkg_path_max). The other places of the file (.old-, .trash-, <id>) are shorter. */
#define PKG_FULL_PATH_MAX 128
#define PKG_NAME_MAX   63                   /* one part of a path, bytes: the longest name the file system lists */
#define PKG_DEPTH_MAX  8                    /* directories in a file path */
#define PKG_HELPER_DIR "libexec/"           /* helper programs of the app (docs/helpers.md) */
#define PKG_MAX_HELPERS 32
#define PKG_EXEC_NAME  "app.elf"            /* the required file: the program the loader starts */
#define PKG_INFO_NAME  "pkg.info"           /* written by the installer, never taken from a package */
#define PKG_ICON_NAME  "icon.c3icon"        /* optional file: the app icon (include/appicon.h), checked at install */
#define PKG_CLI_NAME   "app.cli"            /* optional file, "command-line = yes": nothing to open, no Start menu entry */
#define PKG_SIGN_PURPOSE "c3os-package"
/* Shared libraries (docs/packages.md, "Dependencies"). A library is a package of the OS vendor that is never
 * started by itself; an app names it with its ABI number. What a package is or needs is its first entry, app.deps
 * (made by tools/c3pkg.py from package.conf), and the header flag PKG_HF_DEPS says that it is there. */
#define PKG_HF_DEPS       1u                /* header flags: the first entry is app.deps */
#define PKG_HF_SYSAPP     2u                /* header flags: a system app update; never with PKG_HF_DEPS */
/* Data packages (header flag PKG_HF_DATA): a file that is only ever read, never run. The one kind so far is a
 * language of the text editor: id "lang-<name>", exactly one file, signed with a vendor key, installed at
 * PKG_LANG_DIR/<id>/ instead of PKG_APPS_DIR. The id alone says where a package lives, so "lang-" is reserved for
 * them: no app may have such an id. */
#define PKG_HF_DATA       4u                /* header flags: a data package; never with another flag */
#define PKG_LANG_PREFIX   "lang-"
#define PKG_LANG_FILE     "language.conf"
#define PKG_LANG_MAX      (32u * 1024)      /* bytes of PKG_LANG_FILE */
#define PKG_MAX_LANGS     32                /* installed at the same time */
#define PKG_LANG_DIR      "/data/languages"
#define PKG_SYSAPP_RECORD "app.sys"         /* the signed record of the program, written by the loader's host tool */
#define PKG_SYSAPP_VERSION_AT 20u           /* where the record has its version (include/sysapp.h) */
#define PKG_SYSAPP_ELF_MAX    (32u << 20)   /* bytes of app.elf */
#define PKG_SYSAPP_RECORD_MIN (96u + 32 + PKG_SIG_LEN)            /* a header, one page's digest, a signature */
#define PKG_SYSAPP_RECORD_MAX (96u + 32 * (PKG_SYSAPP_ELF_MAX / 4096) + PKG_SIG_LEN)
#define PKG_TARGET_LEN    128               /* "sha256:", 64 hex digits, a version code, a name, NUL */
#define PKG_DEPS_NAME     "app.deps"
#define PKG_DEPS_BYTES    256
#define PKG_DEPS_MAX      4                 /* libraries one app may need */
#define PKG_ABI_MAX       65535u
#define PKG_EXT           ".c3pkg"          /* <id>.c3pkg: how a library's package file is found */
#define PKG_SYSTEM_DIR    "/system/packages"    /* packages of the system image, not installed: the second place */
struct pkg_dep {
    char     id[PKG_ID_MAX];
    uint16_t abi;
    uint32_t min_vcode;                     /* lowest version that will do, 0 = any */
};
struct pkg_deps {
    uint16_t abi;                           /* of a library; 0 = an app */
    uint8_t  n;                             /* of on[]; 0 for a library */
    struct pkg_dep on[PKG_DEPS_MAX];
};
/* Background tasks: an optional file "app.tasks" that tools/c3pkg.py makes from the task.* lines of package.conf,
 * one line "<name> <start> <exec>" per task, <start> being "login", "manual" or "timer:<seconds>". */
#define PKG_TASKS_NAME    "app.tasks"
#define PKG_TASKS_MAX     4
#define PKG_TASKS_BYTES   512
#define PKG_TASK_NAME_MAX 16                /* including the NUL: [a-z0-9-] */
#define PKG_TASK_EXEC_MAX 48                /* including the NUL: "/data/apps/<id>/<exec>" is a service's command line */
#define PKG_TASK_PERIOD_MIN 60u             /* seconds */
#define PKG_TASK_PERIOD_MAX (31u * 86400)
enum { PKG_TASK_LOGIN, PKG_TASK_TIMER, PKG_TASK_MANUAL };
struct pkg_task {
    char     name[PKG_TASK_NAME_MAX];
    char     exec[PKG_TASK_EXEC_MAX];       /* a file of the package */
    uint8_t  start;                         /* PKG_TASK_* */
    uint32_t period_s;                      /* PKG_TASK_TIMER */
};

#define PKG_APPS_DIR    "/data/apps"        /* <id>/app.elf, <id>/pkg.info, resources: replaced as a whole by an update */
#define PKG_STAGING     ".staging-"         /* /data/apps/.staging-<id>: an install in progress */
#define PKG_OLD         ".old-"             /* /data/apps/.old-<id>: the previous version during an update */
#define PKG_TRASH       ".trash-"           /* /data/apps/.trash-<id>: an app that is being removed */

enum pkg_arch { PKG_ARCH_AARCH64 = 1, PKG_ARCH_X86_64 = 2 };

struct pkg_header {                         /* 128 bytes; keep in step with tools/c3pkg.py */
    uint32_t magic;
    uint16_t format;
    uint16_t arch;                          /* enum pkg_arch */
    uint32_t total_size;                    /* the whole file, signature included */
    uint16_t nfiles;
    uint16_t flags;                         /* 0, PKG_HF_DEPS, PKG_HF_SYSAPP or PKG_HF_DATA */
    uint32_t vcode;                         /* version as a number: major << 20 | minor << 10 | patch */
    uint32_t color;                         /* 0xRRGGBB of the app's tile in the Start menu */
    char     id[PKG_ID_MAX];                /* a-z 0-9 -, 1 to 31 characters; the name of its directory */
    char     name[32];                      /* shown to the user, UTF-8 */
    char     version[16];                   /* "1.2.3" */
    char     glyph[16];                     /* name of a built-in Start menu glyph, or "" */
    uint8_t  reserved[8];                   /* 0 */
};

struct pkg_file {                           /* 112 bytes, followed by `size` bytes of contents */
    uint32_t size;
    char     path[PKG_PATH_MAX];            /* relative to the app directory, '/' separated */
};

/* The checks over the entries of one package, in the order they are read (pkg_scan_*) */
struct pkg_scan {
    char     prev[PKG_PATH_MAX];            /* path of the entry before, "" at the start */
    uint32_t left;                          /* bytes between here and the signature */
    uint16_t files;                         /* entries still to come */
    uint16_t helpers;
    uint16_t path_max;                      /* longest path this package's id leaves room for */
    bool     exec;                          /* app.elf was seen */
    bool     with_deps;                     /* the header promised app.deps */
    bool     deps_read;                     /* pkg_scan_deps() has accepted it */
    bool     library;                       /* and it says that this is a library */
    bool     sysapp;                        /* the header says system app update */
    uint16_t entry;                         /* entries accepted so far */
    bool     data;                          /* a data package: PKG_LANG_FILE and nothing else */
    char     helper[PKG_MAX_HELPERS][PKG_ID_MAX];   /* their names, to refuse two that differ only in case */
};

enum {
    PKG_OK = 0,
    PKG_E_IO = -1,          /* cannot read the package or write the disk */
    PKG_E_FORMAT = -2,      /* not a package, damaged, or a newer format */
    PKG_E_ARCH = -3,        /* built for another processor */
    PKG_E_ID = -4,          /* app id is not allowed */
    PKG_E_PATH = -5,        /* a file path would leave the app directory */
    PKG_E_SIGNATURE = -6,   /* not signed by a trusted key, or changed after signing */
    PKG_E_SYSTEM = -7,      /* the id is the name of any program in the system image, a shell command, or a word of the shell */
    PKG_E_DOWNGRADE = -8,   /* older than the installed version */
    PKG_E_SPACE = -9,       /* not enough free disk space */
    PKG_E_RUNNING = -10,    /* the app is running and could not be stopped */
    PKG_E_NOTFOUND = -11,   /* no such installed app */
    PKG_E_PERM = -12,       /* only root may install and remove */
    PKG_E_EXEC = -13,       /* app.elf is missing or not a program for this system */
    PKG_E_NOMEM = -14,
    PKG_E_LIMIT = -15,      /* too many installed apps */
    PKG_E_ICON = -16,       /* icon.c3icon is not a valid app icon */
    PKG_E_SIGNER = -17,     /* its key may not sign this app: a "meo-" id, or an update signed by another key than the installed version */
    PKG_E_MANIFEST = -18,   /* the permission list inside app.elf is damaged */
    PKG_E_RESTRICTED = -19, /* a third party's app declares a permission only the vendor's apps may have */
    PKG_E_LOOKALIKE = -20,  /* a third party's app has the id or display name of something of the system */
    PKG_E_BUSY = -21,       /* a background installation is already running */
    PKG_E_HELPER = -22,     /* something under libexec/ is not an allowed helper program */
    PKG_E_PATHLEN = -23,    /* a file path is longer than pkg_path_max() allows for this id */
    PKG_E_TASKS = -24,      /* app.tasks is not valid, or the app does not declare the background permission */
    PKG_E_TASKS_FULL = -25, /* the service table has no room for its tasks */
    PKG_E_DEPENDENCY = -26, /* a library it needs is not installed and no fitting package file was found */
    PKG_E_NEEDED = -27,     /* an installed app needs the library as it is */
    PKG_E_LIBRARY = -28,    /* a library not of the vendor, or a library and an app replacing each other */
    PKG_E_REPO = -29,       /* the repository may not do this (added already, another key, a key of the system) */
    PKG_E_SOURCE = -30,     /* the installed app came from somewhere else */
    PKG_E_REPO_LIST = -31,  /* the repository's list is not signed, older than one seen, or not a list */
    PKG_E_APP_TABLE = -32,  /* the sandbox has no room for another app, so it could not be given permissions */
    PKG_E_DATA = -33,       /* a data package that holds anything but what its kind allows */
    PKG_E_HASH = -34,       /* a file is not the one the list names */
};
const char *pkg_strerror(int err);

/* ---- format checks (kernel/pkg_format.c: no kernel dependencies, also built for the host tests) ---- */
bool pkg_id_ok(const char *id);                               /* [a-z0-9-]{1,31}, no leading dash: safe as a folder name */
bool pkg_id_reserved(const char *id);                         /* "dev-..." and "file-...": never a package (see pkg_format.c) */
bool pkg_id_language(const char *id);                         /* "lang-<name>": a language package, never an app */
bool pkg_id_vendor_only(const char *id);                      /* "meo-...": only packages signed with a vendor key */
const char *pkg_system_app_name(const char *id);              /* display name of an app of the system, NULL for any other program */
bool pkg_looks_like_system(const char *id, const char *name); /* would a user take it for part of the system? refused for third parties */
bool pkg_path_ok(const char *path);                           /* relative, no "." or ".." parts, no hidden names */
size_t pkg_path_max(const char *id);                          /* bytes a file path of this app may have */
int  pkg_check_header(const struct pkg_header *h, uint32_t file_size, int native_arch);
void pkg_scan_init(struct pkg_scan *s, const struct pkg_header *h);      /* h has passed pkg_check_header */
/* One entry, before anything of its file is written: path, order, size, helper rules */
int  pkg_scan_entry(struct pkg_scan *s, const struct pkg_file *f);
int  pkg_scan_end(const struct pkg_scan *s);                              /* all entries seen: app.elf, no bytes left */
/* For a system app update: the target an administrator approves ("update-install", include/session.h), the SHA-256
 * of the whole app.sys, then what the window says: " <version code> <name>", the version that of app.sys and the
 * name the system's own for the id. read() gives n bytes of the package file at offset off: 0, or -1. false for
 * every other file. */
typedef int (*pkg_read_fn)(void *ctx, uint32_t off, void *buf, uint32_t n);
bool pkg_system_target(pkg_read_fn read, void *ctx, char out[PKG_TARGET_LEN]);
/* What is approved to make system app `id` go back to the copy of the system image: the SHA-256 of
 * "revert <id>", then " 0 <name>" */
void pkg_revert_target(const char *id, char out[PKG_TARGET_LEN]);
void pkg_digest_target(const uint8_t digest[32], char out[PKG_TARGET_LEN]);       /* "sha256:<hex>" */
void pkg_target_words(char target[PKG_TARGET_LEN], uint32_t vcode, const char *name);    /* appends the rest */
/* What an administrator approves before a program without root installs a package file or removes a package:
 * "pkg-install" and "pkg-remove" (include/session.h), both in the form "sha256:<hex> <name>"; the window shows
 * the name, the digest says exactly what is meant.
 * Install: the digest is of the file's header and signature (which signs all the rest; also in digest) and of lib,
 * the library that comes along or "". false: no package file, or a system app update.
 * Remove: of the installed app's id, signing key and version, and of whether its data goes too. */
#define PKG_FILE_TARGET_LEN 384             /* SESSION_ADMIN_TARGET_MAX */
bool pkg_file_target(pkg_read_fn read, void *ctx, const char *lib, char out[PKG_FILE_TARGET_LEN], uint8_t digest[32]);
struct pkg_info;
void pkg_remove_target(const struct pkg_info *info, unsigned flags, char out[PKG_FILE_TARGET_LEN]);
void pkg_file_digest(const void *header, const uint8_t sig[PKG_SIG_LEN], uint8_t digest[32]);
/* The contents of app.deps, after its entry has passed: a library or what an app needs. */
int  pkg_scan_deps(struct pkg_scan *s, const char *text, size_t n, struct pkg_deps *out);
int  pkg_parse_deps(const char *text, size_t n, struct pkg_deps *out);    /* PKG_OK or PKG_E_FORMAT */
bool pkg_helper_name_ok(const char *name);                /* [A-Za-z0-9-]{1,31}, no leading dash */
bool pkg_is_helper(const char *path);                                     /* below libexec/ */
/* first 20 bytes of a program. pie_ok: ET_DYN is accepted too (a helper; app.elf is ET_EXEC) */
int  pkg_check_elf(const uint8_t *head, size_t n, int native_arch, bool pie_ok);
uint32_t pkg_parse_version(const char *s);                    /* "1.2.3" -> vcode, 0 if malformed */
int  pkg_parse_tasks(const char *text, size_t n, struct pkg_task out[PKG_TASKS_MAX]);   /* app.tasks: tasks, or -1 */

/* Packages that come with the system image and are not installed: PKG_SYSTEM_DIR/<id>.c3pkg (fs/vfs.c serves them
 * from the kernel image). The build makes the table (tools/mksysimg.py --packages); it ends with a zeroed row.
 * Installing one is an ordinary install of that file, with every check. */
struct pkg_shipped { const char *file; const uint8_t *start, *end; };
extern const struct pkg_shipped pkg_shipped[];

/* ---- installed packages (kernel/pkg.c): apps, shared libraries and data packages (pkg_id_language) ---- */
struct pkg_info {
    char     id[PKG_ID_MAX], name[32], version[16], glyph[16];
    char     key[17];                       /* fingerprint of the key that signed it (16 hex digits) */
    uint8_t  icon;                          /* 1 = the app has an icon: <app directory>/icon.c3icon */
    uint8_t  vendor;                        /* 1 = a key of the OS vendor signed it, 0 = third party */
    uint8_t  library;                       /* 1 = a shared library: nothing to start, apps need it */
    uint32_t vcode, color, size;            /* size: bytes of its files */
};
_Static_assert(sizeof(struct pkg_info) == 128, "apps built before know this size");

/* What installing a package file would take, from its headers (no signature is checked here) */
struct pkg_plan {
    struct pkg_info app;
    struct pkg_info lib;                    /* the library that would be installed with it; id "" = none */
    uint64_t need, avail;                   /* bytes of disk the two need, and that are free */
};

enum { PKG_F_FORCE = 1,                     /* install: allow an older version */
       PKG_F_VERIFY_ONLY = 2,               /* install: check everything, write nothing */
       PKG_F_PURGE = 4,                     /* remove: also delete the app's data in every user's home */
       PKG_F_BACKGROUND = 8 };              /* install: return at once; a kernel task does the work (pkg_progress) */

/* The one background installation (PKG_F_BACKGROUND) */
enum { PKG_JOB_IDLE = 0, PKG_JOB_RUNNING, PKG_JOB_DONE };
struct pkg_progress {
    uint32_t state;                         /* PKG_JOB_* */
    uint32_t done, total;                   /* bytes of the package read so far, and in all */
    int32_t  err;                           /* PKG_JOB_DONE: PKG_OK or PKG_E_* */
    struct pkg_info info;                   /* as pkg_install's out */
};

/* Keep packages as they are (no install or removal) until pkg_release(): for one who starts a program of a
 * package after having checked it. Do not wait for anything long in between. */
void pkg_hold(void);
void pkg_release(void);
void pkg_boot(void);                                          /* once at boot: clean up after an interrupted install */
/* PKG_OK or PKG_E_*; root only. out and icon may be NULL. icon: a buffer of APPICON_BYTES that receives the package's icon (either format)
 * when out->icon is set (with PKG_F_VERIFY_ONLY: what an install dialog shows, after the signature was checked). */
int  pkg_install(const char *path, unsigned flags, struct pkg_info *out, uint8_t *icon);
int  pkg_remove(const char *id, unsigned flags);
/* A system app goes back to the program of the system image: the updated copy is dropped. Its data and permissions
 * stay. PKG_OK or PKG_E_*: PKG_E_NOTFOUND without an updated copy, PKG_E_DOWNGRADE where the image's copy is below
 * the lowest safe version. A program needs an administrator's approval ("update-install", pkg_revert_target()),
 * root or not; the console and a service need root. */
int  pkg_system_revert(const char *id);
/* Is the package file at path a system app update? Then target is what to ask an administrator for, before
 * installing, with session_admin_request("update-install", target). In the kernel and for apps (user/lib/pkg.c). */
bool pkg_file_system_target(const char *path, char target[PKG_TARGET_LEN]);
/* pkg_file_target() of the package file at path, pkg_remove_target() of installed app id: in the kernel and for
 * apps (user/lib/pkg.c) */
bool pkg_local_remove_target(const char *id, unsigned flags, char target[PKG_FILE_TARGET_LEN]);
bool pkg_file_local_target(const char *path, char target[PKG_FILE_TARGET_LEN], uint8_t digest[32]);
/* Start an installation (or, with PKG_F_VERIFY_ONLY, a check) in a task of its own, as the calling user */
int  pkg_start(const char *path, unsigned flags);
/* Is the caller a program, or a shell on a program's terminal? (the kernel only) */
bool pkg_asked_by_program(void);
/* For a system app that is updated on its own (the kernel only; include/sysapp.h): the versions of the image's copy
 * and of the one a start takes now. PKG_E_ID: not such an app, or a build that runs no updates. */
int  pkg_sysapp_versions(const char *id, uint32_t *factory, uint32_t *running);
/* The state of that job; out->state is PKG_JOB_IDLE if there is none the caller may see. icon as in pkg_install,
 * filled when the job is done and out->info.icon is set. */
void pkg_progress(struct pkg_progress *out, uint8_t *icon);
int  pkg_list(int index, struct pkg_info *out);               /* no data packages. PKG_OK, or PKG_E_NOTFOUND past the end */
int  pkg_info(const char *id, struct pkg_info *out);          /* also for a program of the system image: key is "" then, and name too if it is no app to a user */
int  pkg_icon(const char *id, uint8_t *icon);                 /* the icon of a package or a built-in app into APPICON_BYTES, or PKG_E_NOTFOUND */
uint32_t pkg_generation(void);                                /* changes whenever an app is installed or removed */
/* PKG_OK or why it cannot be installed. out is filled as far as it got: need and avail also for PKG_E_SPACE. */
int  pkg_plan(const char *path, struct pkg_plan *out);
/* The installed apps that list library `id`: how many ids were written (at most max) */
int  pkg_users(const char *id, char ids[][PKG_ID_MAX], int max);
/* Why PKG_E_NEEDED: the installed apps that keep the package file at path from being installed, because they need
 * the library as it is. How many ids were written (at most max), 0 if that is not why, or if there is no such file.
 * Judges by the headers, like pkg_plan(), and also an older version as --force would.
 * Also 0 on a kernel from before this call, so a program must not depend on it (C3_ABI_VERSION stays). */
int  pkg_needed_by(const char *path, char ids[][PKG_ID_MAX], int max);
/* The libraries installed app `app_id` may use: how many ids were written to ids (at most max), 0 for an app
 * without any, negative on error. Only verified ones: installed, a library, signed with a key the running system
 * trusts as the vendor's, with the ABI and lowest version the app names. The folder of a library is
 * PKG_APPS_DIR/<id>. May sleep; the caller holds no lock. */
int  pkg_dependencies(const char *app_id, char ids[][PKG_ID_MAX], int max);
/* Is `id` an installed shared library signed with a vendor key? Takes no lock. */
bool pkg_is_library(const char *id);
int  pkg_native_arch(void);
/* The background tasks of an installed app, for the service manager: how many were written to out (at most max) */
int  pkg_tasks(const char *id, struct pkg_task *out, int max);

/* ---- repositories a user added (kernel/pkg_repo.c; docs/repositories.md) ----
 * The list is the file a repository serves (include/repo_list.h), sig its signature. Adding, removing and new
 * signers take an administrator's consent, asked before with session_admin_request() for "repo-add",
 * "repo-remove" or "repo-signers"; the targets are described in include/session.h. A repository's id stays when
 * its key changes, and is found again by its key after a removal. */
#define PKG_REPOS_MAX     8
#define PKG_REPO_SIGNERS  4
#define PKG_REPO_ID_MAX   33                /* 32 hex digits: the fingerprint of the key it was added with */
#define PKG_REPO_URL_MAX  200
struct pkg_repo {
    char     id[PKG_REPO_ID_MAX];
    char     key[PKG_REPO_ID_MAX];          /* fingerprint of the key that signs its lists now */
    char     url[PKG_REPO_URL_MAX];         /* "https://..." or a folder of this computer */
    uint32_t serial;                        /* of the last list accepted */
};
int pkg_repo_add(const char *url, const char *list, size_t n, const uint8_t sig[64]);
int pkg_repo_update(const char *id, const char *list, size_t n, const uint8_t sig[64]);
int pkg_repo_remove(const char *id);
int pkg_repo_get(int index, struct pkg_repo *out);             /* PKG_OK, or PKG_E_NOTFOUND past the end */
int pkg_repo_text(const char *id, char *out, size_t max);      /* the accepted list: its length, or PKG_E_* */
int pkg_repo_signers(const char *id, uint8_t signer[PKG_REPO_SIGNERS][32]);   /* their number, or PKG_E_* */
/* The added repository app `app_id` was installed from: PKG_OK with its id, or PKG_E_NOTFOUND */
int pkg_source(const char *app_id, char repo[PKG_REPO_ID_MAX]);
/* Install a package file that came from repository id as app `app`: the file has to hold that very app, signed by
 * one of the repository's signers; third party, never a library, and only over an app that came from the same
 * repository. Root, or an administrator's consent asked before for "repo-install" (include/session.h). */
int pkg_install_repo(const char *path, const char *id, const char *app, struct pkg_info *out);

/* ---- the codec add-on (kernel/pkg_codecs.c; docs/codecs.md) ----
 * Debian's own FFmpeg in PKG_CODECS_DIR/PKG_CODECS_NAME: lib/ (every library and the loader, flat, owned by root)
 * and version (the list it was installed from). The folder is there only when complete. Installing and removing
 * take an administrator's consent, asked with session_admin_request("codecs-install" or "codecs-remove",
 * PKG_CODECS_CONSENT); the console and a service need root alone. */
#define PKG_CODECS_DIR      "/data/codecs"
#define PKG_CODECS_NAME     "ffmpeg63"
#define PKG_CODECS_CONSENT  "Media-codecs"
struct pkg_codecs {
    char     installed[32];                 /* the version installed, or "" */
    char     listed[32];                    /* the version this system can install, or "": none for this computer */
    uint64_t download, bytes;               /* of the listed one: to download, and installed */
};
int pkg_codecs_state(struct pkg_codecs *out);
int pkg_codecs_begin(void);                 /* uses up the consent; then this task may hand in the files */
int pkg_codecs_commit(const char *folder);  /* install the files of the list from folder, each checked */
int pkg_codecs_remove(void);
void pkg_codecs_boot(void);                 /* once at boot: finish what a power cut left (the kernel only) */

/* Trusted keys (kernel/pkg_keys.c). Every key belongs to one of two classes of signer: the OS vendor, or a third
 * party. An update must be signed by the very key that signed the installed version. */
struct pkg_key { const char *label; bool vendor; uint8_t pub[32]; };
extern const struct pkg_key pkg_keys[];
extern const int pkg_key_count;
void pkg_key_fingerprint(const uint8_t pub[32], char out[17]);
/* Is this an installed app whose signing key is a vendor key of the running system? False for anything unknown.
 * Takes no lock: the sandbox calls it while it holds its own. */
bool pkg_signer_is_vendor(const char *id);

/* Start menu provider: installed apps in the order of pkg_list. The strings and the icon stay valid until
 * a call after pkg_generation() has changed. For the display server only: there is one copy of the list. */
struct pkg_menu_item {
    const char *label, *cmd;
    const void *icon;                       /* APPICON_BYTES bytes, or NULL */
    bool command_line;                      /* named, but never offered in the menu */
};
int  pkg_menu_item(int index, struct pkg_menu_item *out);     /* 0, or -1 past the end; cheap (cached) */

/* ---- system calls (kernel/pkg_sys.c; user side: user/lib/pkg.c, which gives apps pkg_list, pkg_info,
 * pkg_generation, pkg_install and pkg_remove with the signatures above) ----
 * A call returns 0, a negative errno when the call itself failed (bad pointer, permission class refused), or a
 * positive number n for the package error -n (PKG_E_*). A system app sees every installed app, any other
 * caller only itself: for the rest, list, info and icon answer PKG_E_NOTFOUND as if they did not exist. Install and
 * remove need the "system" permission class and, like the shell command, root. Paths and ids are validated in the kernel. */
#define C3_pkg_list        0x1060  /* (index, struct pkg_info *out) */
#define C3_pkg_info        0x1061  /* (const char *id, struct pkg_info *out) */
#define C3_pkg_generation  0x1062  /* (): changes whenever the set of installed apps changes */
#define C3_pkg_install     0x1131  /* (const char *path, flags, struct pkg_info *out or NULL, uint8_t *icon or NULL): PKG_F_FORCE, PKG_F_VERIFY_ONLY */
#define C3_pkg_remove      0x1064  /* (const char *id, flags): PKG_F_PURGE */
#define C3_pkg_icon        0x1132  /* (const char *id, uint8_t *icon): as many bytes as the icon's format has */
#define C3_pkg_progress    0x1133  /* (struct pkg_progress *out, uint8_t *icon or NULL): the PKG_F_BACKGROUND job */
/* The same three for programs built for ABI 10 and older, whose icon buffers hold APPICON_V2_BYTES: an icon of
 * format 3 counts as no icon (info.icon is 0, C3_pkg_icon_abi10 answers PKG_E_NOTFOUND). */
#define C3_pkg_install_abi10   0x1063
#define C3_pkg_icon_abi10      0x1065
#define C3_pkg_progress_abi10  0x1066
#define C3_pkg_plan        0x1067  /* (const char *path, struct pkg_plan *out) */
#define C3_pkg_users       0x1068  /* (const char *id, char ids[][32], int max): a system app only */
#define C3_pkg_repo_add    0x1069  /* (const char *url, const char *list, size_t n, const uint8_t sig[64]) */
#define C3_pkg_repo_update 0x106A  /* (const char *id, const char *list, size_t n, const uint8_t sig[64]) */
#define C3_pkg_repo_remove 0x106B  /* (const char *id) */
#define C3_pkg_repo_get    0x106C  /* (int index, struct pkg_repo *out) */
#define C3_pkg_repo_text   0x106D  /* (const char *id, char *out, size_t max): the length */
#define C3_pkg_source      0x106F  /* (const char *app_id, char repo[33]): a system app only */
#define C3_pkg_install_repo 0x106E /* (const char *path, const char *id, const char *app, struct pkg_info *out or NULL) */
#define C3_pkg_codecs      0x10D1  /* (op, arg): PKG_CODECS_*; a system app only */
enum { PKG_CODECS_STATE,                    /* (struct pkg_codecs *out) */
       PKG_CODECS_BEGIN, PKG_CODECS_REMOVE,  /* () */
       PKG_CODECS_COMMIT };                  /* (const char *folder) */
#define C3_pkg_needed_by   0x10D0  /* (const char *path, char ids[][32], int max): a system app only */
