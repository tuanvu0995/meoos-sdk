/* The small C layer between meokit and glibc: the functions of the app C library (user/lib) that meovk and a
 * program like vk-triangle use, with the same names and meaning, on glibc and MeoOS's system calls
 * (docs/vulkan-package.md). An app that uses more of meokit needs more of them; the linker names each one that
 * is missing. */
#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>
#include "c3os_syscall.h"
#include "win.h"
#include "meoos.h"

_Static_assert(WIN_EV_RESIZE == 10 && WIN_EV_CLOSE == 7, "src/lib.rs has its own copies of the numbers");

void meoos_vulkan_setup(void) { meoos_vulkan_env(); }

void *kmalloc(size_t n) { return malloc(n); }
void kfree(void *p) { free(p); }
void console_write(const char *text, size_t n) { if (write(1, text, n) < 0) return; }
void c_exit(int code) { exit(code); }
void task_sleep(uint32_t ms) { usleep((useconds_t)ms * 1000); }

void kprintf(const char *fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    vfprintf(stderr, fmt, ap);
    va_end(ap);
}

uint32_t millis(void)
{
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint32_t)((uint64_t)t.tv_sec * 1000 + (uint64_t)t.tv_nsec / 1000000);
}

/* One window at a time */
static struct c3_surface surface;
static bool resized;                    /* the display server has new pixels for the window */

int win_create(const char *title, int w, int h)
{
    long id = syscall(C3_win_create, title, w, h, &surface);
    resized = false;
    return id < 0 ? -1 : (int)id;
}

int win_surface(int id, struct gfx_surface *out)
{
    if (id != surface.id) return -1;
    if (resized) {
        if (syscall(C3_win_surface, id, &surface) < 0) return -1;
        resized = false;
    }
    *out = (struct gfx_surface){ (uint32_t *)(uintptr_t)surface.px, surface.w, surface.h, surface.stride,
                                 0, 0, surface.w, surface.h };
    return 0;
}

void win_set_resizable(int id) { syscall(C3_win_ctl, id, 1, 0); }
void win_present(int id) { syscall(C3_win_present, id); }
void win_close(int id) { syscall(C3_win_close, id); }

int win_wait(int id, struct win_event *ev, uint32_t timeout_ms)
{
    long n = syscall(C3_win_wait, id, ev, 1, timeout_ms, 0);
    if (n == 1 && ev->type == WIN_EV_RESIZE) resized = true;
    return n < 0 ? -1 : (int)n;
}

bool win_minimized(int id)
{
    struct win_rect rect;
    return syscall(C3_win_ctl, id, 5, &rect) == 1;
}
