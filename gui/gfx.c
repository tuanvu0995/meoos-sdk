/* 2D drawing primitives (see include/gfx.h). Integer math only. */
#include "kernel.h"
#include "gfx.h"
#ifdef C3_USER
#include "gfx_simd.h"                  /* user space: vector registers for the long runs */
#endif

void gfx_surface_init(struct gfx_surface *s, uint32_t *px, int w, int h, int stride)
{
    s->px = px; s->w = w; s->h = h; s->stride = stride;
    s->scale = 0;
    gfx_clip_reset(s);
}

/* ---- interface size ----
 * A public function converts its logical arguments when the surface is scaled and then does what it does at
 * 100 %, where the arguments are used as they are. */
static inline bool scaled(const struct gfx_surface *s) { return s->scale && s->scale != 100; }

void gfx_set_scale(struct gfx_surface *s, int percent)
{
    s->scale = percent == 90 || percent == 125 || percent == 150 ? percent : 0;
}

static inline int div_floor(int a, int b) { return a >= 0 ? a / b : -((-a + b - 1) / b); }
int gfx_px_floor(int v, int percent) { return div_floor(v * percent, 100); }
int gfx_px(int v, int percent) { return div_floor(v * percent + 50, 100); }
int gfx_px_ceil(int v, int percent) { return div_floor(v * percent + 99, 100); }

int gfx_unpx(int p, int percent) { return div_floor(100 * p + 49, percent); }

int gfx_line_px(int t, int percent)
{
    int r = gfx_px(t, percent);
    return r < 1 ? 1 : r;
}

/* The real start and length of the logical span [v, v + len) */
static inline void edges(const struct gfx_surface *s, int v, int len, int *at, int *n)
{
    *at = gfx_px(v, s->scale);
    *n = gfx_px(v + len, s->scale) - *at;
}

/* The same for a side that is drawn: a line of 1 gets the line's thickness and stays inside the rounded-out
 * damage of its logical pixel; anything longer is at least 1. Where the edges leave a line fewer real pixels than
 * it is thick, it ends where the next logical pixel begins, so what is drawn from there on cannot cover it. */
static inline void side(const struct gfx_surface *s, int v, int len, int *at, int *n)
{
    edges(s, v, len, at, n);
    if (len == 1) {
        int thickness = gfx_line_px(1, s->scale);
        if (*n < thickness) *at = gfx_px(v + 1, s->scale) - thickness;
        else {
            int end = gfx_px_ceil(v + 1, s->scale);
            if (*at + thickness > end) *at = end - thickness;
        }
        *n = thickness;
    } else if (len > 0 && *n < 1) *n = 1;
}

/* The display server redraws one damaged rectangle at a time: while it does, "the whole surface" of its
 * scene is that rectangle, so code that sets and resets a clip while drawing stays inside it. */
static const struct gfx_surface *base_surf;
static int base_x0, base_y0, base_x1, base_y1;

void gfx_clip_reset(struct gfx_surface *s)
{
    if (s == base_surf) { s->cx0 = base_x0; s->cy0 = base_y0; s->cx1 = base_x1; s->cy1 = base_y1; return; }
    s->cx0 = 0; s->cy0 = 0; s->cx1 = s->w; s->cy1 = s->h;
}

/* Limit all drawing on s to a rectangle until gfx_clip_base(NULL, ...) (one surface at a time) */
void gfx_clip_base(struct gfx_surface *s, int x0, int y0, int x1, int y1)
{
    struct gfx_surface *old = (struct gfx_surface *)base_surf;
    base_surf = NULL;
    if (old) gfx_clip_reset(old);
    if (!s) return;
    if (scaled(s)) {                            /* a damaged rectangle: outwards */
        x0 = gfx_px_floor(x0, s->scale); y0 = gfx_px_floor(y0, s->scale);
        x1 = gfx_px_ceil(x1, s->scale); y1 = gfx_px_ceil(y1, s->scale);
    }
    base_x0 = x0 < 0 ? 0 : x0; base_y0 = y0 < 0 ? 0 : y0;
    base_x1 = x1 > s->w ? s->w : x1; base_y1 = y1 > s->h ? s->h : y1;
    if (base_x1 < base_x0) base_x1 = base_x0;
    if (base_y1 < base_y0) base_y1 = base_y0;
    base_surf = s;
    gfx_clip_reset(s);
}

/* A rectangle of one surface that the caller is about to cover completely with opaque pixels: gfx_shadow
 * does not draw there (the display server: the part of a window's shadow that lies under the window). */
static const struct gfx_surface *hole_surf;
static int hole_x0, hole_y0, hole_x1, hole_y1;

