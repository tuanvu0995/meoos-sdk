/* The .c3pkg format: every check on untrusted package bytes is here (see include/pkg.h).
 * No kernel dependencies, so tools/c3pkg/format_test.c runs the same code on the host. */
#include "pkg.h"
#include "appid.h"
#include "sha256.h"
#include "helper_name.h"
#include "appicon.h"

static size_t slen(const char *s, size_t max)        /* length, or max if there is no NUL within max bytes */
{
    size_t n = 0;
    while (n < max && s[n]) n++;
    return n;
}

static bool same(const char *a, const char *b)
{
    while (*a && *a == *b) a++, b++;
    return *a == *b;
}

static bool starts(const char *s, const char *prefix)
{
    while (*prefix && *s == *prefix) s++, prefix++;
    return !*prefix;
}

/* A text field must be NUL terminated, padded with NULs and free of control characters */
static bool text_ok(const char *s, size_t max, bool may_be_empty)
{
    size_t n = slen(s, max);
    if (n == max || (!n && !may_be_empty)) return false;
    for (size_t i = 0; i < n; i++) if ((unsigned char)s[i] < 0x20 || s[i] == 0x7f) return false;
    for (size_t i = n; i < max; i++) if (s[i]) return false;
    return true;
}

bool pkg_id_ok(const char *id) { return app_id_ok(id); }

/* Ids the system hands out itself: the SDK runs development builds as "dev-<name>" and the loader names a loose
 * program "file-<hash>". A package with such an id would inherit the permission grants made to those. */
bool pkg_id_reserved(const char *id) { return starts(id, "dev-") || starts(id, "file-"); }

/* Ids of the OS vendor's own packages: "meo-..." and the names people know MeoOS packages by, so that no other
 * signer (a repository a user added) can take one first. The list is part of the system image, which the vendor
 * signs; a new name comes with a system update. The header does not say who signed a package, so the installer
 * applies this rule after it has checked the signature. */
static const char *const vendor_ids[] = { "webkit", "lara", "media-codecs" };

bool pkg_id_vendor_only(const char *id)
{
    for (size_t i = 0; i < sizeof(vendor_ids) / sizeof(vendor_ids[0]); i++) if (same(id, vendor_ids[i])) return true;
    return starts(id, "meo-") || starts(id, "sen-");
}

/* A helper's name may have capitals and underscores (the names of WebKit's helpers do); ids never do. */
bool pkg_helper_name_ok(const char *name)
{
    return helper_name_rule(name, slen(name, PKG_ID_MAX));
}

/* Data packages have ids of their own, so that the id alone says where a package is installed. */
bool pkg_id_language(const char *id) { return starts(id, PKG_LANG_PREFIX) && id[sizeof(PKG_LANG_PREFIX) - 1]; }

/* The programs of the system image that are apps to a user, and the names they are shown under. The image itself knows
 * program names only; its services, examples and test programs are not here. */
static const struct { const char *id, *name; } system_apps[] = {
    { "explorer", "Files" }, { "keyapp", "KeyApp" }, { "prefs", "Settings" }, { "software", "Software" },
    { "taskmgr", "Task Manager" }, { "terminal", "Terminal" }, { "editor", "Editor" },
    { "video", "Video" }, { "photos", "Photos" }, { "music", "Music" }, { "clock", "Clock" }, { "notes", "Notes" },
    { "stickynotes", "Sticky Notes" }, { "archiver", "Archiver" },
};

/* Words a user reads as "this is the system" although no program is called that. The installer already refuses the id
 * of every program, command and shell word; this short list is only for what those rules cannot know. Kernel tasks do
 * not belong here: nothing may trust a program because of its name. */
/* "textedit" is the old name of the Editor: stored shortcuts and settings that say it are read as the Editor
 * (gui/session.c, desktop/shortcut.rs), so no package may take it. */
static const char *const system_words[] = { "system", "meoos", "senos", "files", "updates", "settings", "textedit" };

#define COUNT(a) (sizeof(a) / sizeof((a)[0]))

const char *pkg_system_app_name(const char *id)
{
    for (size_t i = 0; i < COUNT(system_apps); i++) if (same(system_apps[i].id, id)) return system_apps[i].name;
    return NULL;
}

