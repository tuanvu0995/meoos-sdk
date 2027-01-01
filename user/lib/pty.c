/* Pseudo-terminals for apps: the master-end calls of include/pty.h on top of the system calls
 * (include/pty_syscall.h). The handle is the master file descriptor. */
#include "c3os.h"
#include "c3sys.h"
#include "pty_syscall.h"

int pty_open(void)
{
    long fd = SC0(SYS_PTY_OPEN);
    return fd < 0 ? -1 : (int)fd;
}

void pty_close(int h) { SC1(SYS_close, h); }

/* bytes read; 0 = nothing within the timeout; -1 = the session ended */
int pty_read(int h, void *buf, int n, uint32_t timeout_ms)
{
    long r = SC4(SYS_PTY_READ, h, buf, n, timeout_ms);
    return r > 0 ? (int)r : r == -C3_EAGAIN || n <= 0 ? 0 : -1;
}

/* bytes accepted (the key buffer is small); never waits */
int pty_write(int h, const void *buf, int n)
{
    long r = SC3(SYS_write, h, buf, n);
    return r >= 0 ? (int)r : r == -C3_EAGAIN ? 0 : -1;
}

int pty_set_winsize(int h, int cols, int rows)
{
    struct winsize ws = { (uint16_t)rows, (uint16_t)cols, 0, 0 };
    return SC3(SYS_ioctl, h, TIOCSWINSZ, &ws) < 0 ? -1 : 0;
}

int pty_get_winsize(int h, int *cols, int *rows)
{
    struct winsize ws;
    if (SC3(SYS_ioctl, h, TIOCGWINSZ, &ws) < 0) return -1;
    *cols = ws.ws_col;
    *rows = ws.ws_row;
    return 0;
}

int pty_spawn(int h, const char *line)
{
    long pid = SC3(SYS_ioctl, h, PTY_IOC_SPAWN, line);
    return pid < 0 ? -1 : (int)pid;
}

int pty_spawn_in(int h, const char *dir)
{
    long pid = SC3(SYS_ioctl, h, PTY_IOC_SPAWN_IN, dir);
    return pid < 0 ? -1 : (int)pid;
}