void gfx_shadow_hole(const struct gfx_surface *s, int x0, int y0, int x1, int y1)
{
    if (s && scaled(s)) {
        x0 = gfx_px(x0, s->scale); y0 = gfx_px(y0, s->scale);
        x1 = gfx_px(x1, s->scale); y1 = gfx_px(y1, s->scale);
    }
    hole_surf = s; hole_x0 = x0; hole_y0 = y0; hole_x1 = x1; hole_y1 = y1;
}

/* The same for gfx_rrect, for a rectangle that the next gfx_blit into the surface covers (a window's body
 * color under its client pixels). The blit ends it, so whatever is drawn after the blit is not affected. */
static const struct gfx_surface *fhole_surf;
static int fhole_x0, fhole_y0, fhole_x1, fhole_y1;

void gfx_fill_hole(const struct gfx_surface *s, int x0, int y0, int x1, int y1)
{
    if (s && scaled(s)) {
        x0 = gfx_px(x0, s->scale); y0 = gfx_px(y0, s->scale);
        x1 = gfx_px(x1, s->scale); y1 = gfx_px(y1, s->scale);
    }
    fhole_surf = s; fhole_x0 = x0; fhole_y0 = y0; fhole_x1 = x1; fhole_y1 = y1;
}

void gfx_clip(struct gfx_surface *s, int x, int y, int w, int h)
{
    if (scaled(s)) { edges(s, x, w, &x, &w); edges(s, y, h, &y, &h); }
    if (x > s->cx0) s->cx0 = x;
    if (y > s->cy0) s->cy0 = y;
    if (x + w < s->cx1) s->cx1 = x + w;
    if (y + h < s->cy1) s->cy1 = y + h;
    if (s->cx1 < s->cx0) s->cx1 = s->cx0;
    if (s->cy1 < s->cy0) s->cy1 = s->cy0;
}

/* Measurement (guiperf): pixels the primitives visit on one chosen surface (the compositor's scene) */
const struct gfx_surface *gfx_count_surf;
uint64_t gfx_count_px;
#define COUNT(s, w, h) do { if ((s) == gfx_count_surf && (w) > 0 && (h) > 0) gfx_count_px += (uint64_t)(w) * (unsigned)(h); } while (0)

static inline int abs_i(int v) { return v < 0 ? -v : v; }
static inline int imin(int a, int b) { return a < b ? a : b; }
static inline int imax(int a, int b) { return a > b ? a : b; }

/* dst = dst + (src - dst) * a / 255, per channel, with a in 0..255 */
static inline uint32_t mix(uint32_t d, uint32_t c, unsigned a)
{
    if (a >= 255) return c & 0xFFFFFF;
    if (!a) return d;
    /* Red and blue share one multiplication (each product fits in 16 bits). x / 255 is computed as
     * (x + 1 + (x >> 8)) >> 8, which is exact for x < 65535, so the result is (v + 127) / 255 per channel. */
    unsigned ia = 255 - a;
    uint32_t rb = (d & 0xFF00FF) * ia + (c & 0xFF00FF) * a + 0x7F007F;
    uint32_t g = ((d >> 8) & 0xFF) * ia + ((c >> 8) & 0xFF) * a + 127;
    rb = ((rb + 0x10001 + ((rb >> 8) & 0xFF00FF)) >> 8) & 0xFF00FF;
    g = ((g + 1 + (g >> 8)) >> 8) & 0xFF;
    return rb | (g << 8);
}

/* n pixels of one color / copied: 16 bytes per step (the compiler turns the fixed-size copies into
 * register pairs; the kernel is built without SIMD) */
static inline void fill_px(uint32_t *p, int n, uint32_t c)
{
    uint64_t cc[2] = { c | ((uint64_t)c << 32), c | ((uint64_t)c << 32) };
    for (; n >= 4; n -= 4, p += 4) __builtin_memcpy(p, cc, 16);
    while (n-- > 0) *p++ = c;
}

static inline void copy_px(uint32_t *d, const uint32_t *s, int n)
{
    for (; n >= 8; n -= 8, d += 8, s += 8) {
        uint64_t t[4];
        __builtin_memcpy(t, s, 32);
        __builtin_memcpy(d, t, 32);
    }
    while (n-- > 0) *d++ = *s++;
}

/* A horizontal run with full coverage. A translucent run: on vector registers in user space; in the kernel, which
 * has none, two pixels per 64-bit word with the same sums as mix() in each 16-bit lane. The same pixels either
 * way (tools/gfx-test.sh, tests/host/test_gfx_simd.c). */
