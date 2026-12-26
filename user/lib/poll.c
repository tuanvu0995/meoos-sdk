/* Waiting for several things: ppoll() and eventfd2() behind the c3os.h names */
#include "c3os.h"
#include "c3sys.h"

int c3_poll(struct c3_pollfd *fds, unsigned n, int timeout_ms)
{
    int64_t ts[2] = { timeout_ms / 1000, (int64_t)(timeout_ms % 1000) * 1000000 };
    return (int)SC3(SYS_ppoll, fds, n, timeout_ms < 0 ? 0 : (long)ts);
}

int c3_eventfd(unsigned initial, int flags) { return (int)SC2(SYS_eventfd2, initial, flags); }
