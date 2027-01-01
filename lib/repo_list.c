/* The signed list of a package repository (include/repo_list.h). */
#include "repo_list.h"
#include "list_text.h"
#include "sha256.h"
#include "monocypher-ed25519.h"

static bool id_ok(const char *id)
{
    size_t n = slen(id);
    if (!n || n > 31 || id[0] == '-') return false;
    for (size_t i = 0; i < n; i++)
        if (!((id[i] >= 'a' && id[i] <= 'z') || (id[i] >= '0' && id[i] <= '9') || id[i] == '-')) return false;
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
        !hex(w[6], p->sha256, 32) || !file_ok(w[7], ".c3pkg", REPO_FILE_MAX) || !copy(p->file, sizeof(p->file), w[7]))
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