static inline void span(uint32_t *p, int n, uint32_t color)
{
    unsigned a = color >> 24;
    if (n <= 0 || !a) return;
    if (a == 255) { fill_px(p, n, color & 0xFFFFFF); return; }
    const uint64_t lanes = 0x00FF00FF00FF00FFull, g_lanes = 0x000000FF000000FFull;
    uint64_t crb = (color & 0xFF00FF) * a + 0x7F007F, cg = ((color >> 8) & 0xFF) * a + 127;
    crb |= crb << 32;
    cg |= cg << 32;
    int i = 0;
#ifdef C3_USER
    i = gfx_simd_blend(p, n, color);
#endif
    unsigned ia = 255 - a;
    for (; i + 1 < n; i += 2) {
        uint64_t d;
        memcpy(&d, p + i, 8);
        uint64_t rb = (d & lanes) * ia + crb, g = ((d >> 8) & g_lanes) * ia + cg;
        rb = ((rb + 0x0001000100010001ull + ((rb >> 8) & lanes)) >> 8) & lanes;
        g = ((g + 0x0000000100000001ull + (g >> 8)) >> 8) & g_lanes;
        d = rb | g << 8;
        memcpy(p + i, &d, 8);
    }
    if (i < n) p[i] = mix(p[i], color, a);
}

static inline void put_px(uint32_t *p, uint32_t color, unsigned cov)
{
    unsigned a = ((color >> 24) * cov + 127) / 255;
    if (a) *p = mix(*p, color, a);
}

static inline void put(struct gfx_surface *s, int x, int y, uint32_t color, unsigned cov)
{
    put_px(&s->px[y * s->stride + x], color, cov);
}

/* A run of one color at the coverage of each pixel (0..255), as put() */
static inline void cover(uint32_t *p, const uint8_t *cov, int n, uint32_t color)
{
    int i = 0;
#ifdef C3_USER
    i = gfx_simd_cover(p, cov, n, color);
#endif
    for (; i < n; i++) put_px(p + i, color, cov[i]);
}

void gfx_clear(struct gfx_surface *s, uint32_t color)
{
    for (int y = 0; y < s->h; y++) fill_px(&s->px[y * s->stride], s->w, color & 0xFFFFFF);
}

void gfx_fill_real(struct gfx_surface *s, int x, int y, int w, int h, uint32_t color)
{
    int x0 = imax(x, s->cx0), y0 = imax(y, s->cy0), x1 = imin(x + w, s->cx1), y1 = imin(y + h, s->cy1);
    unsigned a = color >> 24;
    if (x1 <= x0 || y1 <= y0 || !a) return;
    COUNT(s, x1 - x0, y1 - y0);
    for (int j = y0; j < y1; j++) span(&s->px[j * s->stride + x0], x1 - x0, color);
}

void gfx_image_real(struct gfx_surface *s, int x, int y, int w, int h, const uint32_t *argb)
{
    int x0 = imax(x, s->cx0), y0 = imax(y, s->cy0), x1 = imin(x + w, s->cx1), y1 = imin(y + h, s->cy1);
    if (x1 <= x0 || y1 <= y0) return;
    COUNT(s, x1 - x0, y1 - y0);
    for (int j = y0; j < y1; j++) {
        uint32_t *d = &s->px[j * s->stride + x0];
        const uint32_t *c = &argb[(j - y) * w + (x0 - x)];
        int i = 0;
#ifdef C3_USER
        i = gfx_simd_image(d, c, x1 - x0);
#endif
        for (; i < x1 - x0; i++) d[i] = mix(d[i], c[i], c[i] >> 24);
    }
}

void gfx_fill(struct gfx_surface *s, int x, int y, int w, int h, uint32_t color)
{
    if (scaled(s)) {
        if (w <= 0 || h <= 0) return;
        side(s, x, w, &x, &w); side(s, y, h, &y, &h);
    }
    gfx_fill_real(s, x, y, w, h, color);
}

void gfx_cells(struct gfx_surface *s, int x, int y, int w, int h, uint32_t color)
{
    if (scaled(s)) { edges(s, x, w, &x, &w); edges(s, y, h, &y, &h); }
    gfx_fill_real(s, x, y, w, h, color);
}

void gfx_mask_real(struct gfx_surface *s, int x, int y, int w, int h, const uint8_t *coverage, uint32_t color)
{
    int x0 = imax(x, s->cx0), x1 = imin(x + w, s->cx1);
    if (x1 <= x0) return;
    for (int j = imax(y, s->cy0); j < imin(y + h, s->cy1); j++)
        cover(&s->px[j * s->stride + x0], &coverage[(j - y) * w + (x0 - x)], x1 - x0, color);
}

