/* Waiting for several things: ppoll() and eventfd2() behind the c3os.h names */
#include "c3os.h"
#include "c3sys.h"

int c3_poll(struct c3_pollfd *fds, unsigned n, int timeout_ms)
{
    int64_t ts[2] = { timeout_ms / 1000, (int64_t)(timeout_ms % 1000) * 1000000 };
    return (int)SC3(SYS_ppoll, fds, n, timeout_ms < 0 ? 0 : (long)ts);
}

int c3_eventfd(unsigned initial, int flags) { return (int)SC2(SYS_eventfd2, initial, flags); }

/* A descriptor that gives a record each time something is made or removed in the folder: read() waits for one.
 * inotify_init1() and inotify_add_watch() behind one call. */
int c3_watch_folder(const char *path)
{
    int fd = (int)SC1(26 /* inotify_init1 */, 0);
    if (fd < 0) return fd;
    int r = (int)SC3(27 /* inotify_add_watch */, fd, path, 0x100 | 0x200 /* IN_CREATE | IN_DELETE */);
    if (r < 0) {
        vfs_close(fd);
        return r;
    }
    return fd;
}
