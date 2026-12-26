/* The signed list of a package repository (include/repo_list.h). */
#include "repo_list.h"
#include "sha256.h"
#include "monocypher-ed25519.h"

#define LINE_MAX 320

static size_t slen(const char *s) { size_t n = 0; while (s[n]) n++; return n; }

static bool same(const char *a, const char *b)
{
    while (*a && *a == *b) a++, b++;
    return *a == *b;
}

/* The next line of the text into buf, without its newline. 1, 0 at the end, -1 for a line that is too long, has
 * no newline or holds a control character. */
static int next_line(const char *text, size_t n, size_t *at, char buf[LINE_MAX])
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
static char *word(char **at)
{
    char *p = *at, *e = p;
    while (*e && *e != ' ') e++;
    if (e == p) return NULL;
    *at = *e ? e + 1 : e;
    *e = 0;
    return p;
}

/* "<key> <rest>": the rest, or NULL if the line is not of this key */
static char *value(char *line, const char *key)
{
    while (*key && *line == *key) line++, key++;
    return !*key && *line == ' ' && line[1] ? line + 1 : NULL;
}

static bool number(const char *s, uint32_t max, uint32_t *out)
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

static int nibble(char c) { return c >= '0' && c <= '9' ? c - '0' : c >= 'a' && c <= 'f' ? c - 'a' + 10 : -1; }

static bool hex(const char *s, uint8_t *out, size_t bytes)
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
static bool printable(const char *s)
{
    for (; *s; s++) if (*s < 0x20 || *s > 0x7e) return false;
    return true;
}

static bool copy(char *out, size_t max, const char *s)
{
    size_t n = slen(s);
    if (!n || n >= max) return false;
    for (size_t i = 0; i <= n; i++) out[i] = s[i];
    return true;
}

/* "YYYY-MM-DD" -> the first second after that day */
static bool date(const char *s, uint32_t *out)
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

static bool id_ok(const char *id)
{
    size_t n = slen(id);
    if (!n || n > 31 || id[0] == '-') return false;
    for (size_t i = 0; i < n; i++)
        if (!((id[i] >= 'a' && id[i] <= 'z') || (id[i] >= '0' && id[i] <= '9') || id[i] == '-')) return false;
    return true;
}

static bool version(const char *s, uint32_t *vcode)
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

/* A name in the repository's folder, never a path */
static bool file_ok(const char *s)
{
    size_t n = slen(s);
    if (n < 7 || n >= REPO_FILE_MAX || s[0] == '.' || !same(s + n - 6, ".c3pkg")) return false;
    for (size_t i = 0; i < n; i++)
        if (!((s[i] >= 'a' && s[i] <= 'z') || (s[i] >= 'A' && s[i] <= 'Z') || (s[i] >= '0' && s[i] <= '9') ||
              s[i] == '.' || s[i] == '_' || s[i] == '-' || s[i] == '+'))
            return false;
    return true;
}

static bool package_line(char *rest, struct repo_package *p)
{
    char *w[8];
    for (int i = 0; i < 8; i++) if (!(w[i] = word(&rest))) return false;
    if (*rest) return false;
    uint32_t abi, size, installed;
    if (!id_ok(w[0]) || !copy(p->id, sizeof(p->id), w[0]) || !version(w[1], &p->vcode) ||
        !copy(p->version, sizeof(p->version), w[1]) || !number(w[2], 65535, &abi) ||
        !number(w[4], 1u << 30, &size) || !size || !number(w[5], 1u << 30, &installed) ||
        !hex(w[6], p->sha256, 32) || !file_ok(w[7]) || !copy(p->file, sizeof(p->file), w[7]))
        return false;
    p->arch = same(w[3], "aarch64") ? 1 : same(w[3], "x86_64") ? 2 : 0;
    p->abi = (uint16_t)abi;
    p->size = size;
    p->installed = installed;
    p->nneeds = 0;
    p->title[0] = 0;
    return p->arch != 0;
}

/* "needs <id> <abi>" of the package before it */
static bool needs_line(char *rest, struct repo_package *p)
{
    char *id = word(&rest), *abi = id ? word(&rest) : NULL;
    uint32_t v;
    if (!abi || *rest || p->nneeds == REPO_NEEDS_MAX || !id_ok(id) || !number(abi, 65535, &v) || !v) return false;
    if (!copy(p->needs[p->nneeds].id, sizeof(p->needs[0].id), id)) return false;
    p->needs[p->nneeds++].abi = (uint16_t)v;
    return true;
}