static uint32_t isqrt(uint32_t v)
{
    uint32_t r = 0, bit = 1u << 30;
    while (bit > v) bit >>= 2;
    while (bit) {
        if (v >= r + bit) { v -= r + bit; r = (r >> 1) + bit; }
        else r >>= 1;
        bit >>= 2;
    }
    return r;
}

/* Coverage (0..255) of pixel (px,py) for a rounded rectangle, in 1/16 pixel units. Only used in the corners.
 * (cx16,cy16) is the corner circle's center, r16 its radius. */
static inline unsigned corner_cov(int px, int py, int cx, int cy, int r)
{
    int dx = (px * 16 + 8) - cx * 16, dy = (py * 16 + 8) - cy * 16;
    uint32_t d = isqrt((uint32_t)(dx * dx + dy * dy));      /* 1/16 px */
    int c = r * 16 - (int)d + 8;                            /* 0.5 px blend zone */
    if (c <= 0) return 0;
    if (c >= 16) return 255;
    return (unsigned)c * 255 / 16;
}

/* Rounded rectangle; ring: if > 0, draw only the border of that thickness (inner shape = rect shrunk by ring) */
static void rrect_cov(struct gfx_surface *s, int x, int y, int w, int h, int r, uint32_t color, int x0, int y0, int x1, int y1)
{
    if (r * 2 > w) r = w / 2;
    if (r * 2 > h) r = h / 2;
    if (r < 0) r = 0;
    int ax = imax(x0, s->cx0), ay = imax(y0, s->cy0), bx = imin(x1, s->cx1), by = imin(y1, s->cy1);
    ax = imax(ax, x); ay = imax(ay, y); bx = imin(bx, x + w); by = imin(by, y + h);
    if (bx <= ax || by <= ay) return;                       /* nothing of the shape is inside the clip */
    COUNT(s, bx - ax, by - ay);
    if (s == fhole_surf && s == gfx_count_surf) {
        int w0 = imin(bx, fhole_x1) - imax(ax, fhole_x0), h0 = imin(by, fhole_y1) - imax(ay, fhole_y0);
        if (w0 > 0 && h0 > 0) gfx_count_px -= (uint64_t)w0 * (unsigned)h0;
    }
    for (int j = ay; j < by; j++) {
        int cy = -1, ccy = 0;                               /* corner row? */
        if (j < y + r) { cy = 0; ccy = y + r; } else if (j >= y + h - r) { cy = 1; ccy = y + h - r; }
        if (cy < 0 || !r) {
            if (s == fhole_surf && j >= fhole_y0 && j < fhole_y1 && fhole_x0 < bx && fhole_x1 > ax) {
                span(&s->px[j * s->stride + ax], fhole_x0 - ax, color);
                int rs = imax(ax, fhole_x1);
                span(&s->px[j * s->stride + rs], bx - rs, color);
            } else span(&s->px[j * s->stride + ax], bx - ax, color);
            continue;
        }
        /* the row in three parts, each inside ax..bx: left corner columns, the run between, right corner columns */
        int la = imin(bx, x + r), ma = imax(ax, x + r), mb = imin(bx, x + w - r), ra = imax(ax, x + w - r);
        for (int i = ax; i < la; i++) {
            unsigned cov = corner_cov(i, j, x + r, ccy, r);
            if (cov) put(s, i, j, color, cov);
        }
        span(&s->px[j * s->stride + ma], mb - ma, color);
        for (int i = ra; i < bx; i++) {
            unsigned cov = corner_cov(i, j, x + w - r, ccy, r);
            if (cov) put(s, i, j, color, cov);
        }
    }
}

static void rrect_real(struct gfx_surface *s, int x, int y, int w, int h, int r, uint32_t color)
{
    if (w <= 0 || h <= 0 || !(color >> 24)) return;
    if (r <= 0) { gfx_fill_real(s, x, y, w, h, color); return; }
    /* middle band: no corner math */
    rrect_cov(s, x, y, w, h, r, color, x, y, x + w, y + h);
}

void gfx_rrect(struct gfx_surface *s, int x, int y, int w, int h, int r, uint32_t color)
{
    if (scaled(s)) {
        if (w <= 0 || h <= 0) return;
        side(s, x, w, &x, &w); side(s, y, h, &y, &h);
        r = gfx_px(r, s->scale);
    }
    rrect_real(s, x, y, w, h, r, color);
}

