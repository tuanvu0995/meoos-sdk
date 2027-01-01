/* keyapp.h - what KeyApp, the encrypted vault, needs from the system besides the ordinary app API, and what
 * the system may ask of its storage. See docs/keyapp-design.md.
 *
 * The first three functions exist twice under the same name: in the kernel (lib/keyapp_sys.c), and in the C
 * library for apps (user/lib/keyapp.c), where each is one system call (proc/sys_keyapp.c). The account they act
 * for is always the one the caller runs as, taken from the kernel's record of the task, never an argument. */
#pragma once
#include <stddef.h>
#include <stdint.h>

#define KEYAPP_ID       "keyapp"    /* the system app that may make the calls below; every other process gets -EACCES */
#define KEYAPP_DIR_MAX  32          /* room for "/data/keyapp/<uid>" */
#define KEYAPP_NAME_MAX 24          /* room for an account name (USER_NAME_MAX) */
#define KEYAPP_PW_MAX   256         /* longest password taken, in bytes: what the toolkit's password field holds */

/* ---- system calls: block 0x10B0-0x10BF (the registry is in docs/syscall-design.md) ---- */
#define C3_keyapp_account   0x10B0  /* (char *name, max) */
#define C3_keyapp_verify    0x10B1  /* (const char *password, int *wait_s) */
#define C3_keyapp_vault_dir 0x10B2  /* (char *dir, max, create) */
/* Web passwords of other apps (docs/keyapp-design.md, "Web passwords"; 0x10B4 and 0x10B5 are not KeyApp's) */
#define C3_keyapp_ask       0x10B6  /* (win, const struct c3_keyapp_ask *, 0); (win, NULL, request) cancels */
#define C3_keyapp_take      0x10B7  /* (win, struct c3_keyapp_result *) */
#define C3_keyapp_agent     0x10B8  /* (op, ...): KEYAPP_AGENT_*, the "keyapp ask" the kernel started */
#define C3_keyapp_ctl       0x10B9  /* (op): KEYAPP_CTL_*, KeyApp only */

/* ---- web passwords ----
 * An app asks for one password to be saved or filled. The system starts KeyApp ("keyapp ask"), which asks the
 * user in a window of its own over the app's window. The answer arrives as WIN_EV_KEYAPP (button: KEYAPP_*,
 * key: the request number) and is fetched once with keyapp_take(). An app only ever gets back what it saved
 * itself. Only the main program of a package signed by the vendor may ask. */
#define KEYAPP_ORIGIN_MAX 256       /* "https://host[:port]" and its NUL */
#define KEYAPP_SECRET_MAX 256       /* an account or a password of a web page and its NUL */

enum { KEYAPP_SAVE = 1, KEYAPP_FILL = 2 };      /* c3_keyapp_ask.kind */

/* How a request ended */
enum {
    KEYAPP_CANCELLED = 0,   /* closed, locked, logged out, KeyApp ended */
    KEYAPP_SAVED,
    KEYAPP_FILLED,          /* the result carries the password */
    KEYAPP_NOT_NOW,
    KEYAPP_NEVER,           /* the user does not want to be asked about this site */
    KEYAPP_NONE,            /* fill: nothing is saved for this origin and account */
    KEYAPP_FAILED,          /* the vault cannot be written or read */
};

struct c3_keyapp_ask {
    uint32_t size;                          /* of this structure */
    uint32_t kind;
    char     origin[KEYAPP_ORIGIN_MAX];
    char     account[KEYAPP_SECRET_MAX];
    char     secret[KEYAPP_SECRET_MAX];     /* save only, empty for fill */
                                            /* a fill with an empty account offers all of the app's for the origin */
};

struct c3_keyapp_result {
    uint32_t size;
    uint32_t result;
    char     account[KEYAPP_SECRET_MAX];    /* KEYAPP_SAVED, _FILLED: the one the user agreed to */
    char     secret[KEYAPP_SECRET_MAX];     /* KEYAPP_FILLED only */
};

