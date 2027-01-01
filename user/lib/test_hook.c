/* The app side of the uidump test hook (TEST=1 builds only, see gui/test_hooks.c): every piece of text an app
 * draws is reported to the kernel, which records it while uidump is listening. A normal build compiles this
 * file to nothing, and gui/gfx.c then has no call to it. */
#ifdef C3OS_TEST
#include "gfx.h"
#include "c3sys.h"
#include "c3os_syscall.h"

void test_text_hook(const struct gfx_surface *s, int font, int x, int y, const char *str, int n)
{
    if (n < 0) return;
    int w = gfx_text_width_n(font, str, n), h = gfx_font_height(font);
    int p = s->scale ? s->scale : 100;                 /* the text is logical, the clip is in real pixels */
    if (gfx_px(x, p) >= s->cx1 || gfx_px(x + w, p) < s->cx0 || gfx_px(y, p) >= s->cy1 || gfx_px(y + h, p) <= s->cy0)
        return;                                        /* clipped away */
    c3_syscall(C3_test_text, x, y, w, h, (long)(uintptr_t)str, (long)((uint64_t)n | (uint64_t)s->w << 16 | (uint64_t)s->h << 32));
}
#endif
