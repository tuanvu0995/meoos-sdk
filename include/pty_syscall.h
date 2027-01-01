/* pty_syscall.h - the pty as processes see it: numbers shared by the kernel (kernel/pty_sys.c) and the
 * user library (user/lib/pty.c). The master end is a file descriptor. See docs/pty-design.md.
 * The pty's private system call range is 0x1040 - 0x104F. */
#pragma once
#include <stdint.h>

#define SYS_PTY_OPEN    0x1040  /* (): a new pty; returns the master fd. Needs the "system" permission */
#define SYS_PTY_READ    0x1041  /* (fd, void *buf, n, timeout_ms): output of the session. Bytes read; 0 = the
                                   session ended; -EAGAIN = nothing within the timeout (0 = do not wait) */
#define SYS_TTY_OPEN    0x1042  /* (): a descriptor of the terminal behind the caller's command: read() gives the keys
                                   as typed, TIOCGWINSZ its size. Refused when the output is not a terminal, or no
                                   shell watches one. -ENOTTY then. See docs/text-tools.md (less) */
#define SYS_PTY_TEST    0x104F  /* (what): only in kernels built with -DPTY_TEST (kernel/pty_test.c), else -ENOSYS */
enum { PTY_TEST_UNPRIV = 1,     /* the caller stops being a system app: the permission hook now sees it */
       PTY_TEST_TTYSIZE };      /* size of the pty behind the caller's terminal: cols << 16 | rows, or -ENOTTY */

/* ioctl requests on the master fd */
#define TIOCGWINSZ      0x5413  /* (struct winsize *): as on Linux */
#define TIOCSWINSZ      0x5414
#define PTY_IOC_SPAWN   0xC301  /* (const char *line): start the session, an interactive shell when line is
                                   NULL or empty; returns its pid. Needs the "system"
                                   permission, checked on the caller whoever opened the fd */
#define PTY_IOC_SPAWN_IN 0xC302 /* (const char *dir): PTY_IOC_SPAWN of an interactive shell that starts in dir
                                   instead of home. Same permission. A dir that the caller may not read or the
                                   user cannot enter starts in home; a bad pointer is -EFAULT */

struct winsize { uint16_t ws_row, ws_col, ws_xpixel, ws_ypixel; };
