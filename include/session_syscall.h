/* session_syscall.h - the graphical session as processes see it: numbers shared by the kernel
 * (kernel/session_sys.c) and the user library (user/lib/session.c). See docs/login-lock.md.
 * The session's system call range is 0x10C0 - 0x10CF. No call here signs in or unlocks. */
#pragma once
#include <stdint.h>

#define C3_session_state    0x10C0  /* (): SESSION_STATE() and SESSION_LOCKS() of the result; every app */
#define C3_session_verify   0x10C1  /* (user, password, int *wait_s): 0 right, 1 wrong, 2 wait (*wait_s seconds);
                                       system apps with the "system" permission; a caller who is not root may
                                       check only the account it runs as */
#define C3_session_admin    0x10C2  /* (action, target): ask for an administrator's consent with the display server's
                                       dialog; system apps with the "system" permission. The result is SESSION_ADMIN_*
                                       of include/session.h; blocks until the dialog is answered */
#define C3_session_lock     0x10C3  /* (): lock the screen; system apps with the "system" permission */
#define C3_session_logout   0x10C4  /* (): end the session of the user the caller runs as (root: anybody's);
                                       system apps with the "system" permission */

#define C3_session_password 0x10C5  /* (user, old, new, int *wait_s): change the password of the account the caller runs as;
                                       system apps with the "system" permission. The result is SESSION_PW_* of
                                       include/session.h with the sign turned: 0 changed, 1 wrong old password,
                                       2 wait, 3 refused (another account, locked), 4 bad new password, 5 failed */

#define C3_session_idle_inhibit 0x10C6  /* (window, on): session_idle_inhibit(); system apps with the "system"
                                       permission that have not restricted themselves. 0 or -C3_EINVAL */

/* C3_session_state packs two values that belong together into one read: the state in the low 8 bits and
 * above them the number of times the screen was locked since boot (32 bits). Never negative. */
#define SESSION_STATE(v)    ((int)((v) & 0xFF))
#define SESSION_LOCKS(v)    ((uint32_t)((uint64_t)(v) >> 8))
