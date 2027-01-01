/* services.c - stand-ins for what an app gets from the system besides windows: memory, console, time and
 * settings. See docs/sdk-design.md, "Preview on the Mac". */
#include <errno.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <sys/mman.h>
#include "appicon.h"
#include "gfx.h"
#include "settings.h"
#include "uitheme.h"
#include "preview.h"

/* the system's heap aligns to 16 bytes, as malloc does here */
void *kmalloc(size_t n) { return malloc(n); }
void kfree(void *p) { free(p); }

void *c3_pages_map(size_t bytes)
{
    void *p = mmap(NULL, bytes, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0);
    return p == MAP_FAILED ? NULL : p;
}

void c3_pages_unmap(void *p, size_t bytes) { munmap(p, bytes); }

void console_write(const char *text, size_t n) { fwrite(text, 1, n, stdout); fflush(stdout); }

void kprintf(const char *fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    vfprintf(stderr, fmt, ap);
    va_end(ap);
}

unsigned millis(void)
{
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (unsigned)(t.tv_sec * 1000 + t.tv_nsec / 1000000);
}

void task_sleep(unsigned ms) { usleep(ms * 1000u); }
void task_exit(void) { exit(1); }               /* the toolkit's panic handler ends here */

/* referenced by the prebuilt Rust libraries of the Mac target; apps are built with panic=abort */
void rust_eh_personality(void) { abort(); }

/* Settings: light or dark and the accent come from the command line; everything else is at its default. */
static int dark = -1;
static unsigned version = 1;

int preview_dark(void)
{
    if (dark < 0) dark = getenv("MEOAPP_PREVIEW_DARK") != NULL;
    return dark;
}

void preview_toggle_dark(void) { dark = !preview_dark(); version++; }

int setting_get_int(const char *key, int def)
{
    if (!strcmp(key, "ui.dark")) return preview_dark();
    if (!strcmp(key, "ui.accent")) {
        const char *a = getenv("MEOAPP_PREVIEW_ACCENT");
        return a ? atoi(a) : def;
    }
    return def;
}

uint32_t settings_version(void) { return version; }

uint32_t setting_accent_for(int index)
{
    static const uint32_t dark_set[] = UI_ACCENTS_DARK, light_set[] = UI_ACCENTS_LIGHT;
    if (index < 0 || index > 6) index = 0;
    return preview_dark() ? dark_set[index] : light_set[index];
}

/* Hand-off: the preview has no other apps, so no app takes anything and nothing ever waits. */
int handoff_send(const void *h) { (void)h; return -ENOENT; }
int handoff_take(void *out, void *data, uint32_t max) { (void)out; (void)data; (void)max; return -ENOENT; }

uint32_t setting_accent_rgb(void) { return setting_accent_for(setting_get_int("ui.accent", 0)); }

/* The system's icon art is one copy that MeoOS unpacks: the preview has none, so a built-in icon is not drawn. */
const struct appicon_art *appicon_art(void) { return NULL; }
void *appicon_alloc(size_t n) { return malloc(n); }
void appicon_free(void *p) { free(p); }

/* Other interface sizes come from atlases the system maps; the preview draws at 100 percent. */
struct gfx_font gfx_fonts_scaled[GFX_SCALED_COUNT][GFX_FONT_COUNT];
const uint8_t *gfx_icons_scaled;