/* The header, and the packages: all of them checked, number `want` also copied to out if asked for */
static int walk(const char *text, size_t n, struct repo_list *l, uint32_t want, struct repo_package *out)
{
    static const char *const head[] = { "name", "owner", "serial", "expires", "key" };
    char line[LINE_MAX];
    size_t at = 0;
    if (n > REPO_LIST_MAX || next_line(text, n, &at, line) != 1 || !same(line, "senos-repo 1")) return REPO_E_FORMAT;
    for (size_t i = 0; i < sizeof(*l); i++) ((uint8_t *)l)[i] = 0;
    for (int i = 0; i < 5; i++) {
        if (next_line(text, n, &at, line) != 1) return REPO_E_FORMAT;
        char *v = value(line, head[i]);
        bool ok = v && (i == 0 ? printable(v) && copy(l->name, sizeof(l->name), v) :
                        i == 1 ? printable(v) && copy(l->owner, sizeof(l->owner), v) :
                        i == 2 ? number(v, 0xffffffffu, &l->serial) && l->serial : i == 3 ? date(v, &l->expires) :
                        hex(v, l->key, 32));
        if (!ok) return REPO_E_FORMAT;
    }
    int r, stage = 0;                       /* 0: next-key may come, 1: signers, 2: packages and their needs */
    struct repo_package last;
    while ((r = next_line(text, n, &at, line)) == 1) {
        char *v;
        if (stage == 0 && (v = value(line, "next-key"))) {
            if (!hex(v, l->next_key, 32)) return REPO_E_FORMAT;
            l->has_next = 1;
            stage = 1;
        } else if (stage < 2 && (v = value(line, "signer"))) {
            if (l->nsigners == REPO_SIGNERS_MAX || !hex(v, l->signer[l->nsigners++], 32)) return REPO_E_FORMAT;
            stage = 1;
        } else if ((v = value(line, "package"))) {
            if (l->npackages == REPO_PACKAGES_MAX || !package_line(v, &last)) return REPO_E_FORMAT;
            if (out && l->npackages == want) *out = last;
            l->npackages++;
            stage = 2;
        } else if (stage == 2 && (v = value(line, "title"))) {
            if (last.title[0] || !printable(v) || !copy(last.title, sizeof(last.title), v)) return REPO_E_FORMAT;
            if (out && l->npackages == want + 1) *out = last;
        } else if (stage == 2 && (v = value(line, "needs"))) {
            if (!needs_line(v, &last)) return REPO_E_FORMAT;
            if (out && l->npackages == want + 1) *out = last;
        } else return REPO_E_FORMAT;
    }
    return r ? REPO_E_FORMAT : REPO_OK;
}

int repo_list_parse(const char *text, size_t n, struct repo_list *out) { return walk(text, n, out, 0, NULL); }

int repo_list_package(const char *text, size_t n, uint32_t i, struct repo_package *out)
{
    struct repo_list l;
    int r = walk(text, n, &l, i, out);
    return r ? r : i < l.npackages ? REPO_OK : REPO_E_FORMAT;
}

int repo_list_check(const char *text, size_t n, const uint8_t sig[64], const uint8_t *pinned, const uint8_t *next,
                    uint32_t min_serial, uint32_t now, struct repo_list *out)
{
    int r = repo_list_parse(text, n, out);
    if (r) return r;
    uint8_t msg[sizeof(REPO_SIGN_PURPOSE) + 32];
    struct sha256 s;
    for (size_t i = 0; i < sizeof(REPO_SIGN_PURPOSE); i++) msg[i] = (uint8_t)REPO_SIGN_PURPOSE[i];
    sha256_init(&s);
    sha256_update(&s, text, n);
    sha256_final(&s, msg + sizeof(REPO_SIGN_PURPOSE));
    if (pinned) {                           /* first: which key speaks; then whether it really does */
        bool is_pinned = true, is_next = next != NULL;
        for (int i = 0; i < 32; i++) {
            is_pinned = is_pinned && out->key[i] == pinned[i];
            is_next = is_next && out->key[i] == next[i];
        }
        if (!is_pinned && !is_next) return REPO_E_KEY;
    }
    if (crypto_ed25519_check(sig, out->key, msg, sizeof(msg))) return REPO_E_SIGNATURE;
    if (out->serial < min_serial) return REPO_E_OLD;
    if (!now) return REPO_E_CLOCK;
    return now < out->expires ? REPO_OK : REPO_E_EXPIRED;
}

bool repo_name_reserved(const char *name)
{
    static const char *const kept[] = { "meoos", "senos", "built-in" };
    while (*name == ' ') name++;
    for (size_t k = 0; k < sizeof(kept) / sizeof(kept[0]); k++) {
        const char *a = name, *b = kept[k];
        while (*b && (*a >= 'A' && *a <= 'Z' ? *a + 32 : *a) == *b) a++, b++;
        while (*a == ' ') a++;
        if (!*b && !*a) return true;
    }
    return false;
}

void repo_key_fingerprint(const uint8_t key[32], char out[33])
{
    static const char digit[] = "0123456789abcdef";
    struct sha256 s;
    uint8_t d[32];
    sha256_init(&s);
    sha256_update(&s, key, 32);
    sha256_final(&s, d);
    for (int i = 0; i < 16; i++) { out[2 * i] = digit[d[i] >> 4]; out[2 * i + 1] = digit[d[i] & 15]; }
    out[32] = 0;
}

const char *repo_strerror(int err)
{
    switch (err) {
    case REPO_OK:          return "ok";
    case REPO_E_FORMAT:    return "not a valid repository list";
    case REPO_E_SIGNATURE: return "invalid signature";
    case REPO_E_KEY:       return "the repository's key changed";
    case REPO_E_OLD:       return "the list is older than one seen before";
    case REPO_E_EXPIRED:   return "the list has expired";
    case REPO_E_CLOCK:     return "the date is not set";
    case REPO_E_NAME:      return "the name belongs to the system";
    }
    return "unknown error";
}
