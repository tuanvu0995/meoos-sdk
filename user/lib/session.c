/* The graphical session for programs (include/session.h, docs/login-lock.md): the same names as in the
 * kernel, on top of the system calls 0x10C0-0x10CF. Nothing here decides anything: the kernel checks every
 * call. There is no call that signs in or unlocks. */
#include "c3os.h"
#include "c3sys.h"
#include "session_syscall.h"

int session_state(void)             { return SESSION_STATE(SC0(C3_session_state)); }
uint32_t session_lock_count(void)   { return SESSION_LOCKS(SC0(C3_session_state)); }
uint64_t session_state_locks(void)  { return (uint64_t)SC0(C3_session_state); }
int session_lock(void)              { return SC0(C3_session_lock) < 0 ? -1 : 0; }
int session_idle_inhibit(int window, bool on) { return SC2(C3_session_idle_inhibit, window, on) < 0 ? -1 : 0; }
int session_logout(void)            { return SC0(C3_session_logout) < 0 ? -1 : 0; }

/* SESSION_PW_OK 0, SESSION_PW_WRONG -1 (also: not allowed to ask), SESSION_PW_WAIT -2 */
int session_verify(const char *user, const char *password, int *wait_s)
{
    int wait = 0;
    long r = SC3(C3_session_verify, user, password, &wait);
    if (wait_s) *wait_s = r == 2 ? wait : 0;
    return r == 0 ? 0 : r == 2 ? -2 : -1;
}

/* SESSION_PW_OK 0, or a negative SESSION_PW_* of include/session.h */
int session_change_password(const char *user, const char *old_password, const char *new_password, int *wait_s)
{
    int wait = 0;
    long r = SC4(C3_session_password, user, old_password, new_password, &wait);
    if (wait_s) *wait_s = r == 2 ? wait : 0;
    if (r >= 0) return -(int)r;
    return r == -C3_EINVAL ? -4 : -3;       /* too long a password: invalid; not allowed to ask: refused */
}

/* SESSION_ADMIN_*; a caller that may not ask is refused */
int session_admin_request(const char *action, const char *target)
{
    long r = SC2(C3_session_admin, action, target);
    return r < 0 ? 2 : (int)r;
}
