/* c3os.h - the C API for apps that run as processes. Link with libc3.a and user/app.ld.
 * The Rust crates are a thin layer over exactly these functions, so C and Rust apps can do the same things.
 *
 *     #include "c3os.h"
 *     int main(int argc, char **argv) { printf("Hello, %s!\n", argc > 1 ? argv[1] : "world"); return 0; }
 *
 * Windows and drawing: win.h and gfx.h. Settings: settings.h. Raw system calls: c3sys.h. */
#pragma once
#include <stdint.h>
#include <stddef.h>
#include <stdarg.h>
#include <stdbool.h>
#include "c3os_syscall.h"

/* ---- strings and memory ---- */
void  *memset(void *d, int c, size_t n);
void  *memcpy(void *d, const void *s, size_t n);
void  *memmove(void *d, const void *s, size_t n);
int    memcmp(const void *a, const void *b, size_t n);
size_t strlen(const char *s);
int    strcmp(const char *a, const char *b);
int    strncmp(const char *a, const char *b, size_t n);
size_t strlcpy(char *d, const char *s, size_t n);
char  *strchr(const char *s, int c);
char  *strrchr(const char *s, int c);
char  *strcpy(char *d, const char *s);
char  *strstr(const char *h, const char *n);
size_t strspn(const char *s, const char *accept);
size_t strcspn(const char *s, const char *reject);
bool   parse_u32(const char *s, uint32_t *out);
int    atoi(const char *s);
int    snprintf(char *buf, size_t n, const char *fmt, ...) __attribute__((format(printf, 3, 4)));
int    vsnprintf(char *buf, size_t n, const char *fmt, va_list ap);
int    ksnprintf(char *buf, size_t n, const char *fmt, ...) __attribute__((format(printf, 3, 4)));

int *__errno_location(void);     /* each thread's own (user/lib/thread.c) */
#define errno (*__errno_location())     /* C3_ENOMEM after malloc, calloc or realloc returned NULL */
void  *malloc(size_t n);
void  *calloc(size_t n, size_t size);
void  *realloc(void *p, size_t n);
void   free(void *p);

/* ---- terminal ---- */
int  printf(const char *fmt, ...) __attribute__((format(printf, 1, 2)));
int  puts(const char *s);
int  putchar(int c);
int  getchar(void);                     /* one key; -1 if there is no terminal */
bool key_pressed(void);
bool app_input_ended(void);             /* nothing waiting and nothing will come (end of a pipe, no terminal) */
int  readline(const char *prompt, char *buf, int max);     /* length, or -1 at the end of input */
void app_raw(bool on);
void app_background(void);              /* give the terminal back and keep running */
bool app_in_background(void);
void kprintf(const char *fmt, ...) __attribute__((format(printf, 1, 2)));    /* to the system log */

/* ---- process ---- */
void exit(int code) __attribute__((noreturn));
void abort(void) __attribute__((noreturn));
int  getpid(void);
int  getppid(void);                     /* the task that started this one */
int  getuid(void);                      /* the user this process runs as */
const char *build_date(void);                       /* "Dec 24 2026": the day this system was built; a clock that
                                                       shows an earlier day is wrong */
void console_write(const char *text, size_t n);     /* text without a terminating 0, to the terminal */
int  task_kill(int pid);                /* end another app (needs the "system" permission): 0, or a negative reason */
int  task_kill_serial(int pid, uint32_t serial);    /* only the task with this serial (/proc/tasks, SERIAL) */
const char *task_kill_strerror(int err);
/* Starting programs (user/lib/process.c, include/c3os_syscall.h): 0 or more, or -errno */
int  pipe2(int fds[2], int flags);                  /* flags: C3_O_NONBLOCK */
int  c3_spawn(const struct c3_spawn *req);          /* the child's pid; system apps only */
int  waitpid(int pid, int *status, int options);    /* own children: pid > 0 or -1; options: C3_WNOHANG */
int  proc_kill(int pid);                            /* kill(2); of an own child it needs no permission */
/* Process groups (docs/kernel/signals.md, "Process groups"). All answer 0 or a group, else -errno. */
int  setpgid(int pid, int group);                   /* the caller (0) or a child; group 0: of its own number */
int  getpgid(int pid);                              /* of the caller (0) or a descendant */
int  killpg(int group, int sig);
int  tcsetpgrp(int fd, int group);                  /* who gets the terminal's Ctrl-C */
int  tcgetpgrp(int fd);
int  fd_nonblock(int fd, bool on);
const char *getenv(const char *name);
int  app_launch(const char *command_line);                  /* start an app; its pid or a negative error */

