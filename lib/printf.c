#include "kernel.h"

static void put_num(putc_fn put, void *ctx, uint64_t v, int base, bool upper, bool neg,
                    int width, bool left, bool zero)
{
    char tmp[24];
    int n = 0;
    const char *digits = upper ? "0123456789ABCDEF" : "0123456789abcdef";
    do { tmp[n++] = digits[v % base]; v /= base; } while (v);
    int len = n + (neg ? 1 : 0);
    if (!left && !zero) while (len < width) { put(ctx, ' '); width--; }
    if (neg) put(ctx, '-');
    if (!left && zero) while (len < width) { put(ctx, '0'); width--; }
    while (n) put(ctx, tmp[--n]);
    if (left) while (len < width) { put(ctx, ' '); width--; }
}

/* Supports: %c %s %d %i %u %o %x %X %p %%, flags '-' '0', width, precision of %s (.N or .*), l / ll / z */
void kvfmt(putc_fn put, void *ctx, const char *fmt, va_list ap)
{
    for (; *fmt; fmt++) {
        if (*fmt != '%') { put(ctx, *fmt); continue; }
        fmt++;
        bool left = false, zero = false;
        int width = 0, lng = 0;
        for (;; fmt++) {
            if (*fmt == '-') left = true;
            else if (*fmt == '0') zero = true;
            else break;
        }
        while (*fmt >= '0' && *fmt <= '9') width = width * 10 + (*fmt++ - '0');
        int precision = -1;                     /* none; only %s reads it */
        if (*fmt == '.') {
            precision = 0;
            if (*++fmt == '*') precision = va_arg(ap, int), fmt++;
            else while (*fmt >= '0' && *fmt <= '9') precision = precision * 10 + (*fmt++ - '0');
        }
        while (*fmt == 'l') { lng++; fmt++; }
        if (*fmt == 'z') { lng = 1; fmt++; }
        switch (*fmt) {
        case 'c': put(ctx, (char)va_arg(ap, int)); break;
        case 's': {
            const char *s = va_arg(ap, const char *);
            if (!s) s = "(null)";
            int len = 0;                        /* with a precision 's' need not end in a zero */
            while ((precision < 0 || len < precision) && s[len]) len++;
            if (!left) while (len < width) { put(ctx, ' '); width--; }
            for (int i = 0; i < len; i++) put(ctx, s[i]);
            if (left) while (len < width) { put(ctx, ' '); width--; }
            break;
        }
        case 'd': case 'i': {
            int64_t v = lng >= 2 ? va_arg(ap, long long) : lng == 1 ? (int64_t)va_arg(ap, long) : (int64_t)va_arg(ap, int);
            bool neg = v < 0;
            put_num(put, ctx, neg ? (uint64_t)-v : (uint64_t)v, 10, false, neg, width, left, zero);
            break;
        }
        case 'u': case 'x': case 'X': case 'o': {
            uint64_t v = lng >= 2 ? va_arg(ap, unsigned long long) : lng == 1 ? (uint64_t)va_arg(ap, unsigned long) : (uint64_t)va_arg(ap, unsigned int);
            put_num(put, ctx, v, *fmt == 'u' ? 10 : *fmt == 'o' ? 8 : 16, *fmt == 'X', false, width, left, zero);
            break;
        }
        case 'p':
            put(ctx, '0'); put(ctx, 'x');
            put_num(put, ctx, (uintptr_t)va_arg(ap, void *), 16, false, false, 2 * (int)sizeof(void *), false, true);
            break;
        case '%': put(ctx, '%'); break;
        case 0: return;
        default: put(ctx, '%'); put(ctx, *fmt); break;
        }
    }
}

struct sbuf { char *p; size_t left; int total; };

static void sbuf_put(void *ctx, char c)
{
    struct sbuf *b = ctx;
    b->total++;
    if (b->left > 1) { *b->p++ = c; b->left--; }
}

void sbuf_put_public(void *ctx, char c) { sbuf_put(ctx, c); }

int ksnprintf(char *buf, size_t n, const char *fmt, ...)
{
    struct sbuf b = { buf, n, 0 };
    va_list ap;
    va_start(ap, fmt);
    kvfmt(sbuf_put, &b, fmt, ap);
    va_end(ap);
    if (n) *b.p = 0;
    return b.total;
}