/* What "keyapp ask" is asked to show: the app's words from the kernel, the rest as the app gave it (checked) */
struct c3_keyapp_request {
    uint32_t id, kind;
    char     app_id[32];
    char     app_name[64];
    struct c3_keyapp_ask ask;
};

enum {
    KEYAPP_AGENT_REQUEST = 0,   /* (op, struct c3_keyapp_request *, timeout_ms): 1 one to show, 0 none, -ECANCELED end */
    KEYAPP_AGENT_ATTACH,        /* (op, win): put the dialog over the app's window */
    KEYAPP_AGENT_ANSWER,        /* (op, id, const struct c3_keyapp_result *) */
    KEYAPP_AGENT_PENDING,       /* (op, id): is that request still waiting for an answer? 1 or 0 */
};
enum {
    KEYAPP_CTL_LOCK = 0,        /* take the vault's write lock: 0, or -EBUSY; freed when its holder ends */
    KEYAPP_CTL_UNLOCK,
    KEYAPP_CTL_FORGET,          /* end the "keyapp ask" that holds the vault open */
};

/* Results. Negative = the system could not tell or do it (a negative errno value). */
enum { KEYAPP_PW_OK = 0, KEYAPP_PW_WRONG = 1, KEYAPP_PW_NONE = 2, KEYAPP_PW_WAIT = 3 };
enum { KEYAPP_DIR_OK = 0, KEYAPP_DIR_MISSING = 1, KEYAPP_DIR_UNSAFE = 2, KEYAPP_FILE_UNSAFE = 3 };

/* Name of the caller's account. KEYAPP_PW_NONE = it has no login password, else KEYAPP_PW_OK (a locked account too). */
int keyapp_account(char *name, size_t max);

/* Is this the login password of the caller's account? KEYAPP_PW_OK, _WRONG, _NONE (the account has no
 * password), or _WAIT: too many wrong attempts, nothing was checked, try again after *wait_s seconds. The check
 * and the wait are session_verify()'s (include/session.h). _OK is remembered until the screen is next locked:
 * keyapp_vault_dir() with create = 1 needs it. */
int keyapp_verify_password(const char *password, int *wait_s);

/* The folder of the caller's vault: writes its path to dir, checks it and, with create = 1, makes what is
 * missing. Nothing that exists is ever changed. KEYAPP_DIR_* / KEYAPP_FILE_UNSAFE; a negative errno value,
 * among others when create = 1 and the screen was locked since the password was verified. */
int keyapp_vault_dir(char *dir, size_t max, int create);

#ifdef C3_USER
/* Apps: ask for a password to be saved or filled for the window `win`, which has the focus. A fill needs a
 * click or key press of the last second that nothing has used; a save one of the last half minute. The request number, or -errno: EPERM not the moment or not that program, EBUSY one is already waiting,
 * EINVAL the origin, account or password is not acceptable. */
int keyapp_ask(int win, const struct c3_keyapp_ask *ask);
int keyapp_cancel(int win, int request);
int keyapp_take(int win, struct c3_keyapp_result *out);     /* 0, or -ENOENT: nothing to take */

/* KeyApp itself (KEYAPP_AGENT_*, KEYAPP_CTL_*) */
int keyapp_agent_request(struct c3_keyapp_request *out, uint32_t timeout_ms);
int keyapp_agent_attach(int win);
int keyapp_agent_answer(uint32_t id, const struct c3_keyapp_result *result);
int keyapp_agent_pending(uint32_t id);
int keyapp_ctl(int op);
#else
/* What a request must be (lib/keyapp_rules.c): the origin in its plain form, printable text */
int keyapp_ask_valid(const struct c3_keyapp_ask *ask);
#endif

#ifndef C3_USER
/* Destroy the vault of a REMOVED account: /data/keyapp/<uid>/vault.kv, vault.tmp and the folder. The secrets
 * cannot be recovered afterwards. Root only, and only for a uid that no longer has an account.
 * 0 = removed, or a negative VE_ error with nothing or only part removed (see lib/keyapp_sys.c). */
int keyapp_vault_remove(int uid);
#endif
