/* The font atlas: one copy in the system image, mapped read-only into every process. The table below is
 * what the drawing library (gfx.c) calls gfx_fonts; it is filled from the shared system page at start. */
#include <stdint.h>
#include "c3sys.h"

struct font { const void *glyphs; int count; const uint8_t *bits; int ascent, descent, advance; };   /* = struct gfx_font */
#define FONTS ((int)(sizeof(((struct c3_syspage *)0)->fonts) / sizeof(struct c3_font_info)))
struct font gfx_fonts[FONTS];
/* the same for the interface sizes 90, 125 and 150 %, and their icon masks (include/gfx.h) */
#define SCALES ((int)(sizeof(((struct c3_syspage *)0)->scaled) / sizeof(((struct c3_syspage *)0)->scaled[0])))
struct font gfx_fonts_scaled[SCALES][FONTS];
const uint8_t *gfx_icons_scaled;
extern const volatile uint32_t *gfx_atlas_failed;

static struct font font_of(const struct c3_font_info *f)
{
    return (struct font){ (const void *)f->glyphs, f->count, (const uint8_t *)f->bits, f->ascent, f->descent, f->advance };
}

void __c3_gfx_init(void)
{
    const struct c3_syspage *sp = c3_sys();
    if (sp->magic != C3_SYSPAGE_MAGIC) return;
    for (int i = 0; i < FONTS; i++) {
        gfx_fonts[i] = font_of(&sp->fonts[i]);
        for (int k = 0; k < SCALES; k++) gfx_fonts_scaled[k][i] = font_of(&sp->scaled[k][i]);
    }
    gfx_icons_scaled = (const uint8_t *)sp->icons_scaled;
    gfx_atlas_failed = &sp->atlas_failed;
}
