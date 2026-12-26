/* Process start-up and the calls that are one system call each */
#include "kernel.h"
#include "c3sys.h"
#include "pty_syscall.h"      /* SYS_TTY_OPEN, TIOCGWINSZ, struct winsize */

int main(int argc, char **argv);
void __c3_gfx_init(void);

static char **environ_;

void __c3_start(uint64_t *sp)
{
    int argc = (int)sp[0];
    char **argv = (char **)(sp + 1);
    environ_ = argv + argc + 1;
    __c3_gfx_init();
    exit(main(argc, argv));
}

const char *getenv(const char *name)
{
    size_t n = strlen(name);
    for (char **e = environ_; e && *e; e++)
        if (!strncmp(*e, name, n) && (*e)[n] == '=') return *e + n + 1;
    return NULL;
}

void exit(int code) { for (;;) SC1(SYS_exit_group, code); }

void abort(void)
{
    kprintf("abort() called");
    exit(134);
}

void __assert_func(const char *file, int line, const char *func, const char *expr)
{
    kprintf("assertion failed: %s (%s:%d %s)", expr ? expr : "?", file ? file : "?", line, func ? func : "?");
    exit(134);
}

void console_write(const char *text, size_t n) { SC3(SYS_write, 1, text, n); }      /* fd 1: the terminal */
int  getpid(void) { return (int)SC0(SYS_getpid); }
int  getppid(void) { return (int)SC0(SYS_getppid); }
int  getuid(void) { return (int)SC0(SYS_getuid); }
const char *build_date(void) { return __DATE__; }  /* this library is built with the system it ships in */
/* The results are the kernel's KILL_* values (include/kernel.h): -1 no such task, -2 essential, -3 not allowed */
static int kill_result(long r) { return r == 0 ? 0 : r == -C3_EBUSY ? -2 : r == -C3_EPERM || r == -C3_EACCES ? -3 : -1; }
int  task_kill(int pid) { return kill_result(SC2(SYS_kill, pid, 9)); }
int  task_kill_serial(int pid, uint32_t serial) { return kill_result(SC2(C3_task_kill_serial, pid, serial)); }
const char *task_kill_strerror(int err)
{
    return err == 0 ? "ended" : err == -2 ? "essential system task, cannot be ended" :
           err == -3 ? "Operation not permitted" : "No such process";
}
int  app_launch(const char *line) { return (int)SC1(C3_launch, line); }
long c3_batch(struct c3_call *calls, int n) { return SC2(C3_batch, calls, n); }
long c3_raw(long nr, long a0, long a1, long a2, long a3, long a4, long a5) { return c3_syscall(nr, a0, a1, a2, a3, a4, a5); }

/* ---- time: read from the CPU counter and the shared page, no system call ---- */
/* Never goes backwards within the process: the counter can (see platform_time_us() in the kernel, docs/time.md),
 * and "now - start" in unsigned numbers would then be huge. */
uint64_t micros(void)
{
    static uint64_t latest;
    uint64_t seen = __atomic_load_n(&latest, __ATOMIC_ACQUIRE);
    uint64_t c = c3_counter(), f = c3_sys()->timer_hz;
    uint64_t now = (c / f) * 1000000u + (c % f) * 1000000u / f;
    while (now > seen)
        if (__atomic_compare_exchange_n(&latest, &seen, now, true, __ATOMIC_RELEASE, __ATOMIC_RELAXED)) return now;
    return seen;
}
uint32_t millis(void) { return (uint32_t)(micros() / 1000); }

uint32_t time_now(void)
{
    if (!c3_sys()->clock_known) return 0;
    return (uint32_t)((uint64_t)((int64_t)micros() + c3_sys()->realtime_offset_us) / 1000000u);
}

int time_format(char *buf, size_t n, uint32_t t, bool utc) { return (int)SC4(C3_time_format, buf, n, t, utc); }

void sleep_ms(uint32_t ms)
{
    int64_t ts[2] = { ms / 1000, (int64_t)(ms % 1000) * 1000000 };
    SC2(SYS_nanosleep, ts, 0);
}
void task_sleep(uint32_t ms) { sleep_ms(ms); }
void task_exit(void) { exit(1); }

/* ---- terminal ---- */
static void out_put(void *ctx, char c)
{
    struct { char buf[256]; int n; int fd; } *o = ctx;
    o->buf[o->n++] = c;
    if (o->n == (int)sizeof(o->buf)) { SC3(SYS_write, o->fd, o->buf, o->n); o->n = 0; }
}

int printf(const char *fmt, ...)
{
    struct { char buf[256]; int n; int fd; } o;
    o.n = 0; o.fd = 1;
    va_list ap;
    va_start(ap, fmt);
    kvfmt(out_put, &o, fmt, ap);
    va_end(ap);
    if (o.n) SC3(SYS_write, 1, o.buf, o.n);
    return 0;
}

void kprintf(const char *fmt, ...)
{
    char buf[200];
    va_list ap;
    va_start(ap, fmt);
    int n = vsnprintf(buf, sizeof(buf), fmt, ap);
    va_end(ap);
    SC2(C3_log, buf, n < (int)sizeof(buf) ? n : (int)sizeof(buf) - 1);
}

int  puts(const char *s) { printf("%s\n", s); return 0; }
int  putchar(int c) { char ch = (char)c; SC3(SYS_write, 1, &ch, 1); return c; }
int  getchar(void) { return (int)SC0(C3_getchar); }
/* The terminal behind the command, for a pager: a descriptor for its keys, and its size */
int  tty_open(void) { return (int)SC0(SYS_TTY_OPEN); }
int  tty_size(int fd, int *rows, int *cols)
{
    struct winsize ws;
    long r = SC3(SYS_ioctl, fd, TIOCGWINSZ, &ws);
    if (r < 0) return (int)r;
    *rows = ws.ws_row;
    *cols = ws.ws_col;
    return 0;
}
bool key_pressed(void) { return SC1(C3_app_ctl, C3_APP_KEY_PRESSED) > 0; }
bool app_input_ended(void) { return SC1(C3_app_ctl, C3_APP_INPUT_ENDED) > 0; }
void app_raw(bool on) { SC2(C3_app_ctl, C3_APP_RAW, on); }
void app_background(void) { SC1(C3_app_ctl, C3_APP_BACKGROUND); }
bool app_in_background(void) { return SC1(C3_app_ctl, C3_APP_IN_BACKGROUND) > 0; }

int readline(const char *prompt, char *buf, int max)
{
    if (max > 0) buf[0] = 0;
    if (max < 2) return -1;
    if (prompt) SC3(SYS_write, 1, prompt, strlen(prompt));
    long n = SC3(SYS_read, 0, buf, max - 1);
    if (n <= 0) return -1;
    if (buf[n - 1] == '\n') n--;
    buf[n] = 0;
    return (int)n;
}
