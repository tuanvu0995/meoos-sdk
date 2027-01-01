/* App icons: the format checks and the one routine that draws them (include/appicon.h).
 * Built into the kernel (the display server) and into the C library for apps (the Rust toolkit
 * calls it through rust/meokit/src/appicon.rs). */
#include <stdbool.h>
#include "appicon.h"

int appicon_check(const void *icon, size_t len)
{
    const uint8_t *b = icon;
    if (!b || len < APPICON_HEADER) return -1;
    for (int i = 0; i < 4; i++) if (b[i] != (uint8_t)APPICON_MAGIC[i]) return -1;
    if (b[6] || b[7] || len != appicon_length(b)) return -1;
    if (b[4] == 2) return b[5] < APPICON_ACCENTS ? 0 : -1;
    if (b[4] != APPICON_VERSION || b[5]) return -1;
    for (int i = 0; i < 4; i++) if (b[APPICON_HEADER + i]) return -1;
    const struct appicon_art *art = appicon_art();
    if (!art) return -1;
    const uint8_t *pixel = b + APPICON_HEADER + 4 * APPICON_COLORS;
    for (int i = 0; i < APPICON_PIXELS; i++) if (!art->tile[i] && pixel[i]) return -1;
    return 0;
}

static bool same(const char *a, const char *b)
{
    while (*a && *a == *b) { a++; b++; }
    return !*a && !*b;
}

const void *appicon_builtin(const char *id)
{
    const struct appicon_art *art = appicon_art();
    for (uint32_t i = 0; art && id && i < art->count; i++)
        if (same(art->icons[i].id, id)) return art->icons[i].icon;
    return 0;
}

int appicon_gradient_for(const char *id)
{
    uint32_t sum = 0;
    for (; id && *id; id++) sum += (uint8_t)*id;
    return (int)(sum % APPICON_GRADIENTS);
}

#ifndef APPICON_NO_DRAW
#include "gfx.h"
#include "uitheme.h"

#define APPICON_CHUNK 64                    /* pixels rendered at a time without the cache: they are on the stack */

static const int sizes[] = { 16, 24, 32, 48, 96 };
#define NSIZES ((int)(sizeof(sizes) / sizeof(sizes[0])))

/* Where the pixels of size i start, in an icon of format 3 and in the tile mask */
static int pixels_at(int i)
{
    int at = 0;
    for (int k = 0; k < i; k++) at += sizes[k] * sizes[k];
    return at;
}

/* The color (0xAARRGGBB) of one pixel of what is being drawn */
typedef uint32_t (*pixel_fn)(const void *ctx, int x, int y);

/* ---- format 3 ---- */
struct v3 { const uint8_t *colors, *pixels; int size; };

static uint32_t v3_pixel(const void *ctx, int x, int y)
{
    const struct v3 *p = ctx;
    const uint8_t *c = p->colors + 4 * p->pixels[y * p->size + x];
    return (uint32_t)c[3] << 24 | (uint32_t)c[2] << 16 | (uint32_t)c[1] << 8 | c[0];
}

/* ---- format 2 ---- */
struct v2 { const uint8_t *mask; int from, size; uint32_t color[16]; };

/* a moved k/n of the way to b, per channel */
static uint32_t mix(uint32_t a, uint32_t b, int k, int n)
{
    uint32_t out = 0;
    for (int sh = 0; sh <= 16; sh += 8) {
        int ca = (int)(a >> sh & 255), cb = (int)(b >> sh & 255);
        out |= (uint32_t)((ca * (n - k) + cb * k + n / 2) / n) << sh;
    }
    return out;
}