void gfx_rrect_border(struct gfx_surface *s, int x, int y, int w, int h, int r, int t, uint32_t color)
{
    if (scaled(s)) {
        if (w <= 0 || h <= 0) return;
        side(s, x, w, &x, &w); side(s, y, h, &y, &h);
        r = gfx_px(r, s->scale);
        if (t > 0) t = gfx_line_px(t, s->scale);
    }
    if (w <= 2 * t || h <= 2 * t) { rrect_real(s, x, y, w, h, r, color); return; }
    /* Draw the ring as: outer shape minus inner shape. Done per pixel: coverage = outer - inner. */
    int ri = r > t ? r - t : 0;
    int ro = r;
    if (ro * 2 > w) ro = w / 2;
    if (ro * 2 > h) ro = h / 2;
    COUNT(s, imin(x + w, s->cx1) - imax(x, s->cx0), imin(y + h, s->cy1) - imax(y, s->cy0));
    int band = imax(ro, t + ri);                            /* rows and columns from each edge that have corner math */
    int i0 = imax(x, s->cx0), i1 = imin(x + w, s->cx1);
    if (i1 <= i0) return;                                   /* nothing of the shape is inside the clip */
    /* A row in three parts, each inside i0..i1: the left corner columns, the run between and the right
     * corner columns. The run is all ink on the top and bottom edge and empty otherwise, so only the corner
     * columns are done per pixel. A shape too narrow for a run is done per pixel as a whole. */
    bool run = w > 2 * band;
    int seg[2][2] = { { i0, run ? imin(i1, x + band) : i1 }, { run ? imax(i0, x + w - band) : i1, i1 } };
    int ma = imax(i0, x + band), mb = imin(i1, x + w - band);
    for (int j = imax(y, s->cy0); j < imin(y + h, s->cy1); j++) {
        if (run && (j < y + t || j >= y + h - t)) span(&s->px[j * s->stride + ma], mb - ma, color);
        for (int k = 0; k < 2; k++) for (int i = seg[k][0]; i < seg[k][1]; i++) {
            unsigned co = 255, ci = 0;
            /* corner circle centers may have negative coordinates (a shape that starts above or left of the
             * surface), so "this row has corners" is a flag of its own and not a value of the center */
            bool orow = ro && (j < y + ro || j >= y + h - ro);
            int cyo = j < y + ro ? y + ro : y + h - ro;
            if (orow) {
                if (i < x + ro) co = corner_cov(i, j, x + ro, cyo, ro);
                else if (i >= x + w - ro) co = corner_cov(i, j, x + w - ro, cyo, ro);
            }
            if (!co) continue;
            int ix = x + t, iy = y + t, iw = w - 2 * t, ih = h - 2 * t;
            if (i >= ix && i < ix + iw && j >= iy && j < iy + ih) {
                ci = 255;
                bool irow = ri && (j < iy + ri || j >= iy + ih - ri);
                int cyi = j < iy + ri ? iy + ri : iy + ih - ri;
                if (irow) {
                    if (i < ix + ri) ci = corner_cov(i, j, ix + ri, cyi, ri);
                    else if (i >= ix + iw - ri) ci = corner_cov(i, j, ix + iw - ri, cyi, ri);
                }
            }
            if (co > ci) put(s, i, j, color, co - ci);
        }
    }
}

/* Shadow alpha at signed distance d16 (1/16 px) from the shape: full inside, falling to 0 at 'blur' pixels.
 * t = 0 at the edge .. 16 at distance blur; alpha = base * (1 - t/16)^2 */
static inline unsigned shadow_alpha(int d16, int blur, unsigned base)
{
    unsigned f = (unsigned)(16 - (d16 <= 0 ? 0 : d16 / blur));
    return base * f * f / 256;
}

/* Soft shadow: alpha falls off smoothly with the distance from the rounded rectangle, over 'blur' pixels.
 * Between the corner columns a row has one alpha (a span); beside them, on the rows between the corners,
 * alpha depends on the column only (a small table); the distance math is left to the four corners. */
