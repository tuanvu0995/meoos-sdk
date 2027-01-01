/* gfx.h - 2D drawing for the MeoOS GUI: anti-aliased rounded rectangles, shadows, alpha blending and
 * text with pre-rendered JetBrains Mono glyphs. Integer math only (the kernel has no floating point).
 * A surface has an interface size (docs/ui-scale.md): callers give logical pixels, the functions here turn
 * them into pixels of the surface.
 * Colors are 0xAARRGGBB (not premultiplied); alpha 0xFF = opaque. Used by the compositor and, through
 * the Rust crate rust/c3ui, by apps. Everything draws into a struct gfx_surface and is clipped to it. */
#pragma once
#include <stdint.h>
#include <stddef.h>

struct gfx_surface {
    uint32_t *px;               /* 0xXXRRGGBB, stride in pixels */
    int w, h, stride;
    int cx0, cy0, cx1, cy1;     /* clip rectangle [cx0,cx1) x [cy0,cy1), set by gfx_clip */
    int scale;                  /* interface size in percent, set by gfx_set_scale; 0 = 100 */
};
/* px, w, h, stride and the clip rectangle are real pixels. rust/meokit/src/gfx.rs has the same fields, and
 * asserts the same places. */
_Static_assert(offsetof(struct gfx_surface, scale) == 36 && sizeof(struct gfx_surface) == 40,
               "rust/meokit/src/gfx.rs mirrors this struct");

#define GFX_RGB(r, g, b)       (0xFF000000u | ((uint32_t)(r) << 16) | ((uint32_t)(g) << 8) | (uint32_t)(b))
#define GFX_RGBA(r, g, b, a)   (((uint32_t)(a) << 24) | ((uint32_t)(r) << 16) | ((uint32_t)(g) << 8) | (uint32_t)(b))

void gfx_surface_init(struct gfx_surface *s, uint32_t *px, int w, int h, int stride);    /* at 100 % */

/* ---- interface size ----
 * The sizes that have atlases and icons: 90, 100, 125, 150. Any other value given to gfx_set_scale means 100.
 * Every x, y, width, height, radius and thickness given to a function below is in logical pixels, except where
 * it says "real". Text widths and font metrics are logical too. */
#define GFX_SCALED_COUNT 3                  /* the sizes other than 100 %: 90, 125, 150, in this order */
void gfx_set_scale(struct gfx_surface *s, int percent);
/* The one rounding of the system: the real position of the logical edge v. Rectangles are rounded by their
 * edges, never by their width, so that neighbours meet without a gap or an overlap. */
int gfx_px(int v, int percent);
/* The same rounded down and up: a damaged rectangle grows to cover every pixel it may touch. */
int gfx_px_floor(int v, int percent);
int gfx_px_ceil(int v, int percent);
/* The other way: the logical pixel whose real span [gfx_px(l), gfx_px(l + 1)) holds the real pixel p */
int gfx_unpx(int p, int percent);
/* The real thickness of a line t logical pixels thick: never 0; 1 px is 1 real pixel up to 125 % and 2 at 150 %. */
int gfx_line_px(int t, int percent);
void gfx_clip(struct gfx_surface *s, int x, int y, int w, int h);       /* intersect with the surface */
void gfx_clip_reset(struct gfx_surface *s);
/* For a display server that redraws one rectangle at a time: all drawing on s stays inside [x0,x1) x [y0,y1),
 * also across gfx_clip_reset, until gfx_clip_base(NULL, 0, 0, 0, 0). One surface at a time. */
void gfx_clip_base(struct gfx_surface *s, int x0, int y0, int x1, int y1);
/* gfx_shadow leaves out this rectangle of s (the caller covers it with opaque pixels next); s = NULL: off */
void gfx_shadow_hole(const struct gfx_surface *s, int x0, int y0, int x1, int y1);
/* The next gfx_blit into s covers this rectangle: until then gfx_rrect does not fill it. s = NULL: off */
void gfx_fill_hole(const struct gfx_surface *s, int x0, int y0, int x1, int y1);

void gfx_clear(struct gfx_surface *s, uint32_t color);
/* A side of exactly 1 is a line: it gets gfx_line_px(1), inside what a damaged rectangle around it covers. So
 * a box's own edge drawn this way can miss the box by a real pixel (outside it at 90 %, inside at 125 %): draw
 * a border with gfx_rrect_border(radius 0), not with four fills. */