/* The mask of `from` px averaged over the area of pixel (x, y) of `size` px, under the tile */
static uint32_t v2_pixel(const void *ctx, int x, int y)
{
    const struct v2 *p = ctx;
    int from = p->from, size = p->size, x1 = (x + 1) * from, y1 = (y + 1) * from;
    uint32_t sum[3] = { 0, 0, 0 };
    /* in units of 1/size of a source pixel, the destination pixel is from x from */
    for (int sy = y * from / size; sy * size < y1; sy++) {
        int h = ((sy + 1) * size < y1 ? (sy + 1) * size : y1) - (sy * size > y * from ? sy * size : y * from);
        for (int sx = x * from / size; sx * size < x1; sx++) {
            int w = ((sx + 1) * size < x1 ? (sx + 1) * size : x1) - (sx * size > x * from ? sx * size : x * from);
            uint32_t c = p->color[p->mask[(sy * from + sx) / 2] >> (sx % 2 ? 0 : 4) & 15];
            for (int k = 0; k < 3; k++) sum[k] += (c >> (8 * k) & 255) * (uint32_t)(w * h);
        }
    }
    uint32_t area = (uint32_t)(from * from), out = 0;
    for (int k = 0; k < 3; k++) out |= (sum[k] + area / 2) / area << (8 * k);
    int i = 0;
    while (sizes[i] != size) i++;
    return (uint32_t)appicon_art()->tile[pixels_at(i) + y * size + x] << 24 | out;
}

static void source_v2(struct v2 *p, int i, const uint8_t *icon)
{
    static const uint32_t accents[APPICON_ACCENTS] = { UI_DS_PINK, UI_DS_BLUE, UI_DS_TEAL, UI_DS_GREEN, UI_DS_YELLOW, UI_DS_RED };
    p->size = sizes[i];
    p->from = p->size <= 16 ? 16 : p->size <= 32 ? 32 : 64;
    p->mask = icon + APPICON_HEADER + (p->from == 16 ? 0 : p->from == 32 ? 128 : 128 + 512);
    uint32_t tile = accents[icon[5]];
    p->color[0] = tile;
    for (int k = 1; k <= 5; k++) p->color[k] = mix(tile, UI_DS_APP_ICON_DARK, k, 5);
    for (int k = 1; k <= 5; k++) p->color[5 + k] = mix(tile, UI_DS_APP_ICON_LIGHT, k, 5);
    for (int k = 1; k <= 4; k++) p->color[10 + k] = mix(UI_DS_APP_ICON_DARK, UI_DS_APP_ICON_LIGHT, k, 5);
    p->color[15] = p->color[5];                         /* reserved: dark */
}

/* ---- the letter tile ---- */
struct letter { const uint8_t *tile, *cell; int size; uint32_t from, to; };

static uint32_t letter_pixel(const void *ctx, int x, int y)
{
    const struct letter *p = ctx;
    int size = p->size, cx = x - size / 4, cy = y - size / 4;
    uint32_t c = mix(p->from, p->to, x + y + 1, 2 * size);
    if (p->cell && cx >= 0 && cx < size / 2 && cy >= 0 && cy < size * 7 / 8 - size / 4) {
        int a = p->cell[cy * (size / 4) + cx / 2] >> (cx % 2 ? 0 : 4) & 15;
        c = mix(c, 0xFFFFFF, a, 15);
    }
    return (uint32_t)p->tile[y * size + x] << 24 | c;
}

/* The cell of a character: 0-35, or -1 */
static int cell_of(char c)
{
    if (c >= 'a' && c <= 'z') return c - 'a';
    if (c >= 'A' && c <= 'Z') return c - 'A';
    return c >= '0' && c <= '9' ? 26 + c - '0' : -1;
}

static void source_letter(struct letter *l, const struct appicon_art *art, int i, const char *id, const char *name)
{
    static const uint32_t pair[APPICON_GRADIENTS][2] = {
        { 0x6FA8F5, 0x3A62CF }, { 0x5CCFA0, 0x1D8A70 }, { 0xF7A35C, 0xD95F30 },
        { 0xF08AB5, 0xC2417E }, { 0xA08BF5, 0x5E45C9 }, { 0x7C8CA6, 0x46546C },
    };
    int size = sizes[i], g = appicon_gradient_for(id), letter = name ? cell_of(name[0]) : -1;
    for (const char *p = id; letter < 0 && p && *p; p++) letter = cell_of(*p);
    *l = (struct letter){ art->tile + pixels_at(i), 0, size, pair[g][0], pair[g][1] };
    if (letter >= 0) {
        const uint8_t *cells = art->letters;
        for (int k = 0; k < i; k++) cells += APPICON_LETTERS * (sizes[k] / 4) * (sizes[k] * 7 / 8 - sizes[k] / 4);
        l->cell = cells + letter * (size / 4) * (size * 7 / 8 - size / 4);
    }
}