/* Equal for a reader: ASCII case and spaces around the name do not count */
static bool reads_as(const char *name, const char *known)
{
    while (*name == ' ') name++;
    for (; *known; name++, known++) {
        char a = *name >= 'A' && *name <= 'Z' ? (char)(*name + 32) : *name;
        char b = *known >= 'A' && *known <= 'Z' ? (char)(*known + 32) : *known;
        if (a != b) return false;
    }
    while (*name == ' ') name++;
    return !*name;
}

bool pkg_looks_like_system(const char *id, const char *name)
{
    for (size_t i = 0; i < COUNT(system_apps); i++) if (reads_as(name, system_apps[i].name)) return true;
    for (size_t i = 0; i < COUNT(system_words); i++) if (same(id, system_words[i]) || reads_as(name, system_words[i])) return true;
    return false;
}

bool pkg_path_ok(const char *path)
{
    size_t n = slen(path, PKG_PATH_MAX);
    if (!n || n == PKG_PATH_MAX || path[0] == '/' || path[n - 1] == '/') return false;
    int depth = 0;
    size_t part = 0;                                          /* length of the current name */
    for (size_t i = 0; i < n; i++) {
        char c = path[i];
        bool start = i == 0 || path[i - 1] == '/';
        if (c == '/') { if (start || ++depth > PKG_DEPTH_MAX) return false; part = 0; continue; }
        if (start && c == '.') return false;                  /* ".", "..", and hidden names */
        if (!((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '.' || c == '_' || c == '-' ||
              c == '+'))                                      /* "libstdc++.so.6" */
            return false;
        if (++part > PKG_NAME_MAX) return false;
    }
    return true;
}

uint32_t pkg_parse_version(const char *s)
{
    uint32_t part[3] = { 0, 0, 0 };
    int k = 0, digits = 0;
    for (; *s; s++) {
        if (*s >= '0' && *s <= '9') {
            part[k] = part[k] * 10 + (uint32_t)(*s - '0');
            if (part[k] > 1023 || ++digits > 4) return 0;
        } else if (*s == '.' && digits && k < 2) { k++; digits = 0; }
        else return 0;
    }
    if (!digits) return 0;
    return part[0] << 20 | part[1] << 10 | part[2];
}

int pkg_check_header(const struct pkg_header *h, uint32_t file_size, int native_arch)
{
    if (h->magic != PKG_MAGIC || h->format != PKG_FORMAT) return PKG_E_FORMAT;
    if (h->arch != native_arch) return PKG_E_ARCH;
    if (h->total_size != file_size || file_size > PKG_MAX_SIZE) return PKG_E_FORMAT;
    if (h->flags != 0 && h->flags != PKG_HF_DEPS && h->flags != PKG_HF_SYSAPP && h->flags != PKG_HF_DATA) return PKG_E_FORMAT;
    if (h->flags == PKG_HF_SYSAPP && h->nfiles != 2) return PKG_E_FORMAT;
    if (!h->nfiles || h->nfiles > PKG_MAX_FILES) return PKG_E_FORMAT;
    if (file_size < sizeof(*h) + (uint32_t)h->nfiles * sizeof(struct pkg_file) + PKG_SIG_LEN) return PKG_E_FORMAT;
    if (!text_ok(h->id, sizeof(h->id), false) || !pkg_id_ok(h->id) || pkg_id_reserved(h->id)) return PKG_E_ID;
    if (!text_ok(h->name, sizeof(h->name), false) || !text_ok(h->version, sizeof(h->version), false) ||
        !text_ok(h->glyph, sizeof(h->glyph), true)) return PKG_E_FORMAT;
    for (size_t i = 0; h->name[i]; i++) if (h->name[i] == '=') return PKG_E_FORMAT;       /* pkg.info is key=value lines */
    if (!h->vcode || pkg_parse_version(h->version) != h->vcode || h->color > 0xFFFFFFu) return PKG_E_FORMAT;
    for (size_t i = 0; h->glyph[i]; i++) if (!(h->glyph[i] >= 'a' && h->glyph[i] <= 'z')) return PKG_E_FORMAT;
    for (size_t i = 0; i < sizeof(h->reserved); i++) if (h->reserved[i]) return PKG_E_FORMAT;
    /* the "lang-" ids and the data flag go together: an app cannot take such an id, data cannot take another */
    bool data = h->flags == PKG_HF_DATA;
    if (data != pkg_id_language(h->id) || starts(h->id, PKG_LANG_PREFIX) != data) return PKG_E_ID;
    if (data && (h->nfiles != 1 || h->glyph[0] || h->color)) return PKG_E_DATA;
    return PKG_OK;
}

size_t pkg_path_max(const char *id)
{
    /* the NUL, and the '/' between the app's directory and the path */
    return PKG_FULL_PATH_MAX - 1 - (sizeof(PKG_APPS_DIR "/" PKG_STAGING) - 1) - slen(id, PKG_ID_MAX - 1) - 1;
}

bool pkg_is_helper(const char *path) { return starts(path, PKG_HELPER_DIR); }

/* The order of the entries: by bytes, except that '/' comes before every other character, so that everything below
 * a directory follows its name at once. Then comparing with the entry before finds every duplicate and every file
 * that another entry needs as a directory. */
static int path_order(const char *a, const char *b)
{
    while (*a && *a == *b) a++, b++;
    unsigned x = *a == '/' ? 1 : (unsigned char)*a, y = *b == '/' ? 1 : (unsigned char)*b;
    return x < y ? -1 : x > y;
}

void pkg_scan_init(struct pkg_scan *s, const struct pkg_header *h)
{
    for (size_t i = 0; i < sizeof(s->prev); i++) s->prev[i] = 0;
    s->left = h->total_size - (uint32_t)sizeof(*h) - PKG_SIG_LEN;
    s->files = h->nfiles;
    s->helpers = 0;
    s->path_max = (uint16_t)pkg_path_max(h->id);
    s->exec = false;
    s->with_deps = (h->flags & PKG_HF_DEPS) != 0;
    s->deps_read = false;
    s->library = false;
    s->sysapp = h->flags == PKG_HF_SYSAPP;
    s->entry = 0;
    s->data = h->flags == PKG_HF_DATA;
}

static char lower(char c) { return c >= 'A' && c <= 'Z' ? (char)(c + 32) : c; }

/* Keep the helper's name, unless one is there that differs at most in case. */
static int add_helper(struct pkg_scan *s, const char *name)
{
    if (!pkg_helper_name_ok(name) || s->helpers >= PKG_MAX_HELPERS) return PKG_E_HELPER;
    for (int i = 0; i < s->helpers; i++) {
        const char *a = s->helper[i], *b = name;
        while (*a && lower(*a) == lower(*b)) a++, b++;
        if (!*a && !*b) return PKG_E_HELPER;
    }
    size_t n = 0;
    for (; name[n]; n++) s->helper[s->helpers][n] = name[n];
    s->helper[s->helpers++][n] = 0;
    return PKG_OK;
}

/* The two entries of a system app update, in this order and nothing else; f's path has passed the common rules. */
static int scan_sysapp(struct pkg_scan *s, const struct pkg_file *f)
{
    bool elf = s->entry == 0;
    if (!same(f->path, elf ? PKG_EXEC_NAME : PKG_SYSAPP_RECORD)) return PKG_E_PATH;
    if (f->size > s->left) return PKG_E_FORMAT;
    if (elf && (f->size < 64 || f->size > PKG_SYSAPP_ELF_MAX)) return PKG_E_EXEC;
    if (!elf && (f->size < PKG_SYSAPP_RECORD_MIN || f->size > PKG_SYSAPP_RECORD_MAX)) return PKG_E_FORMAT;
    s->exec = true;
    s->left -= f->size;
    s->entry++;
    return PKG_OK;
}

int pkg_scan_entry(struct pkg_scan *s, const struct pkg_file *f)
{
    if (!s->files || s->left < sizeof(*f)) return PKG_E_FORMAT;
    s->files--;
    s->left -= (uint32_t)sizeof(*f);
    if (s->data) {                                                    /* this one file, by this very name */
        if (!text_ok(f->path, sizeof(f->path), false) || !same(f->path, PKG_LANG_FILE) || f->size > PKG_LANG_MAX)
            return PKG_E_DATA;
        if (f->size > s->left) return PKG_E_FORMAT;
        s->left -= f->size;
        return PKG_OK;
    }
    if (!text_ok(f->path, sizeof(f->path), false) || !pkg_path_ok(f->path)) return PKG_E_PATH;
    if (same(f->path, PKG_INFO_NAME)) return PKG_E_PATH;
    if (slen(f->path, sizeof(f->path)) > s->path_max) return PKG_E_PATHLEN;
    if (s->sysapp) return scan_sysapp(s, f);
    /* app.deps is the first entry, outside the order of the others, and nowhere else */
    if (s->with_deps && !s->entry) {
        if (!same(f->path, PKG_DEPS_NAME) || !f->size || f->size > PKG_DEPS_BYTES || f->size > s->left) return PKG_E_FORMAT;
        s->left -= f->size;
        s->entry++;
        return PKG_OK;
    }
    if (same(f->path, PKG_DEPS_NAME) || starts(f->path, PKG_DEPS_NAME "/")) return PKG_E_PATH;
    if (s->with_deps && !s->deps_read) return PKG_E_FORMAT;
    s->entry++;
    if (s->library && (same(f->path, PKG_EXEC_NAME) || same(f->path, PKG_ICON_NAME) || same(f->path, PKG_TASKS_NAME)))
        return PKG_E_LIBRARY;                                         /* nothing of a library is started by itself */
    if (s->prev[0]) {
        if (path_order(s->prev, f->path) >= 0) return PKG_E_PATH;     /* not sorted, or twice */
        const char *a = s->prev, *b = f->path;
        while (*a && *a == *b) a++, b++;
        if (!*a && *b == '/') return PKG_E_PATH;                      /* "a" and "a/b" */
    }
    if (f->size > s->left) return PKG_E_FORMAT;                       /* inside the file */
    s->left -= f->size;
    if (same(f->path, PKG_EXEC_NAME)) { s->exec = true; if (f->size < 64) return PKG_E_EXEC; }
    if (same(f->path, PKG_ICON_NAME) && f->size != APPICON_BYTES && f->size != APPICON_V2_BYTES) return PKG_E_ICON;
    if (same(f->path, "libexec")) return PKG_E_HELPER;                /* the folder's name, as a file */
    if (pkg_is_helper(f->path)) {                                     /* directly in the folder */
        if (f->size < 64 || add_helper(s, f->path + sizeof(PKG_HELPER_DIR) - 1)) return PKG_E_HELPER;
    }
    for (size_t i = 0; i < sizeof(s->prev); i++) s->prev[i] = f->path[i];
    return PKG_OK;
}

int pkg_scan_end(const struct pkg_scan *s)
{
    if (s->files || s->left || (s->with_deps && !s->deps_read)) return PKG_E_FORMAT;
    return s->exec || s->library || s->data ? PKG_OK : PKG_E_EXEC;
}

/* The next word of [*at, stop) into out: false at the end of the line or if it does not fit */
static bool word(const char **at, const char *stop, char *out, size_t max)
{
    const char *p = *at;
    size_t n = 0;
    if (p < stop && *p == ' ') p++;
    for (; p < stop && *p != ' ' && *p != '\n'; p++) {
        if (n + 1 >= max) return false;
        out[n++] = *p;
    }
    out[n] = 0;
    *at = p;
    return n > 0;
}

static uint16_t parse_abi(const char *s)
{
    uint32_t v = 0;
    for (; *s; s++) {
        if (*s < '0' || *s > '9') return 0;
        v = v * 10 + (uint32_t)(*s - '0');
        if (v > PKG_ABI_MAX) return 0;
    }
    return (uint16_t)v;
}

/* Lines "library <abi>" (alone) or "depends <id> <abi> [<lowest version>]", each ending in a newline */
int pkg_parse_deps(const char *text, size_t n, struct pkg_deps *out)
{
    const char *p = text, *stop = text + n;
    out->abi = 0;
    out->n = 0;
    if (!n || n > PKG_DEPS_BYTES || text[n - 1] != '\n') return PKG_E_FORMAT;
    while (p < stop) {
        char verb[8], a[PKG_ID_MAX], b[8], c[16];
        if (!word(&p, stop, verb, sizeof(verb)) || !word(&p, stop, a, sizeof(a))) return PKG_E_FORMAT;
        if (same(verb, "library")) {
            if (out->abi || out->n || !(out->abi = parse_abi(a))) return PKG_E_FORMAT;
        } else if (same(verb, "depends")) {
            if (out->abi || out->n == PKG_DEPS_MAX || !pkg_id_ok(a) || !word(&p, stop, b, sizeof(b))) return PKG_E_FORMAT;
            struct pkg_dep *d = &out->on[out->n];
            for (int i = 0; i < out->n; i++) if (same(out->on[i].id, a)) return PKG_E_FORMAT;
            size_t k = 0;
            for (; a[k]; k++) d->id[k] = a[k];
            for (; k < sizeof(d->id); k++) d->id[k] = 0;
            d->min_vcode = 0;
            if (!(d->abi = parse_abi(b))) return PKG_E_FORMAT;
            if (p < stop && *p != '\n' && (!word(&p, stop, c, sizeof(c)) || !(d->min_vcode = pkg_parse_version(c))))
                return PKG_E_FORMAT;
            out->n++;
        } else return PKG_E_FORMAT;
        if (p >= stop || *p++ != '\n') return PKG_E_FORMAT;
    }
    return PKG_OK;
}

int pkg_scan_deps(struct pkg_scan *s, const char *text, size_t n, struct pkg_deps *out)
{
    int r = pkg_parse_deps(text, n, out);
    if (r) return r;
    s->deps_read = true;
    s->library = out->abi != 0;
    return PKG_OK;
}

/* ELF64, little endian, a program, for this machine */
int pkg_check_elf(const uint8_t *e, size_t n, int native_arch, bool pie_ok)
{
    if (n < 20 || e[0] != 0x7f || e[1] != 'E' || e[2] != 'L' || e[3] != 'F' || e[4] != 2 || e[5] != 1) return PKG_E_EXEC;
    unsigned type = e[16] | e[17] << 8, machine = e[18] | e[19] << 8;
    unsigned want = native_arch == PKG_ARCH_AARCH64 ? 183 : native_arch == PKG_ARCH_X86_64 ? 62 : 0;
    if (type != 2 && !(pie_ok && type == 3)) return PKG_E_EXEC;       /* ET_EXEC, or ET_DYN for a helper */
    return machine == want ? PKG_OK : PKG_E_ARCH;
}

/* The next field of a line of app.tasks, ended by `end` */
static bool field(const char **at, const char *stop, char end, char *out, size_t max)
{
    const char *p = *at;
    size_t n = 0;
    for (; p < stop && *p != end; p++) {
        if (n + 1 >= max || *p == ' ' || *p == '\n') return false;
        out[n++] = *p;
    }
    if (p == stop || !n) return false;
    out[n] = 0;
    *at = p + 1;
    return true;
}

int pkg_parse_tasks(const char *text, size_t n, struct pkg_task out[PKG_TASKS_MAX])
{
    const char *p = text, *stop = text + n;
    int count = 0;
    while (p < stop) {
        if (count == PKG_TASKS_MAX) return -1;
        struct pkg_task *t = &out[count];
        char start[24];
        if (!field(&p, stop, ' ', t->name, sizeof(t->name)) || !field(&p, stop, ' ', start, sizeof(start)) ||
            !field(&p, stop, '\n', t->exec, sizeof(t->exec)) || !pkg_path_ok(t->exec) || pkg_is_helper(t->exec)) return -1;
        for (const char *c = t->name; *c; c++)
            if (!((*c >= 'a' && *c <= 'z') || (*c >= '0' && *c <= '9') || *c == '-')) return -1;
        for (int i = 0; i < count; i++) if (same(out[i].name, t->name)) return -1;
        t->period_s = 0;
        if (same(start, "login")) t->start = PKG_TASK_LOGIN;
        else if (same(start, "manual")) t->start = PKG_TASK_MANUAL;
        else if (starts(start, "timer:")) {
            t->start = PKG_TASK_TIMER;
            for (const char *c = start + 6; *c; c++) {
                if (*c < '0' || *c > '9' || t->period_s > PKG_TASK_PERIOD_MAX) return -1;
                t->period_s = t->period_s * 10 + (uint32_t)(*c - '0');
            }
            if (t->period_s < PKG_TASK_PERIOD_MIN || t->period_s > PKG_TASK_PERIOD_MAX) return -1;
        } else return -1;
        count++;
    }
    return count;
}

void pkg_digest_target(const uint8_t digest[32], char out[PKG_TARGET_LEN])
{
    static const char digit[] = "0123456789abcdef";
    for (int i = 0; i < 7; i++) out[i] = "sha256:"[i];
    for (int i = 0; i < 32; i++) {
        out[7 + 2 * i] = digit[digest[i] >> 4];
        out[8 + 2 * i] = digit[digest[i] & 15];
    }
    out[71] = 0;
}

void pkg_target_words(char target[PKG_TARGET_LEN], uint32_t vcode, const char *name)
{
    size_t n = slen(target, PKG_TARGET_LEN);
    char digits[10];
    int k = 0;
    do digits[k++] = (char)('0' + vcode % 10); while ((vcode /= 10) != 0);
    target[n++] = ' ';                          /* at most 71 + 1 + 10 + 1 + 31 bytes: it fits */
    while (k) target[n++] = digits[--k];
    target[n++] = ' ';
    for (size_t i = 0; i < 31 && name[i]; i++) target[n++] = name[i];
    target[n] = 0;
}

void pkg_file_digest(const void *header, const uint8_t sig[PKG_SIG_LEN], uint8_t digest[32])
{
    struct sha256 sha;
    sha256_init(&sha);
    sha256_update(&sha, header, sizeof(struct pkg_header));
    sha256_update(&sha, sig, PKG_SIG_LEN);
    sha256_final(&sha, digest);
}

/* "sha256:<hex> <name>" */
static void named_target(const uint8_t digest[32], const char *name, char out[PKG_FILE_TARGET_LEN])
{
    pkg_digest_target(digest, out);
    size_t n = slen(out, PKG_TARGET_LEN);
    out[n++] = ' ';
    for (size_t i = 0; i + 1 < PKG_ID_MAX && name[i]; i++) out[n++] = name[i];
    out[n] = 0;
}

bool pkg_file_target(pkg_read_fn read, void *ctx, const char *lib, char out[PKG_FILE_TARGET_LEN], uint8_t digest[32])
{
    struct pkg_header h;
    uint8_t sig[PKG_SIG_LEN], both[32];
    struct sha256 sha;
    if (read(ctx, 0, &h, sizeof(h)) || h.magic != PKG_MAGIC || h.flags == PKG_HF_SYSAPP ||
        h.total_size < sizeof(h) + PKG_SIG_LEN || read(ctx, h.total_size - PKG_SIG_LEN, sig, sizeof(sig))) return false;
    h.id[sizeof(h.id) - 1] = 0;
    h.name[sizeof(h.name) - 1] = 0;
    if (!pkg_id_ok(h.id)) return false;
    pkg_file_digest(&h, sig, digest);
    sha256_init(&sha);
    sha256_update(&sha, digest, 32);
    sha256_update(&sha, lib, slen(lib, PKG_ID_MAX));
    sha256_final(&sha, both);
    named_target(both, h.name[0] ? h.name : h.id, out);
    return true;
}

void pkg_remove_target(const struct pkg_info *info, unsigned flags, char out[PKG_FILE_TARGET_LEN])
{
    struct sha256 sha;
    uint8_t d[32], purge = (flags & PKG_F_PURGE) != 0;
    sha256_init(&sha);
    sha256_update(&sha, info->id, slen(info->id, sizeof(info->id)) + 1);
    sha256_update(&sha, info->key, slen(info->key, sizeof(info->key)));
    sha256_update(&sha, &info->vcode, sizeof(info->vcode));
    sha256_update(&sha, &purge, 1);
    sha256_final(&sha, d);
    named_target(d, info->name[0] ? info->name : info->id, out);
}

bool pkg_system_target(pkg_read_fn read, void *ctx, char out[PKG_TARGET_LEN])
{
    struct pkg_header h;
    struct pkg_file f;
    uint8_t piece[256], d[32];
    struct sha256 sha;
    if (read(ctx, 0, &h, sizeof(h)) || h.magic != PKG_MAGIC || h.flags != PKG_HF_SYSAPP) return false;
    uint32_t at = sizeof(h);
    if (read(ctx, at, &f, sizeof(f)) || f.size > PKG_SYSAPP_ELF_MAX) return false;      /* app.elf */
    at += (uint32_t)sizeof(f) + f.size;
    if (read(ctx, at, &f, sizeof(f)) || f.size > PKG_SYSAPP_RECORD_MAX) return false;   /* app.sys */
    at += (uint32_t)sizeof(f);
    if (f.size < PKG_SYSAPP_RECORD_MIN) return false;
    uint32_t version = 0;
    sha256_init(&sha);
    for (uint32_t left = f.size; left;) {
        uint32_t n = left < sizeof(piece) ? left : (uint32_t)sizeof(piece);
        if (read(ctx, at, piece, n)) return false;
        if (left == f.size)                                     /* little endian, as every number of the format */
            for (int i = 0; i < 4; i++) version |= (uint32_t)piece[PKG_SYSAPP_VERSION_AT + i] << (8 * i);
        sha256_update(&sha, piece, n);
        at += n;
        left -= n;
    }
    sha256_final(&sha, d);
    pkg_digest_target(d, out);
    h.id[sizeof(h.id) - 1] = 0;
    const char *name = pkg_system_app_name(h.id);               /* never the name the package gives */
    pkg_target_words(out, version, name ? name : h.id);
    return true;
}

void pkg_revert_target(const char *id, char out[PKG_TARGET_LEN])
{
    struct sha256 sha;
    uint8_t d[32];
    sha256_init(&sha);
    sha256_update(&sha, "revert ", 7);
    sha256_update(&sha, id, slen(id, PKG_ID_MAX));
    sha256_final(&sha, d);
    pkg_digest_target(d, out);
    const char *name = pkg_system_app_name(id);
    pkg_target_words(out, 0, name ? name : id);
}

/* One short line each: they are shown in a window 41 characters wide (format_test.c checks it) */
const char *pkg_strerror(int err)
{
    switch (err) {
    case PKG_OK:          return "ok";
    case PKG_E_IO:        return "read or write error";
    case PKG_E_FORMAT:    return "not a valid package";
    case PKG_E_ARCH:      return "built for another processor";
    case PKG_E_ID:        return "app id not allowed";
    case PKG_E_PATH:      return "unsafe file path in the package";
    case PKG_E_SIGNATURE: return "signature check failed";
    case PKG_E_SYSTEM:    return "the name belongs to the system";
    case PKG_E_DOWNGRADE: return "a newer version is installed";
    case PKG_E_SPACE:     return "not enough free disk space";
    case PKG_E_RUNNING:   return "the app could not be stopped";
    case PKG_E_NOTFOUND:  return "not installed";
    case PKG_E_PERM:      return "only root may install or remove apps";
    case PKG_E_EXEC:      return "app.elf is no program for this system";
    case PKG_E_NOMEM:     return "out of memory";
    case PKG_E_LIMIT:     return "too many installed apps";
    case PKG_E_ICON:      return "the icon is not a valid app icon";
    case PKG_E_SIGNER:    return "not signed by the app's publisher";
    case PKG_E_MANIFEST:  return "its list of permissions is damaged";
    case PKG_E_RESTRICTED: return "it asks for a system-only permission";
    case PKG_E_LOOKALIKE: return "it uses a name of the system";
    case PKG_E_BUSY:      return "another installation is running";
    case PKG_E_HELPER:    return "a helper in libexec is not allowed";
    case PKG_E_PATHLEN:   return "a file path is too long for this app";
    case PKG_E_TASKS:     return "its background tasks are not valid";
    case PKG_E_TASKS_FULL: return "too many background tasks installed";
    case PKG_E_DEPENDENCY: return "a library it needs is not available";
    case PKG_E_NEEDED:    return "an installed app needs this library";
    case PKG_E_LIBRARY:   return "not allowed as a shared library";
    case PKG_E_REPO:      return "the repository may not do this";
    case PKG_E_SOURCE:    return "it was installed from another source";
    case PKG_E_REPO_LIST: return "the repository's list is not accepted";
    case PKG_E_APP_TABLE: return "no room in the permission table";
    case PKG_E_DATA:      return "not a valid language package";
    case PKG_E_HASH:      return "a file is not the one listed";
    }
    return "unknown error";
}