/* ---- waiting for several things (user/lib/poll.c): ppoll() of Linux ---- */
struct c3_pollfd { int32_t fd; int16_t events, revents; };
enum { C3_POLLIN = 1, C3_POLLOUT = 4, C3_POLLERR = 8, C3_POLLHUP = 16, C3_POLLNVAL = 32 };     /* Linux's */
int  c3_watch_folder(const char *path);        /* read(): waits until something is made or removed in it; <0: -errno */
int  c3_poll(struct c3_pollfd *fds, unsigned n, int timeout_ms);   /* timeout -1: no limit; how many are ready, 0
                                                                     when the time is up, or -errno */
int  c3_eventfd(unsigned initial, int flags);       /* flags: C3_EFD_*; a descriptor or -errno */
int  win_event_fd(void);                /* readable while a window of this program has an event (or is gone) */
int  win_events_buffered(void);         /* 1: win_wait() already holds events that the descriptor no longer shows */

/* ---- sound: the device files /dev/dsp and /dev/mixer (user/lib/audio.c; requests in audio/dsp_core.h) ---- */
int  snd_open(const char *path, int flags);     /* flags: Linux O_* values; a descriptor or a negative errno */
long snd_ioctl(int fd, unsigned long request, void *arg);
long snd_write(int fd, const void *buf, unsigned long n);
long snd_read(int fd, void *buf, unsigned long n);
int  snd_set_nonblock(int fd, int on);
void snd_close(int fd);

/* ---- time ---- */
uint32_t millis(void);                  /* milliseconds since boot; no system call */
uint64_t micros(void);
void     sleep_ms(uint32_t ms);
uint32_t time_now(void);                /* UTC seconds since 1970, 0 while the clock is not set; no system call */
int      time_format(char *buf, size_t n, uint32_t t, bool utc);

/* ---- files (negative results are -errno, see vfs_strerror) ---- */
#define VPATH_MAX 1024      /* bytes of a path and of a name, the final 0 included (include/vfs.h) */
#define VNAME_MAX 256
enum { VO_READ = 1, VO_WRITE = 2, VO_CREAT = 4, VO_TRUNC = 8, VO_APPEND = 16, VO_EXCL = 32 };
enum { VT_FILE = 1, VT_DIR = 2, VT_DEV = 3, VT_LINK = 4, VT_FIFO = 5, VT_SOCK = 6 };        /* VT_LINK: a symbolic link itself */
/* The same layout as the kernel's include/vfs.h (C3_readdir2 copies struct vdirent as it is). Times: seconds since
 * 1970-01-01 UTC plus nanoseconds; 0 seconds = unknown. */
struct vstat {
    uint64_t size;
    int64_t  atime, mtime, ctime;
    uint32_t atime_ns, mtime_ns, ctime_ns;
    uint8_t  type;
    uint16_t uid, gid, mode;
    uint32_t nlink;                     /* names of the file (hard links); 1 for a folder */
};
struct vdirent { char name[VNAME_MAX]; uint64_t size; uint8_t type; uint16_t uid, gid, mode; };
/* rust/meokit/src/fs.rs declares both structs too and asserts these sizes: change all of them together */
_Static_assert(sizeof(struct vstat) == 56 && sizeof(struct vdirent) == 272, "layout shared with programs");
int  vfs_open(const char *path, int flags);
int  vfs_read(int fd, void *buf, uint32_t n);
int  vfs_write(int fd, const void *buf, uint32_t n);
int  vfs_close(int fd);
int  vfs_fsync(int fd);                 /* the file is on stable storage when this returns 0 */
int  vfs_sync(void);                    /* ... everything written so far */
int  vfs_stat(const char *path, struct vstat *st);   /* a symbolic link is described itself */
int  vfs_fstat(int fd, struct vstat *st);            /* the open file */