/* ---- the size asked for ----
 * A source is a from x from picture given pixel by pixel. What goes on the surface is n x n real pixels. */

/* Color sums premultiplied by alpha, in weights that add up to 'total', back to 0xAARRGGBB */
static uint32_t settle(const uint64_t sum[4], uint64_t total)
{
    if (!sum[3]) return 0;
    uint32_t out = (uint32_t)((sum[3] + total / 2) / total) << 24;
    for (int k = 0; k < 3; k++) out |= (uint32_t)((sum[k] + sum[3] / 2) / sum[3]) << (8 * k);
    return out;
}

static void add(uint64_t sum[4], uint32_t c, uint64_t weight)
{
    uint64_t a = (c >> 24) * weight;
    for (int k = 0; k < 3; k++) sum[k] += (c >> (8 * k) & 255) * a;
    sum[3] += a;
}

/* Smaller: the area average. In units of 1/n of a source pixel, pixel x covers from x * from to (x + 1) * from. */
static uint32_t shrunk(pixel_fn pixel, const void *ctx, int from, int n, int x, int y)
{
    uint64_t sum[4] = { 0 };
    int x0 = x * from, x1 = x0 + from, y0 = y * from, y1 = y0 + from;
    for (int sy = y0 / n; sy * n < y1; sy++) {
        int h = (y1 < (sy + 1) * n ? y1 : (sy + 1) * n) - (y0 > sy * n ? y0 : sy * n);
        for (int sx = x0 / n; sx * n < x1; sx++) {
            int w = (x1 < (sx + 1) * n ? x1 : (sx + 1) * n) - (x0 > sx * n ? x0 : sx * n);
            add(sum, pixel(ctx, sx, sy), (uint64_t)(w * h));
        }
    }
    return settle(sum, (uint64_t)from * from);
}

/* Larger: between the four nearest source pixels. Positions are in units of 1/(2n) of a source pixel. */
static uint32_t grown(pixel_fn pixel, const void *ctx, int from, int n, int x, int y)
{
    int d = 2 * n, last = (from - 1) * d;
    int px = (2 * x + 1) * from - n, py = (2 * y + 1) * from - n;
    px = px < 0 ? 0 : px > last ? last : px;
    py = py < 0 ? 0 : py > last ? last : py;
    int sx = px / d, sy = py / d, fx = px % d, fy = py % d;
    int rx = sx + (sx + 1 < from), ry = sy + (sy + 1 < from);
    uint64_t sum[4] = { 0 };
    add(sum, pixel(ctx, sx, sy), (uint64_t)(d - fx) * (d - fy));
    add(sum, pixel(ctx, rx, sy), (uint64_t)fx * (d - fy));
    add(sum, pixel(ctx, sx, ry), (uint64_t)(d - fx) * fy);
    add(sum, pixel(ctx, rx, ry), (uint64_t)fx * fy);
    return settle(sum, (uint64_t)d * d);
}

static uint32_t sample(pixel_fn pixel, const void *ctx, int from, int n, int x, int y)
{
    return from == n ? pixel(ctx, x, y) : from > n ? shrunk(pixel, ctx, from, n, x, y) : grown(pixel, ctx, from, n, x, y);
}

/* ---- scaled icons that are kept ----
 * Averaging an icon on every frame costs too much. A few results are kept, bounded in number and bytes, the
 * least recently used one goes first. The key is a hash of the source's content, so a buffer that was reused for
 * another icon, or a new interface size, never gets an old picture. A caller that finds the cache taken by
 * another thread draws without it. */
#define CACHE_SLOTS 32
#define CACHE_BYTES (256 * 1024)
static struct slot { uint64_t key; uint32_t *px; int n; uint32_t used; } cache[CACHE_SLOTS];
static uint32_t cache_clock, cache_bytes;
static char cache_taken;

static uint64_t hash(uint64_t h, const void *data, size_t len)
{
    const uint8_t *p = data;
    for (; len >= 8; len -= 8, p += 8) {
        uint64_t v;
        __builtin_memcpy(&v, p, 8);
        h = (h ^ v) * 1099511628211ull;
        h ^= h >> 29;
    }
    while (len--) h = (h ^ *p++) * 1099511628211ull;
    return h;
}

static void drop(struct slot *c)
{
    cache_bytes -= (uint32_t)(c->n * c->n) * 4;
    appicon_free(c->px);
    c->px = 0;
}

