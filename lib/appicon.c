/* App icons: the format checks and the one routine that draws them (include/appicon.h).
 * Built into the kernel (the display server, the Start menu) and into the C library for apps (the Rust toolkit
 * calls it through rust/meokit/src/appicon.rs). */
#include <stdbool.h>
#include "appicon.h"

static const uint8_t *mask_of(const uint8_t *icon, int size)
{
    return icon + APPICON_HEADER + (size == 16 ? 0 : size == 32 ? 128 : 128 + 512);
}

int appicon_check(const void *icon, size_t len)
{
    const uint8_t *b = icon;
    if (!b || len != APPICON_BYTES) return -1;
    for (int i = 0; i < 4; i++) if (b[i] != (uint8_t)APPICON_MAGIC[i]) return -1;
    if (b[4] != APPICON_VERSION || b[5] >= APPICON_ACCENTS || b[6] || b[7]) return -1;
    return 0;
}

int appicon_accent_for(const char *id)
{
    uint32_t h = 2166136261u;                           /* FNV-1a */
    for (; id && *id; id++) h = (h ^ (uint8_t)*id) * 16777619u;
    return (int)(h % APPICON_ACCENTS);
}

int appicon_pixel(const void *icon, int size, int x, int y)
{
    if ((size != 16 && size != 32 && size != 64) || x < 0 || y < 0 || x >= size || y >= size) return APPICON_TILE;
    int v = (mask_of(icon, size)[(y * size + x) / 2] >> (x % 2 ? 0 : 4)) & 15;
    return v == 15 ? APPICON_DARK : v;                  /* 15 is reserved: dark */
}

#ifndef APPICON_NO_DRAW
#include "gfx.h"
#include "uitheme.h"

static uint32_t accent_color(int index)
{
    static const uint32_t accents[APPICON_ACCENTS] = { UI_DS_PINK, UI_DS_BLUE, UI_DS_TEAL, UI_DS_GREEN, UI_DS_YELLOW, UI_DS_RED };
    return accents[index % APPICON_ACCENTS];
}

/* a moved k fifths of the way to b, per channel */
static uint32_t mix5(uint32_t a, uint32_t b, int k)
{
    uint32_t out = 0xFF000000u;
    for (int sh = 0; sh <= 16; sh += 8) {
        int ca = (int)(a >> sh & 255), cb = (int)(b >> sh & 255);
        out |= (uint32_t)((ca * (5 - k) + cb * k + 2) / 5) << sh;
    }
    return out;
}

void appicon_draw(struct gfx_surface *s, int x, int y, int size, const void *icon, size_t len, const char *id, const char *name)
{
    if (size < 16) return;
    int radius = size * 6 / 32;                         /* 3 at 16 px, 6 at 32, 12 at 64 */
    if (appicon_check(icon, len)) {
        /* no icon, or not a whole valid one: the first letter of the name on a tile whose accent follows from the id */
        const char *text = name && *name ? name : id && *id ? id : "?";
        const char *end = text;
        while (*end) end++;
        uint32_t cp;
        int bytes = gfx_utf8_next(text, end, &cp);
        int font = size >= 64 ? GFX_LARGE : size >= 32 ? GFX_BOLD : GFX_SMALL;
        gfx_rrect(s, x, y, size, size, radius, accent_color(appicon_accent_for(id)));
        gfx_text_n(s, font, x + (size - gfx_text_width_n(font, text, bytes)) / 2, y + (size - gfx_font_height(font)) / 2,
                   text, bytes, UI_DS_APP_ICON_DARK);
        return;
    }
    int m = size >= 64 ? 64 : size >= 32 ? 32 : 16;     /* the mask that fits; never scaled */
    int ox = x + (size - m) / 2, oy = y + (size - m) / 2, corner = m * 6 / 32;
    uint32_t tile = accent_color(((const uint8_t *)icon)[5]), color[15];
    color[0] = tile;                                    /* the color of every pixel value, once per icon */
    for (int k = 1; k <= 5; k++) color[k] = mix5(tile, UI_DS_APP_ICON_DARK, k);
    for (int k = 1; k <= 5; k++) color[5 + k] = mix5(tile, UI_DS_APP_ICON_LIGHT, k);
    for (int k = 1; k <= 4; k++) color[10 + k] = mix5(UI_DS_APP_ICON_DARK, UI_DS_APP_ICON_LIGHT, k);
    gfx_rrect(s, x, y, size, size, radius, tile);
    for (int py = 0; py < m; py++) {
        bool edge_row = py < corner || py >= m - corner;
        for (int px = 0; px < m; ) {                    /* one fill per run of equal pixels */
            int v = appicon_pixel(icon, m, px, py), run = 1;
            while (px + run < m && appicon_pixel(icon, m, px + run, py) == v) run++;
            int from = px, to = px + run;
            px = to;
            if (v == APPICON_TILE) continue;
            if (edge_row) {                             /* nothing in the rounded corners: stay inside the tile */
                if (from < corner) from = corner;
                if (to > m - corner) to = m - corner;
                if (from >= to) continue;
            }
            gfx_fill(s, ox + from, oy + py, to - from, 1, color[v]);
        }
    }
}
#endif