void gfx_fill(struct gfx_surface *s, int x, int y, int w, int h, uint32_t color);
/* gfx_fill by the edges alone, also for a side of 1: for cells that must tile (graphs, pictures made of rects). */
void gfx_cells(struct gfx_surface *s, int x, int y, int w, int h, uint32_t color);
void gfx_rrect(struct gfx_surface *s, int x, int y, int w, int h, int radius, uint32_t color);
void gfx_rrect_border(struct gfx_surface *s, int x, int y, int w, int h, int radius, int thickness, uint32_t color);
void gfx_shadow(struct gfx_surface *s, int x, int y, int w, int h, int radius, int blur, int dy, uint32_t color);
void gfx_gradient_v(struct gfx_surface *s, int x, int y, int w, int h, uint32_t top, uint32_t bottom);
void gfx_line(struct gfx_surface *s, int x0, int y0, int x1, int y1, int thickness, uint32_t color);
/* Pictures are not scaled here: (dx, dy) is logical, (sx, sy, w, h) are pixels of src, placed one for one. */
void gfx_blit(struct gfx_surface *dst, int dx, int dy, const struct gfx_surface *src, int sx, int sy, int w, int h);
/* For what has a source of its own at the real size (icons): all arguments are real pixels. */
void gfx_fill_real(struct gfx_surface *s, int x, int y, int w, int h, uint32_t color);
void gfx_mask_real(struct gfx_surface *s, int x, int y, int w, int h, const uint8_t *coverage, uint32_t color);
/* A w x h picture of 0xAARRGGBB pixels (not premultiplied), blended one for one */
void gfx_image_real(struct gfx_surface *s, int x, int y, int w, int h, const uint32_t *argb);

/* Text. UTF-8 in; y is the top of the line box (gfx_font_height tall). Returns the pixel width drawn.
 * Every face is fixed-width: each character, also one the atlas lacks (drawn as '?'), advances by
 * gfx_font_advance pixels, so the width of a text is its character count times that advance.
 * Faces: body 8 px advance, bold 8, small 7, large 16, semibold 7. All have ASCII, Latin-1, Latin Extended-A and Vietnamese. */
enum { GFX_BODY = 0, GFX_BOLD, GFX_SMALL, GFX_LARGE, GFX_SEMIBOLD, GFX_FONT_COUNT };
int  gfx_text(struct gfx_surface *s, int font, int x, int y, const char *utf8, uint32_t color);
int  gfx_text_n(struct gfx_surface *s, int font, int x, int y, const char *utf8, int bytes, uint32_t color);
int  gfx_text_width(int font, const char *utf8);
int  gfx_text_width_n(int font, const char *utf8, int bytes);
int  gfx_font_height(int font);
int  gfx_font_advance(int font);                                        /* pixels per character */
int  gfx_utf8_next(const char *s, const char *end, uint32_t *cp);       /* bytes consumed (>= 1) */

/* The atlas (gui/gfx_fontdata.c, generated by tools/genfont.py). A glyph is a w x h coverage bitmap at bits + off,
 * placed x pixels right of the pen and y pixels below the baseline (y is negative above it). */
struct gfx_glyph { uint16_t cp; uint8_t w, h; int8_t x, y; uint32_t off; };
struct gfx_font { const struct gfx_glyph *glyphs; int count; const uint8_t *bits; int ascent, descent, advance; };
extern const struct gfx_font gfx_fonts[GFX_FONT_COUNT];
/* The faces at 90, 125 and 150 %: advance is the narrowest real cell. Lines are laid out with the metrics of
 * gfx_fonts; these give the glyph pictures only. In the kernel a size is empty (count 0) until it is unpacked
 * (atlas_use(), proc.h); in a program the tables are there from the start and the first read unpacks. */
extern struct gfx_font gfx_fonts_scaled[GFX_SCALED_COUNT][GFX_FONT_COUNT];
/* The icon masks at those sizes, read by icon_draw; NULL in the kernel until unpacked */
extern const uint8_t *gfx_icons_scaled;
/* Blocks that could not be unpacked, a bit each (1 << k for the faces of size k, GFX_ATLAS_ICONS): what draws
 * then uses the glyphs of 100 % and touches nothing of the block. Points at the system page in a program. */
#define GFX_ATLAS_ICONS (1u << GFX_SCALED_COUNT)
extern const volatile uint32_t *gfx_atlas_failed;
/* The glyph that gfx_text draws for code point cp in a face, for code that places glyphs itself (a terminal
 * grid). *bits (if not NULL) is set to its w x h coverage bitmap; a glyph with w or h 0 has no pixels. The pen
 * is at the left of the character cell on the baseline, which is row 1 + ascent of the line box: the glyph's
 * top left pixel is x right of and y below the pen (y is negative above the baseline).
 * A code point the face does not have gives the glyph of '?', never NULL for the faces built into the system.
 * GFX_BODY also has the box drawing characters and block elements (U+2500-259F), drawn to fill their
 * gfx_font_advance x gfx_font_height cell so that neighbouring cells join; GFX_BOLD shows the same ones. */
const struct gfx_glyph *gfx_glyph_find(int font, uint32_t cp, const uint8_t **bits);
