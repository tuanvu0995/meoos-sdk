/* The font atlas: one copy in the system image, mapped read-only into every process. The table below is
 * what the drawing library (gfx.c) calls gfx_fonts; it is filled from the shared system page at start. */
#include <stdint.h>
#include "c3sys.h"

struct font { const void *glyphs; int count; const uint8_t *bits; int ascent, descent, advance; };   /* = struct gfx_font */
#define FONTS ((int)(sizeof(((struct c3_syspage *)0)->fonts) / sizeof(struct c3_font_info)))
struct font gfx_fonts[FONTS];

void __c3_gfx_init(void)
{
    const struct c3_syspage *sp = c3_sys();
    if (sp->magic != C3_SYSPAGE_MAGIC) return;
    for (int i = 0; i < FONTS; i++) {
        gfx_fonts[i].glyphs = (const void *)sp->fonts[i].glyphs;
        gfx_fonts[i].bits = (const uint8_t *)sp->fonts[i].bits;
        gfx_fonts[i].count = sp->fonts[i].count;
        gfx_fonts[i].ascent = sp->fonts[i].ascent;
        gfx_fonts[i].descent = sp->fonts[i].descent;
        gfx_fonts[i].advance = sp->fonts[i].advance;
    }
}
