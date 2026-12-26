#include "kernel.h"

/* Word-aligned blocks are moved a whole word at a time. Besides being several times faster, this is
 * required: drivers copy keys and tables straight into 32-bit device registers, and a register written
 * one byte at a time ends up holding garbage. */
typedef uint32_t __attribute__((may_alias)) word_t;

void *memset(void *d, int c, size_t n)
{
    uint8_t *p = d;
    if (((uintptr_t)p & 3) == 0) {
        word_t *w = d;
        word_t v = (uint8_t)c * 0x01010101u;
        for (; n >= 4; n -= 4) *w++ = v;
        p = (uint8_t *)w;
    }
    while (n--) *p++ = (uint8_t)c;
    return d;
}

void *memcpy(void *d, const void *s, size_t n)
{
    uint8_t *a = d;
    const uint8_t *b = s;
#if UINTPTR_MAX > 0xFFFFFFFFu
    if ((((uintptr_t)a | (uintptr_t)b) & 7) == 0) {         /* 64-bit: 32 bytes per step */
        typedef uint64_t __attribute__((may_alias)) word64_t;
        word64_t *qa = d;
        const word64_t *qb = s;
        for (; n >= 32; n -= 32, qa += 4, qb += 4) {
            word64_t t0 = qb[0], t1 = qb[1], t2 = qb[2], t3 = qb[3];
            qa[0] = t0; qa[1] = t1; qa[2] = t2; qa[3] = t3;
        }
        for (; n >= 8; n -= 8) *qa++ = *qb++;
        a = (uint8_t *)qa;
        b = (const uint8_t *)qb;
    }
#endif
    if ((((uintptr_t)a | (uintptr_t)b) & 3) == 0) {
        word_t *wa = (word_t *)a;
        const word_t *wb = (const word_t *)b;
        for (; n >= 4; n -= 4) *wa++ = *wb++;
        a = (uint8_t *)wa;
        b = (const uint8_t *)wb;
    }
    while (n--) *a++ = *b++;
    return d;
}

void *memmove(void *d, const void *s, size_t n)
{
    uint8_t *a = d;
    const uint8_t *b = s;
    if (a < b) {
        while (n--) *a++ = *b++;
    } else {
        a += n; b += n;
        while (n--) *--a = *--b;
    }
    return d;
}

int memcmp(const void *a, const void *b, size_t n)
{
    const uint8_t *x = a, *y = b;
    for (; n--; x++, y++)
        if (*x != *y) return *x - *y;
    return 0;
}

size_t strlen(const char *s)
{
    size_t n = 0;
    while (s[n]) n++;
    return n;
}

int strcmp(const char *a, const char *b)
{
    while (*a && *a == *b) { a++; b++; }
    return (uint8_t)*a - (uint8_t)*b;
}

int strncmp(const char *a, const char *b, size_t n)
{
    for (; n; n--, a++, b++) {
        if (*a != *b) return (uint8_t)*a - (uint8_t)*b;
        if (!*a) break;
    }
    return 0;
}

size_t strlcpy(char *d, const char *s, size_t n)
{
    size_t i = 0;
    if (n) {
        for (; i + 1 < n && s[i]; i++) d[i] = s[i];
        d[i] = 0;
    }
    return strlen(s);
}

char *strchr(const char *s, int c)
{
    for (; *s; s++)
        if (*s == (char)c) return (char *)s;
    return NULL;
}

char *strrchr(const char *s, int c)
{
    const char *last = NULL;
    for (; *s; s++)
        if (*s == (char)c) last = s;
    return (char *)last;
}

char *strcpy(char *d, const char *s)
{
    char *r = d;
    while ((*d++ = *s++)) { }
    return r;
}

char *strstr(const char *h, const char *n)
{
    size_t len = strlen(n);
    for (; *h; h++)
        if (!strncmp(h, n, len)) return (char *)h;
    return len ? NULL : (char *)h;
}

size_t strspn(const char *s, const char *accept)
{
    size_t n = 0;
    while (s[n] && strchr(accept, s[n])) n++;
    return n;
}

size_t strcspn(const char *s, const char *reject)
{
    size_t n = 0;
    while (s[n] && !strchr(reject, s[n])) n++;
    return n;
}

/* Parse a decimal or hex (0x...) number. Returns false on an invalid string. */
bool parse_u32(const char *s, uint32_t *out)
{
    uint32_t v = 0;
    int base = 10;
    if (!s || !*s) return false;
    if (s[0] == '0' && (s[1] == 'x' || s[1] == 'X')) { base = 16; s += 2; if (!*s) return false; }
    for (; *s; s++) {
        int d;
        if (*s >= '0' && *s <= '9') d = *s - '0';
        else if (base == 16 && *s >= 'a' && *s <= 'f') d = *s - 'a' + 10;
        else if (base == 16 && *s >= 'A' && *s <= 'F') d = *s - 'A' + 10;
        else return false;
        v = v * base + d;
    }
    *out = v;
    return true;
}

int atoi(const char *s)
{
    int v = 0, sign = 1;
    while (*s == ' ') s++;
    if (*s == '-') { sign = -1; s++; }
    while (*s >= '0' && *s <= '9') v = v * 10 + (*s++ - '0');
    return v * sign;
}

/* ---- C library names needed by third-party binaries ---- */
int vsnprintf(char *buf, size_t n, const char *fmt, va_list ap)
{
    struct { char *p; size_t left; int total; } b = { buf, n, 0 };
    extern void sbuf_put_public(void *ctx, char c);
    kvfmt(sbuf_put_public, &b, fmt, ap);
    if (n) *b.p = 0;
    return b.total;
}

int snprintf(char *buf, size_t n, const char *fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    int r = vsnprintf(buf, n, fmt, ap);
    va_end(ap);
    return r;
}

int sprintf(char *buf, const char *fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    int r = vsnprintf(buf, 1024, fmt, ap);
    va_end(ap);
    return r;
}


#ifndef C3_USER     /* the user library (user/lib) has its own */
void abort(void)
{
    kprintf("\n*** abort() called in task %d (%s)\n", current_task->id, current_task->name);
    task_exit();
}

void __assert_func(const char *file, int line, const char *func, const char *expr)
{
    kprintf("\n*** assertion failed: %s (%s:%d %s)\n", expr ? expr : "?", file ? file : "?", line, func ? func : "?");
    abort();
}

struct c_timeval { long long tv_sec; long tv_usec; };
int gettimeofday(struct c_timeval *tv, void *tz)
{
    uint64_t us = platform_time_us();
    if (tv) { tv->tv_sec = (long long)(us / 1000000); tv->tv_usec = (long)(us % 1000000); }
    return 0;
}
#endif
