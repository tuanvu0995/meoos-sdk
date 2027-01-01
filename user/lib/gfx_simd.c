/* The pixel loops of the drawing library (gui/gfx.c) on vector registers, for user space only: the kernel builds
 * gfx.c without them and keeps its 64-bit word loops. NEON on ARM64; SSE2 on x86-64, AVX2 where the processor has
 * it (asked once). This file alone of the C library is built with vector registers (user/user.mk): every value it
 * hands over is an integer or a pointer, so its calls are the same for code built without them.
 *
 * Each function does the pixels that fill whole groups of 8 and returns how many that is; gfx.c does the rest
 * with its own per-pixel code. The sums are those of gfx.c's mix() in 16-bit lanes, so the pixels are the same
 * (tests/host/test_gfx_simd.c compares them with it). */
#include <stdbool.h>
#include <stdint.h>
#include "gfx_simd.h"

typedef uint8_t u8x32 __attribute__((vector_size(32)));
typedef uint16_t u16x8 __attribute__((vector_size(16)));
typedef uint16_t u16x32 __attribute__((vector_size(64)));
typedef uint8_t u8x8 __attribute__((vector_size(8)));

#define INLINE static inline __attribute__((always_inline))
#define EACH_PX(a) a, a, a, a
#define BYTES_OF(k) EACH_PX(4 * (k) + 3)           /* the alpha byte of pixel k, four times */
#define LANES_OF(k) EACH_PX(k)

INLINE u8x32 load(const uint32_t *p) { u8x32 v; __builtin_memcpy(&v, p, 32); return v; }
INLINE void store(uint32_t *p, u8x32 v) { __builtin_memcpy(p, &v, 32); }

/* (v + 127) / 255 of v = d * (255 - a) + c * a + 127 per lane, as mix(): exact while v < 65535 */
INLINE u8x32 div255(u16x32 v) { return __builtin_convertvector((v + 1 + (v >> 8)) >> 8, u8x32); }

/* Clear the fourth byte of every pixel (mix() returns no alpha) */
INLINE u8x32 rgb_only(u8x32 v)
{
    return (u8x32)((uint32_t __attribute__((vector_size(32))))v & 0xFFFFFF);
}

/* 8 pixels d toward the bytes c, by the alpha bytes a (four per pixel): mix(d, c, a) of each. Where a is 0 the
 * pixel stays as it was, its fourth byte too. */
INLINE u8x32 blend8(u8x32 d, u8x32 c, u8x32 a)
{
    u16x32 a16 = __builtin_convertvector(a, u16x32);
    u16x32 v = __builtin_convertvector(d, u16x32) * (255 - a16) + __builtin_convertvector(c, u16x32) * a16 + 127;
    u8x32 none = (u8x32)(a == 0);
    return (d & none) | (rgb_only(div255(v)) & ~none);
}

INLINE int blend_body(uint32_t *p, int n, uint32_t color)
{
    uint8_t a = (uint8_t)(color >> 24);
    u8x32 c = (u8x32)(uint32_t __attribute__((vector_size(32)))){ EACH_PX(color), EACH_PX(color) };
    u8x32 av = (u8x32){ 0 } + a;
    int i = 0;
    for (; i + 8 <= n; i += 8) store(p + i, blend8(load(p + i), c, av));
    return i;
}

INLINE int image_body(uint32_t *d, const uint32_t *src, int n)
{
    int i = 0;
    for (; i + 8 <= n; i += 8) {
        u8x32 c = load(src + i);
        u8x32 a = __builtin_shufflevector(c, c, BYTES_OF(0), BYTES_OF(1), BYTES_OF(2), BYTES_OF(3), BYTES_OF(4),
                                          BYTES_OF(5), BYTES_OF(6), BYTES_OF(7));
        store(d + i, blend8(load(d + i), c, a));
    }
    return i;
}

INLINE int cover_body(uint32_t *p, const uint8_t *cov, int n, uint32_t color)
{
    u8x32 c = (u8x32)(uint32_t __attribute__((vector_size(32)))){ EACH_PX(color), EACH_PX(color) };
    u16x8 ca = (u16x8){ 0 } + (uint16_t)(color >> 24);
    int i = 0;
    for (; i + 8 <= n; i += 8) {
        u8x8 k;
        __builtin_memcpy(&k, cov + i, 8);
        u16x8 x = __builtin_convertvector(k, u16x8) * ca + 127;
        u8x8 a = __builtin_convertvector((x + 1 + (x >> 8)) >> 8, u8x8);          /* put(): (ca * cov + 127) / 255 */
        u8x32 a4 = __builtin_shufflevector(a, a, LANES_OF(0), LANES_OF(1), LANES_OF(2), LANES_OF(3), LANES_OF(4),
                                           LANES_OF(5), LANES_OF(6), LANES_OF(7));
        store(p + i, blend8(load(p + i), c, a4));
    }
    return i;
}

#if defined(__x86_64__)
/* AVX2: the processor has it and the system saves its registers (XCR0 bits 1 and 2) */
static bool avx2(void)
{
    static int have = -1;
    if (have < 0) {
        uint32_t a, b, c, d, lo, hi;
        __asm__ volatile("cpuid" : "=a"(a), "=b"(b), "=c"(c), "=d"(d) : "a"(1), "c"(0));
        have = 0;
        if ((c >> 27) & 1) {                            /* OSXSAVE */
            __asm__ volatile("xgetbv" : "=a"(lo), "=d"(hi) : "c"(0));
            __asm__ volatile("cpuid" : "=a"(a), "=b"(b), "=c"(c), "=d"(d) : "a"(7), "c"(0));
            have = (lo & 6) == 6 && ((b >> 5) & 1);
        }
    }
    return have;
}
#define WIDE __attribute__((target("avx2")))
static WIDE int blend_avx2(uint32_t *p, int n, uint32_t color) { return blend_body(p, n, color); }
static WIDE int image_avx2(uint32_t *d, const uint32_t *s, int n) { return image_body(d, s, n); }
static WIDE int cover_avx2(uint32_t *p, const uint8_t *cov, int n, uint32_t color) { return cover_body(p, cov, n, color); }
#define WIDE_FIRST(call) if (avx2()) return call
#else
#define WIDE_FIRST(call)
#endif

int gfx_simd_blend(uint32_t *p, int n, uint32_t color)
{
    WIDE_FIRST(blend_avx2(p, n, color));
    return blend_body(p, n, color);
}

int gfx_simd_image(uint32_t *d, const uint32_t *src, int n)
{
    WIDE_FIRST(image_avx2(d, src, n));
    return image_body(d, src, n);
}

int gfx_simd_cover(uint32_t *p, const uint8_t *cov, int n, uint32_t color)
{
    WIDE_FIRST(cover_avx2(p, cov, n, color));
    return cover_body(p, cov, n, color);
}
