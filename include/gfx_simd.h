/* The pixel loops of gui/gfx.c on vector registers: user space only (user/lib/gfx_simd.c). Each does the pixels
 * of whole groups of 8 and returns their number; the caller does the rest. */
#ifndef GFX_SIMD_H
#define GFX_SIMD_H
#include <stdint.h>

/* p[i] = mix(p[i], color, color >> 24); alpha 1..254 */
int gfx_simd_blend(uint32_t *p, int n, uint32_t color);
/* d[i] = mix(d[i], src[i], src[i] >> 24) */
int gfx_simd_image(uint32_t *d, const uint32_t *src, int n);
/* p[i] as put() of color at coverage cov[i] */
int gfx_simd_cover(uint32_t *p, const uint8_t *cov, int n, uint32_t color);
#endif