void gfx_shadow(struct gfx_surface *s, int x, int y, int w, int h, int r, int blur, int dy, uint32_t color)
{
    if (blur < 1 || w <= 0 || h <= 0) return;
    y += dy;
    if (scaled(s)) {
        edges(s, x, w, &x, &w); edges(s, y, h, &y, &h);
        r = gfx_px(r, s->scale);
        blur = gfx_line_px(blur, s->scale);
        if (w <= 0 || h <= 0) return;
    }
    int x0 = imax(x - blur, s->cx0), y0 = imax(y - blur, s->cy0);
    int x1 = imin(x + w + blur, s->cx1), y1 = imin(y + h + blur, s->cy1);
    if (x1 <= x0 || y1 <= y0) return;
    if (r * 2 > imin(w, h)) r = imin(w, h) / 2;
    if (r < 0) r = 0;
    int hw2 = w * 8 - r * 16, hh2 = h * 8 - r * 16;       /* half extents of the inner rectangle, 1/16 px */
    int mx = x * 16 + w * 8, my = y * 16 + h * 8;         /* center, 1/16 px */
    unsigned base = color >> 24;
    uint32_t rgb = color & 0xFFFFFF;
    bool hole = s == hole_surf;
    COUNT(s, x1 - x0, y1 - y0);
    if (hole && s == gfx_count_surf) {
        int w0 = imin(x1, hole_x1) - imax(x0, hole_x0), h0 = imin(y1, hole_y1) - imax(y0, hole_y0);
        if (w0 > 0 && h0 > 0) gfx_count_px -= (uint64_t)w0 * (unsigned)h0;
    }
    int xa = imax(x + r, x0), xb = imin(x + w - r, x1);   /* the columns between the corners, clipped */
    if (xb < xa) xb = xa;
    uint8_t side[32];                                     /* alpha by distance (pixels) from those columns */
    int nside = r + blur <= (int)sizeof(side) ? r + blur : 0;
    for (int k = 0; k < nside; k++) side[k] = (uint8_t)shadow_alpha(k * 16 + 8 - r * 16, blur, base);
    for (int j = y0; j < y1; j++) {
        int qy = abs_i(j * 16 + 8 - my) - hh2;
        if (qy - r * 16 >= blur * 16) continue;
        uint32_t *row = &s->px[j * s->stride];
        bool hrow = hole && j >= hole_y0 && j < hole_y1;
        uint32_t mid = rgb | (shadow_alpha(qy > 0 ? qy - r * 16 : 0, blur, base) << 24);
        if (hrow && hole_x0 < xb && hole_x1 > xa) {
            span(row + xa, imin(hole_x0, xb) - xa, mid);
            int rs = imax(xa, hole_x1);
            span(row + rs, xb - rs, mid);
        } else span(row + xa, xb - xa, mid);
        for (int i = x0; i < x1; i++) {
            if (i == xa && xb > xa) i = xb;                /* the middle is done */
            if (i >= x1) break;
            if (hrow && i >= hole_x0 && i < hole_x1) continue;
            int qx = abs_i(i * 16 + 8 - mx) - hw2;
            unsigned a;
            if (qy > 0) {
                int d16 = (int)isqrt((uint32_t)(qx * qx + qy * qy)) - r * 16;
                if (d16 >= blur * 16) continue;
                a = shadow_alpha(d16, blur, base);
            } else if (nside) {
                if (qx >= nside * 16) continue;
                a = side[qx / 16];
            } else {
                if (qx - r * 16 >= blur * 16) continue;
                a = shadow_alpha(qx - r * 16, blur, base);
            }
            if (a) row[i] = mix(row[i], rgb, a);
        }
    }
}

void gfx_gradient_v(struct gfx_surface *s, int x, int y, int w, int h, uint32_t c0, uint32_t c1)
{
    if (scaled(s)) { edges(s, x, w, &x, &w); edges(s, y, h, &y, &h); }
    if (h <= 0) return;
    for (int j = 0; j < h; j++) {
        unsigned t = h > 1 ? (unsigned)(j * 255 / (h - 1)) : 0;
        uint32_t c = mix(c0 & 0xFFFFFF, c1, t) | 0xFF000000u;
        gfx_fill_real(s, x, y + j, w, 1, (c & 0xFFFFFF) | (((c0 >> 24) * (255 - t) + (c1 >> 24) * t) / 255) << 24);
    }
}

