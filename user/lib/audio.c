/* Sound for apps: the raw calls on the device files /dev/dsp and /dev/mixer (docs/audio-design.md). The
 * requests and their meaning are in audio/dsp_core.h; the Rust module rust/c3apps/src/audio.rs is built on
 * these. Results are the kernel's: a value, or a negative errno. */
#include "c3os.h"
#include "c3sys.h"

#define AT_FDCWD    (-100)
#define F_GETFL     3
#define F_SETFL     4
#define O_NONBLOCK  04000

/* flags: Linux O_* values (0 read, 1 write, 04000 without waiting) */
int snd_open(const char *path, int flags) { return (int)SC4(SYS_openat, AT_FDCWD, path, flags, 0644); }
long snd_ioctl(int fd, unsigned long request, void *arg) { return SC3(SYS_ioctl, fd, request, arg); }
long snd_write(int fd, const void *buf, unsigned long n) { return SC3(SYS_write, fd, buf, n); }
long snd_read(int fd, void *buf, unsigned long n) { return SC3(SYS_read, fd, buf, n); }
void snd_close(int fd) { SC1(SYS_close, fd); }

int snd_set_nonblock(int fd, int on)
{
    long fl = SC3(SYS_fcntl, fd, F_GETFL, 0);
    if (fl < 0) return (int)fl;
    return (int)SC3(SYS_fcntl, fd, F_SETFL, on ? fl | O_NONBLOCK : fl & ~(long)O_NONBLOCK);
}