/* Symbolic links (docs/links-design.md). vfs_open() follows a link at the end of a path, vfs_stat() does not.
 * rust/meokit/src/fs.rs declares these too: change them together. All answer 0 or a negative errno value. */
int  vfs_stat_follow(const char *path, struct vstat *st);      /* what the path leads to */
int  vfs_open_nofollow(const char *path, int flags);           /* a link at the end: -C3_ELOOP */
int  vfs_link_text(const char *path, char *buf, int max);      /* what a link says, ended with 0: its length */
/* The path with no link in it, of something that exists, after the check of an open for reading (for_write: for
 * writing): the bytes written with the final 0 */
int  vfs_real_path(const char *path, char *out, int max, int for_write);
int  vfs_fchown(int fd, uint16_t uid, uint16_t gid);           /* root only */
int  vfs_fchmod(int fd, uint16_t mode);
/* A folder held open, reached without any link. Names in it are one name each and a link among them is never
 * followed, so what is done through the descriptor stays in that folder. Close it with vfs_close(). */
int  vfs_folder_open(const char *path);
int  vfs_folder_open_at(int dir, const char *name);
int  vfs_folder_again(int dir);             /* the same folder once more, to list it from the start */
int  vfs_open_at(int dir, const char *name, int flags);
int  vfs_stat_at(int dir, const char *name, struct vstat *st);
int  vfs_mkdir_at(int dir, const char *name);
int  vfs_remove_at(int dir, const char *name, int is_dir);
int  vfs_rename_at(int dir, const char *name, int to_dir, const char *to_name);
int  vfs_link_text_at(int dir, const char *name, char *buf, int max);
/* The next entries of a folder opened with the calls above, up to max of them: how many, 0 at the end */
int  vfs_folder_read(int dir, struct vdirent *entries, int max);
int  vfs_opendir(const char *path);
int  vfs_readdir(int fd, struct vdirent *de);       /* 1 = entry, 0 = end, <0 = error */
int  vfs_mkdir(const char *path);
int  vfs_create_private(const char *path);       /* a new file only its owner can use (0600) */
int  vfs_mkdir_private(const char *path);        /* a new folder only its owner can use (0700) */
int  tty_open(void);                             /* the terminal behind the command: keys; negative: none */
int  tty_size(int fd, int *rows, int *cols);
int  vfs_chmod(const char *path, uint16_t mode);
int  vfs_chown(const char *path, uint16_t uid, uint16_t gid);
int  vfs_remove(const char *path);
int  vfs_rename(const char *from, const char *to);
int  vfs_link(const char *from, const char *to);     /* a second name (hard link); 0 or a negative errno value */
int  vfs_symlink(const char *target, const char *path);   /* a symbolic link with this text; 0 or a negative errno */
int  vfs_symlink_at(const char *target, int dir, const char *name);
int  vfs_trash(const char *path);                   /* move to the Trash of its volume; 0 or a negative errno value */
int  vfs_chdir(const char *path);
int  vfs_getcwd(char *buf, int max);              /* the working folder; 0 or more, or -errno */
int  vfs_statfs(uint32_t *block_size, uint64_t *blocks, uint64_t *used);
int  vfs_statfs_at(const char *path, uint32_t *block_size, uint64_t *blocks, uint64_t *used);    /* of the volume it is on */
int64_t vfs_seek(int fd, int64_t off, int whence);  /* whence 0/1/2 = start/current/end; the new position */
int64_t lseek(int fd, int64_t off, int whence);     /* POSIX names; offsets and positions are 64-bit */
int  fsync(int fd);                                 /* what was written to this file is on the disk when it returns */
int  fdatasync(int fd);
const char *vfs_strerror(int err);
int  file_read(const char *path, void *buf, int max);
int  file_write(const char *path, const void *data, int len);
int  file_append(const char *path, const void *data, int len);

/* ---- several system calls in one trap (c3os_syscall.h: struct c3_call) ---- */
struct c3_call;
long c3_batch(struct c3_call *calls, int n);
/* A system call by the kernel's number (c3os_syscall.h), whatever number the architecture's programs pass for it */
long c3_raw(long nr, long a0, long a1, long a2, long a3, long a4, long a5);