/* A line of the given thickness with round caps, anti-aliased (distance to the segment) */
void gfx_line(struct gfx_surface *s, int x0, int y0, int x1, int y1, int t, uint32_t color)
{
    if (scaled(s)) {
        x0 = gfx_px(x0, s->scale); y0 = gfx_px(y0, s->scale);
        x1 = gfx_px(x1, s->scale); y1 = gfx_px(y1, s->scale);
        t = gfx_line_px(t, s->scale);
    }
    int pad = t / 2 + 2;
    int ax = imax(imin(x0, x1) - pad, s->cx0), ay = imax(imin(y0, y1) - pad, s->cy0);
    int bx = imin(imax(x0, x1) + pad + 1, s->cx1), by = imin(imax(y0, y1) + pad + 1, s->cy1);
    int vx = (x1 - x0) * 16, vy = (y1 - y0) * 16;
    int64_t len2 = (int64_t)vx * vx + (int64_t)vy * vy;
    COUNT(s, bx - ax, by - ay);
    for (int j = ay; j < by; j++) for (int i = ax; i < bx; i++) {
        int px = (i * 16 + 8) - x0 * 16, py = (j * 16 + 8) - y0 * 16;
        int64_t u = len2 ? ((int64_t)px * vx + (int64_t)py * vy) : 0;
        int cx, cy;
        if (len2 == 0 || u <= 0) { cx = 0; cy = 0; }
        else if (u >= len2) { cx = vx; cy = vy; }
        else { cx = (int)((int64_t)vx * u / len2); cy = (int)((int64_t)vy * u / len2); }
        int dx = px - cx, dy = py - cy;
        int d = (int)isqrt((uint32_t)(dx * dx + dy * dy));
        int c = t * 8 - d + 8;
        if (c <= 0) continue;
        put(s, i, j, color, c >= 16 ? 255 : (unsigned)c * 255 / 16);
    }
}

void gfx_blit(struct gfx_surface *d, int dx, int dy, const struct gfx_surface *s, int sx, int sy, int w, int h)
{
    if (d == fhole_surf) fhole_surf = NULL;
    if (scaled(d)) { dx = gfx_px(dx, d->scale); dy = gfx_px(dy, d->scale); }
    if (sx < 0) { dx -= sx; w += sx; sx = 0; }
    if (sy < 0) { dy -= sy; h += sy; sy = 0; }
    if (sx + w > s->w) w = s->w - sx;
    if (sy + h > s->h) h = s->h - sy;
    if (dx < d->cx0) { int k = d->cx0 - dx; dx += k; sx += k; w -= k; }
    if (dy < d->cy0) { int k = d->cy0 - dy; dy += k; sy += k; h -= k; }
    if (dx + w > d->cx1) w = d->cx1 - dx;
    if (dy + h > d->cy1) h = d->cy1 - dy;
    if (w <= 0 || h <= 0) return;
    COUNT(d, w, h);
    for (int j = 0; j < h; j++) copy_px(&d->px[(dy + j) * d->stride + dx], &s->px[(sy + j) * s->stride + sx], w);
}

/* ---- text ---- */
int gfx_utf8_next(const char *s, const char *end, uint32_t *cp)
{
    unsigned char c = (unsigned char)s[0];
    int n = 1;
    uint32_t v = c;
    if (c >= 0xF0) { n = 4; v = c & 7; } else if (c >= 0xE0) { n = 3; v = c & 15; } else if (c >= 0xC0) { n = 2; v = c & 31; }
    else if (c >= 0x80) { *cp = 0xFFFD; return 1; }
    if (s + n > end) { *cp = 0xFFFD; return 1; }
    for (int i = 1; i < n; i++) {
        if (((unsigned char)s[i] & 0xC0) != 0x80) { *cp = 0xFFFD; return 1; }
        v = (v << 6) | ((unsigned char)s[i] & 63);
    }
    *cp = v;
    return n;
}

/* The glyph of cp in one face, or NULL. Printable ASCII is the first GFX_ASCII_COUNT glyphs of every face, in
 * order (tools/genfont.py checks it), so it is found by index; everything else is a few sparse ranges in one
 * table sorted by code point, found by halving. */
#define GFX_ASCII_COUNT 95
static const struct gfx_glyph *face_glyph(const struct gfx_font *f, uint32_t cp)
{
    if (cp - 0x20 < GFX_ASCII_COUNT && f->count >= GFX_ASCII_COUNT) return &f->glyphs[cp - 0x20];
    int lo = GFX_ASCII_COUNT < f->count ? GFX_ASCII_COUNT : 0, hi = f->count - 1;
    while (lo <= hi) {
        int mid = (lo + hi) / 2;
        uint32_t g = f->glyphs[mid].cp;
        if (g == cp) return &f->glyphs[mid];
        if (g < cp) lo = mid + 1; else hi = mid - 1;
    }
    return NULL;
}

/* The glyph of cp in face 'font' of one set of faces (one interface size) */
static const struct gfx_glyph *set_glyph(const struct gfx_font *set, int font, uint32_t cp, const uint8_t **bits)
{
    const struct gfx_font *f = &set[font];
    const struct gfx_glyph *g = face_glyph(f, cp);
    if (!g && font == GFX_BOLD) {                       /* line and block characters have one weight: the body face's */
        f = &set[GFX_BODY];
        g = face_glyph(f, cp);
    }
    if (!g) { f = &set[font]; g = face_glyph(f, '?'); }
    if (bits) *bits = g ? f->bits + g->off : NULL;
    return g;
}

