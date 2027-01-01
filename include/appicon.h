/* appicon.h - app, file and drive icons: the formats and the one routine that draws them (lib/appicon.c).
 *
 * An icon is a full-color picture inside a rounded-square tile, the same in the light and the dark theme, drawn
 * for each of the sizes 16, 24, 32, 48 and 96 px. Packaged apps ship it as "icon.c3icon" (docs/packages.md);
 * the system's own icons are in the image, packed (tools/genappicons.py, proc/atlas.c).
 *
 * Format 3, APPICON_BYTES (14408) bytes, made by tools/c3icon.py:
 *
 *   offset  size   field
 *        0      4  magic "C3IC"
 *        4      1  version, 3
 *        5      3  reserved, 0
 *        8   1024  256 colors of 4 bytes: blue, green, red, alpha, not premultiplied; color 0 is all zero
 *     1032  13376  one byte a pixel, a color number, rows from the top: 16x16, 24x24, 32x32, 48x48, 96x96
 *
 * A pixel outside the tile (where the tile mask is 0) uses color 0.
 *
 * Format 2, APPICON_V2_BYTES (2696) bytes, is what older packages ship and is still accepted: byte 5 is one of
 * six accents, bytes 6 and 7 are 0, then masks of 16, 32 and 64 px with 4 bits a pixel, the left one of two in
 * the high bits. A value says how much of tile, dark and light a pixel is: 0 the accent, 1 to 5 from the accent
 * to dark in fifths, 6 to 10 to light, 11 to 14 from dark to light, 15 dark. 24 and 48 px are area averages of
 * the 32 and 64 px masks; the tile is flat in its accent.
 *
 * An app without a usable icon gets a letter tile: a gradient that follows from its id, and a white letter.
 *
 * Architecture neutral, no floating point. Rust: rust/meokit/src/appicon.rs binds to appicon_draw; there is no
 * second implementation. */
#pragma once
#include <stddef.h>
#include <stdint.h>

#define APPICON_MAGIC    "C3IC"
#define APPICON_VERSION  3
#define APPICON_HEADER   8
#define APPICON_COLORS   256
#define APPICON_PIXELS   (16 * 16 + 24 * 24 + 32 * 32 + 48 * 48 + 96 * 96)
#define APPICON_BYTES    (APPICON_HEADER + 4 * APPICON_COLORS + APPICON_PIXELS)   /* a buffer for any icon */
#define APPICON_V2_BYTES (APPICON_HEADER + 128 + 512 + 2048)
#define APPICON_ACCENTS  6                  /* format 2: pink, blue, teal, green, yellow, red */
#define APPICON_GRADIENTS 6                 /* color pairs of the letter tile */
#define APPICON_LETTERS  36                 /* A-Z, 0-9 */
/* 4 bits a pixel: per size, a cell of (size / 2) x (7 size / 8 - size / 4) pixels for each letter */
#define APPICON_LETTER_BYTES (APPICON_LETTERS * (40 + 90 + 160 + 360 + 1440))
#define APPICON_ID_MAX   16                 /* a system icon's name, with its terminating 0 */

/* The system's icons and what drawing needs beside an icon. There is one copy in memory: the image holds it
 * packed, the kernel unpacks it at first use and every process maps those pages read-only. */
struct appicon_art {
    uint32_t count;
    uint8_t tile[APPICON_PIXELS];           /* coverage of the tile, 0-255, the five sizes one after the other */
    uint8_t letters[APPICON_LETTER_BYTES];
    struct appicon_named { char id[APPICON_ID_MAX]; uint8_t icon[APPICON_BYTES]; } icons[];
};

/* The art: unpacked by the kernel (proc/atlas.c), the mapped copy in a process (user/lib/appart.c). NULL when
 * there was no memory to unpack it: nothing is drawn then. */
const struct appicon_art *appicon_art(void);

/* Is this a whole, valid icon of either format? 0, or -1: wrong length for its version, magic, version, reserved
 * bytes, accent, color 0, or a pixel outside the tile. */
int appicon_check(const void *icon, size_t len);

/* The bytes of the icon that starts at 'icon', by its version byte: for handing a checked icon on. A buffer that
 * was made for format 2 gets no more than it holds. */
static inline size_t appicon_length(const void *icon)
{
    return ((const uint8_t *)icon)[4] == APPICON_VERSION ? APPICON_BYTES : APPICON_V2_BYTES;
}

/* The system icon of that name ("explorer", "prefs", "item-folder" ...), APPICON_BYTES long, or NULL */
const void *appicon_builtin(const char *id);

/* The color pair of the letter tile of an app: the sum of the bytes of its id, modulo APPICON_GRADIENTS */
int appicon_gradient_for(const char *id);

#ifndef APPICON_NO_DRAW
struct gfx_surface;
/* Memory for the scaled icons that are kept between draws; provided by whoever links the drawing */
void *appicon_alloc(size_t n);
void appicon_free(void *p);
/* Draw the icon of an app with its top left corner at (x, y). size is in logical pixels, 16 or more (below that
 * nothing is drawn). At the interface size of s it covers gfx_px(size) real pixels: taken from the smallest
 * stored size that is at least that big, copied one for one if equal and otherwise averaged down, or enlarged
 * from the 96 px one above 96.
 * icon, len: the icon and the number of bytes that are really there (more than the icon needs is fine, so a
 * buffer of APPICON_BYTES can hold either format); NULL for an app without one. A buffer that is too short or
 * not valid is never read past its end: the letter tile is drawn, with the first letter of name in upper case,
 * or, if that is not A-Z or 0-9, the first letter or digit of id. */
void appicon_draw(struct gfx_surface *s, int x, int y, int size, const void *icon, size_t len, const char *id, const char *name);
#endif
