/* appicon.h - app icons: one format and one drawing routine for the whole system (lib/appicon.c).
 *
 * An app icon is a rounded square tile filled with one accent color, with a flat glyph in two fixed colors on
 * it. The system draws the tile; an icon only says which accent and, per pixel, how much of "tile", "dark" and
 * "light" it is. So an icon can never draw outside its tile or use a color that is not in the palette. The same
 * icon is used in the light and the dark theme. Three sizes are stored, each drawn for its size and never scaled.
 *
 * The format, APPICON_BYTES (2696) bytes, used for packaged apps (the file "icon.c3icon" in a package, see
 * docs/packages.md) and for the system's own icons:
 *
 *   offset  size  field
 *        0     4  magic "C3IC"
 *        4     1  version, 2
 *        5     1  accent: 0 pink, 1 blue, 2 teal, 3 green, 4 yellow, 5 red
 *        6     2  reserved, 0
 *        8   128  mask 16 x 16
 *      136   512  mask 32 x 32
 *      648  2048  mask 64 x 64
 *
 * A mask is rows from top to bottom, each row left to right, 4 bits per pixel, 2 pixels per byte, the left
 * pixel of the two in the high four bits. Pixel values, which give edges their smoothing:
 *
 *    0        tile (the accent shows)
 *    1 to  5  from tile to dark in fifths; 5 is dark
 *    6 to 10  from tile to light in fifths; 10 is light
 *   11 to 14  from dark to light in fifths; 11 is one fifth light
 *   15        reserved, drawn as dark
 *
 * Mask pixels in the rounded corners of the tile are not drawn.
 *
 * Architecture neutral; the checks have no dependencies (APPICON_NO_DRAW leaves out the drawing, for host tests).
 * Rust: rust/meokit/src/appicon.rs binds to appicon_draw; there is no second implementation. */
#pragma once
#include <stdint.h>
#include <stddef.h>

#define APPICON_MAGIC    "C3IC"
#define APPICON_VERSION  2
#define APPICON_ACCENTS  6                  /* pink, blue, teal, green, yellow, red in the design's theme */
#define APPICON_HEADER   8
#define APPICON_BYTES    (APPICON_HEADER + 128 + 512 + 2048)

enum { APPICON_TILE = 0, APPICON_DARK = 5, APPICON_LIGHT = 10 };

/* Is this a usable icon? 0, or -1: wrong length, magic, version, accent or reserved bytes. */
int appicon_check(const void *icon, size_t len);

/* The accent of an app without an icon: chosen by hashing its id, so it is the same everywhere. */
int appicon_accent_for(const char *id);

/* The pixel at (x, y) of the mask for `size` (16, 32 or 64): a value from 0 to 14 as listed above (15 is
 * returned as APPICON_DARK); APPICON_TILE outside the mask. */
int appicon_pixel(const void *icon, int size, int x, int y);

#ifndef APPICON_NO_DRAW
struct gfx_surface;
/* Draw the icon of an app as a size x size tile with its top left corner at (x, y). size is 16, 32 or 64 (another
 * size gets the largest mask that fits, centred in the tile).
 * icon, len: the icon and the number of bytes that are really there; NULL and 0 for an app without one. The icon
 * is used only if appicon_check(icon, len) accepts it, so a buffer shorter than APPICON_BYTES is never read
 * past its end. Otherwise the tile takes the accent of appicon_accent_for(id) and shows the first letter of name
 * (of id if name is NULL or empty) in the dark color. */
void appicon_draw(struct gfx_surface *s, int x, int y, int size, const void *icon, size_t len, const char *id, const char *name);
#endif
