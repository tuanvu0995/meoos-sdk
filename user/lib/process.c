/* Starting programs and talking to them (include/c3os_syscall.h; docs/apps.md). Every call returns 0 or a
 * positive value, or -errno. Pipe ends are read, written and closed with vfs_read, vfs_write and vfs_close. */
#include "c3os.h"
#include "c3sys.h"

#define F_GETFL 3
#define F_SETFL 4

int pipe2(int fds[2], int flags) { return (int)SC2(SYS_pipe2, fds, flags); }

int c3_spawn(const struct c3_spawn *req) { return (int)SC2(C3_spawn, req, sizeof(*req)); }

int waitpid(int pid, int *status, int options) { return (int)SC4(SYS_wait4, pid, status, options, 0); }

int proc_kill(int pid) { return (int)SC2(SYS_kill, pid, 9); }

int setpgid(int pid, int group) { return (int)SC2(154 /* setpgid */, pid, group); }
int getpgid(int pid) { return (int)SC1(155 /* getpgid */, pid); }
int killpg(int group, int sig) { return (int)SC2(SYS_kill, -group, sig); }

int tcsetpgrp(int fd, int group) { return (int)SC3(29 /* ioctl */, fd, 0x5410 /* TIOCSPGRP */, &group); }

int tcgetpgrp(int fd)
{
    int group = 0, r = (int)SC3(29 /* ioctl */, fd, 0x540F /* TIOCGPGRP */, &group);
    return r ? r : group;
}

int fd_nonblock(int fd, bool on)
{
    long flags = SC2(SYS_fcntl, fd, F_GETFL);
    if (flags < 0) return (int)flags;
    flags = on ? flags | C3_O_NONBLOCK : flags & ~(long)C3_O_NONBLOCK;
    return (int)SC3(SYS_fcntl, fd, F_SETFL, flags);
}