/* The kept n x n picture of this source, making it if needed; NULL: too large or no memory. Cache taken. */
static const uint32_t *kept(uint64_t key, pixel_fn pixel, const void *ctx, int from, int n)
{
    struct slot *free_slot = 0;
    for (int i = 0; i < CACHE_SLOTS; i++) {
        struct slot *c = &cache[i];
        if (!c->px) free_slot = c;
        else if (c->key == key && c->n == n) { c->used = ++cache_clock; return c->px; }
    }
    uint32_t bytes = (uint32_t)(n * n) * 4;
    if (bytes > CACHE_BYTES / 2) return 0;
    while (!free_slot || cache_bytes + bytes > CACHE_BYTES) {
        struct slot *old = 0;
        for (int i = 0; i < CACHE_SLOTS; i++)
            if (cache[i].px && (!old || cache[i].used < old->used)) old = &cache[i];
        if (!old) break;
        drop(old);
        free_slot = old;
    }
    uint32_t *px = appicon_alloc(bytes);
    if (!px) return 0;
    for (int y = 0; y < n; y++)
        for (int x = 0; x < n; x++) px[y * n + x] = sample(pixel, ctx, from, n, x, y);
    *free_slot = (struct slot){ key, px, n, ++cache_clock };
    cache_bytes += bytes;
    return px;
}

/* Put the from x from source on s as n x n real pixels at the real position (x, y) */
static void paint(struct gfx_surface *s, int x, int y, int n, pixel_fn pixel, const void *ctx, int from, uint64_t key)
{
    if (x >= s->cx1 || y >= s->cy1 || x + n <= s->cx0 || y + n <= s->cy0) return;
    if (from != n && !__atomic_test_and_set(&cache_taken, __ATOMIC_ACQUIRE)) {
        const uint32_t *px = kept(key, pixel, ctx, from, n);
        if (px) gfx_image_real(s, x, y, n, n, px);
        __atomic_clear(&cache_taken, __ATOMIC_RELEASE);
        if (px) return;
    }
    uint32_t run[APPICON_CHUNK];
    for (int j = 0; j < n; j++) {
        if (y + j < s->cy0 || y + j >= s->cy1) continue;
        for (int i = 0; i < n; i += APPICON_CHUNK) {
            int w = n - i < APPICON_CHUNK ? n - i : APPICON_CHUNK;
            for (int k = 0; k < w; k++) run[k] = sample(pixel, ctx, from, n, i + k, j);
            gfx_image_real(s, x + i, y + j, w, 1, run);
        }
    }
}

void appicon_draw(struct gfx_surface *s, int x, int y, int size, const void *icon, size_t len, const char *id, const char *name)
{
    const struct appicon_art *art = appicon_art();
    if (!art || size < sizes[0]) return;
    int scale = s->scale ? s->scale : 100, n = gfx_px(size, scale), i = 0;
    while (i < NSIZES - 1 && sizes[i] < n) i++;
    int from = sizes[i];
    x = gfx_px(x, scale);
    y = gfx_px(y, scale);
    const uint8_t *b = icon;
    if (!b || len < APPICON_HEADER || len < appicon_length(b) || appicon_check(b, appicon_length(b))) {
        struct letter l;
        source_letter(&l, art, i, id, name);
        uint64_t key = hash(1, &l.from, sizeof(l.from));
        if (l.cell) key = hash(key, l.cell, (size_t)(from / 4) * (from * 7 / 8 - from / 4));
        paint(s, x, y, n, letter_pixel, &l, from, hash(key, &from, sizeof(from)));
        return;
    }
    if (b[4] != APPICON_VERSION) {
        struct v2 p;
        source_v2(&p, i, b);
        paint(s, x, y, n, v2_pixel, &p, from, hash(hash(2, b, APPICON_V2_BYTES), &from, sizeof(from)));
        return;
    }
    struct v3 p = { b + APPICON_HEADER, b + APPICON_HEADER + 4 * APPICON_COLORS + pixels_at(i), from };
    uint64_t key = from == n ? 0 : hash(hash(3, p.colors, 4 * APPICON_COLORS), p.pixels, (size_t)from * from);
    paint(s, x, y, n, v3_pixel, &p, from, key);
}
#endif
