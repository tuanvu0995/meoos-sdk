/* keyapp.h - what KeyApp, the encrypted vault, needs from the system besides the ordinary app API, and what
 * the system may ask of its storage. See docs/keyapp-design.md.
 *
 * The first three functions exist twice under the same name: in the kernel (lib/keyapp_sys.c), and in the C
 * library for apps (user/lib/keyapp.c), where each is one system call (proc/sys_keyapp.c). The account they act
 * for is always the one the caller runs as, taken from the kernel's record of the task, never an argument. */
#pragma once
#include <stddef.h>

#define KEYAPP_ID       "keyapp"    /* the system app that may make the calls below; every other process gets -EACCES */
#define KEYAPP_DIR_MAX  32          /* room for "/data/keyapp/<uid>" */
#define KEYAPP_NAME_MAX 24          /* room for an account name (USER_NAME_MAX) */
#define KEYAPP_PW_MAX   256         /* longest password taken, in bytes: what the toolkit's password field holds */

/* ---- system calls: block 0x10B0-0x10BF (the registry is in docs/syscall-design.md) ---- */
#define C3_keyapp_account   0x10B0  /* (char *name, max) */
#define C3_keyapp_verify    0x10B1  /* (const char *password, int *wait_s) */
#define C3_keyapp_vault_dir 0x10B2  /* (char *dir, max, create) */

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

#ifndef C3_USER
/* Destroy the vault of a REMOVED account: /data/keyapp/<uid>/vault.kv, vault.tmp and the folder. The secrets
 * cannot be recovered afterwards. Root only, and only for a uid that no longer has an account.
 * 0 = removed, or a negative VE_ error with nothing or only part removed (see lib/keyapp_sys.c). */
int keyapp_vault_remove(int uid);
#endif