const struct gfx_glyph *gfx_glyph_find(int font, uint32_t cp, const uint8_t **bits)
{
    if (font < 0 || font >= GFX_FONT_COUNT) font = GFX_BODY;
    return set_glyph(gfx_fonts, font, cp, bits);
}

static const volatile uint32_t none_failed;
const volatile uint32_t *gfx_atlas_failed = &none_failed;

/* The faces that hold the glyph pictures of a surface. A size that is not there (empty) or could not be
 * unpacked is drawn with the glyphs of 100 %. */
static const struct gfx_font *glyph_set(const struct gfx_surface *s)
{
    if (!scaled(s)) return gfx_fonts;
    int k = s->scale == 90 ? 0 : s->scale == 125 ? 1 : 2;
    bool there = __atomic_load_n(&gfx_fonts_scaled[k][0].count, __ATOMIC_ACQUIRE) && !(*gfx_atlas_failed >> k & 1);
    return there ? gfx_fonts_scaled[k] : gfx_fonts;
}

int gfx_font_height(int font) { return gfx_fonts[font].ascent + gfx_fonts[font].descent + 2; }
int gfx_font_advance(int font) { return gfx_fonts[font].advance; }

/* Fixed-width faces: the width is the number of characters times the advance, no glyph lookup needed */
int gfx_text_width_n(int font, const char *s, int n)
{
    const char *end = s + n;
    int chars = 0;
    while (s < end && *s) {
        uint32_t cp;
        s += gfx_utf8_next(s, end, &cp);
        chars++;
    }
    return chars * gfx_fonts[font].advance;
}

int gfx_text_width(int font, const char *s) { return gfx_text_width_n(font, s, (int)strlen(s)); }

#ifdef C3OS_TEST
void test_text_hook(const struct gfx_surface *s, int font, int x, int y, const char *str, int n);   /* test_hooks.c */
#endif

int gfx_text_n(struct gfx_surface *s, int font, int x, int y, const char *str, int n, uint32_t color)
{
#ifdef C3OS_TEST
    test_text_hook(s, font, x, y, str, n);
#endif
    if (font < 0 || font >= GFX_FONT_COUNT) font = GFX_BODY;
    const struct gfx_font *f = &gfx_fonts[font], *set = glyph_set(s);
    const char *end = str + n;
    int pen = x;                                        /* logical: the layout is that of 100 % */
    int base = y + 1 + f->ascent;
    int cell_y = y, cell_h = gfx_font_height(font);
    bool big = scaled(s);
    if (big) {
        base = gfx_px(base, s->scale);
        edges(s, y, cell_h, &cell_y, &cell_h);
    }
    unsigned ca = color >> 24;
    for (; str < end && *str; pen += f->advance) {
        uint32_t cp;
        str += gfx_utf8_next(str, end, &cp);
        const uint8_t *bm;
        const struct gfx_glyph *g = set_glyph(set, font, cp, &bm);
        if (!g) continue;
        int left = pen, cell_w = 0;
        if (big) edges(s, pen, f->advance, &left, &cell_w);     /* the real cell of this logical cell */
        int gx = left + g->x, gy = base + g->y;
        int x0 = s->cx0, y0 = s->cy0, x1 = s->cx1, y1 = s->cy1;
        if (big && set != gfx_fonts && cp - 0x2500 < 0xA0) {
            /* line and block characters are stored from the top left of the widest cell and cut to this one,
             * so that neighbouring cells join */
            gy = cell_y + g->y;
            x0 = imax(x0, left); x1 = imin(x1, left + cell_w);
            y0 = imax(y0, cell_y); y1 = imin(y1, cell_y + cell_h);
        }
        if (g->w && g->h && gx < x1 && gx + g->w > x0 && gy < y1 && gy + g->h > y0) {
            COUNT(s, g->w, g->h);
            int i0 = imax(x0 - gx, 0), i1 = imin(x1 - gx, g->w);
            for (int j = imax(y0 - gy, 0); j < imin(y1 - gy, g->h); j++) {
                uint32_t *row = &s->px[(gy + j) * s->stride + gx];
                const uint8_t *cov = &bm[j * g->w];
                if (ca == 255) cover(row + i0, cov + i0, i1 - i0, color);
                else for (int i = i0; i < i1; i++) if (cov[i]) put_px(row + i, color, cov[i] * ca / 255);
            }
        }
    }
    return pen - x;
}

int gfx_text(struct gfx_surface *s, int font, int x, int y, const char *str, uint32_t color)
{
    return gfx_text_n(s, font, x, y, str, (int)strlen(str), color);
}
