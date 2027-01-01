/* list_text.h - reading the text of a signed list: lib/repo_list.c and lib/driver_list.c. Every byte is from a
 * server nobody trusts, so each function takes only the one form it knows. */
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define LINE_MAX 320

static inline size_t slen(const char *s) { size_t n = 0; while (s[n]) n++; return n; }

static inline bool same(const char *a, const char *b)
{
    while (*a && *a == *b) a++, b++;
    return *a == *b;
}

/* The next line of the text into buf, without its newline. 1, 0 at the end, -1 for a line that is too long, has
 * no newline or holds a control character. */
static inline int next_line(const char *text, size_t n, size_t *at, char buf[LINE_MAX])
{
    size_t k = 0;
    if (*at >= n) return 0;
    for (; *at < n && text[*at] != '\n'; (*at)++) {
        unsigned char c = (unsigned char)text[*at];
        if (c < 0x20 || c == 0x7f || k + 1 >= LINE_MAX) return -1;
        buf[k++] = (char)c;
    }
    if (*at >= n) return -1;
    (*at)++;
    buf[k] = 0;
    return 1;
}

/* The next word of a line, cut off in place; NULL at the end or for an empty one */
static inline char *word(char **at)
{
    char *p = *at, *e = p;
    while (*e && *e != ' ') e++;
    if (e == p) return NULL;
    *at = *e ? e + 1 : e;
    *e = 0;
    return p;
}

/* "<key> <rest>": the rest, or NULL if the line is not of this key */
static inline char *value(char *line, const char *key)
{
    while (*key && *line == *key) line++, key++;
    return !*key && *line == ' ' && line[1] ? line + 1 : NULL;
}

static inline bool number(const char *s, uint32_t max, uint32_t *out)
{
    uint64_t v = 0;
    if (!*s) return false;
    for (; *s; s++) {
        if (*s < '0' || *s > '9') return false;
        v = v * 10 + (uint32_t)(*s - '0');
        if (v > max) return false;
    }
    *out = (uint32_t)v;
    return true;
}

static inline int nibble(char c) { return c >= '0' && c <= '9' ? c - '0' : c >= 'a' && c <= 'f' ? c - 'a' + 10 : -1; }

static inline bool hex(const char *s, uint8_t *out, size_t bytes)
{
    if (slen(s) != 2 * bytes) return false;
    for (size_t i = 0; i < bytes; i++) {
        int h = nibble(s[2 * i]), l = nibble(s[2 * i + 1]);
        if (h < 0 || l < 0) return false;
        out[i] = (uint8_t)(h << 4 | l);
    }
    return true;
}

/* A name that is shown to a user: nothing that could pass for other letters */
static inline bool printable(const char *s)
{
    for (; *s; s++) if (*s < 0x20 || *s > 0x7e) return false;
    return true;
}

static inline bool copy(char *out, size_t max, const char *s)
{
    size_t n = slen(s);
    if (!n || n >= max) return false;
    for (size_t i = 0; i <= n; i++) out[i] = s[i];
    return true;
}

/* "YYYY-MM-DD" -> the first second after that day */
static inline bool date(const char *s, uint32_t *out)
{
    static const uint16_t before[12] = { 0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334 };
    static const uint8_t days[12] = { 31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31 };
    if (slen(s) != 10 || s[4] != '-' || s[7] != '-') return false;
    char part[11];
    for (int i = 0; i <= 10; i++) part[i] = s[i];
    part[4] = part[7] = 0;
    uint32_t y, m, d;
    if (!number(part, 2099, &y) || !number(part + 5, 12, &m) || !number(part + 8, 31, &d) || y < 2025 || !m || !d) return false;
    bool leap = y % 4 == 0;                                     /* 2025 to 2099: no century rule */
    if (d > days[m - 1] || (m == 2 && d == 29 && !leap)) return false;
    uint32_t n = (y - 1970) * 365 + (y - 1969) / 4 + before[m - 1] + (leap && m > 2) + d - 1;
    *out = (n + 1) * 86400u;
    return true;
}

static inline bool version(const char *s, uint32_t *vcode)
{
    uint32_t part[3] = { 0, 0, 0 };
    int k = 0, digits = 0;
    for (; *s; s++) {
        if (*s >= '0' && *s <= '9') {
            part[k] = part[k] * 10 + (uint32_t)(*s - '0');
            if (part[k] > 1023 || ++digits > 4) return false;
        } else if (*s == '.' && digits && k < 2) { k++; digits = 0; }
        else return false;
    }
    *vcode = part[0] << 20 | part[1] << 10 | part[2];
    return digits && *vcode;
}

/* A name in the repository's folder, never a path: it ends in `ending` and is shorter than max */
static inline bool file_ok(const char *s, const char *ending, size_t max)
{
    size_t n = slen(s), k = slen(ending);
    if (n <= k || n >= max || s[0] == '.' || !same(s + n - k, ending)) return false;
    for (size_t i = 0; i < n; i++)
        if (!((s[i] >= 'a' && s[i] <= 'z') || (s[i] >= 'A' && s[i] <= 'Z') || (s[i] >= '0' && s[i] <= '9') ||
              s[i] == '.' || s[i] == '_' || s[i] == '-' || s[i] == '+'))
            return false;
    return true;
}
