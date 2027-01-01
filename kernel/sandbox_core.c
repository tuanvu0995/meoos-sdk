/* Permission sandbox, the part without kernel dependencies: permission names, manifest validation, the app
 * table with its grant masks, the file path rule and the grant store format. tests/host/test_sandbox.c runs this
 * file on the build machine. Locking is the caller's job (kernel/sandbox.c). */
#include "sandbox.h"
#include "appid.h"
#include "helper_name.h"
#ifdef C3_USER
#include "c3os.h"       /* built into the C library for apps too (user/user.mk): the permission names */
#else
#include <string.h>
#endif

static const struct sbx_desc descs[SBX_COUNT] = {
    [SBX_FILES_DOCUMENTS] = { "documents", "Documents",        "read and change files in your Documents folder", 1 },
    [SBX_FILES_ALL]       = { "disk",            "All files",        "read and change all your files on this device", 1 },
    [SBX_NETWORK]         = { "network",         "Network",          "connect to the network and the internet", 1 },
    [SBX_CLIPBOARD]       = { "clipboard",       "Clipboard",        "read what you copied in other apps", 1 },
    [SBX_LAUNCH]          = { "launch",          "Open other apps",  "open other apps", 1 },
    [SBX_SETTINGS]        = { "settings",        "System settings",  "change system settings", 1 },
    [SBX_SCREEN]          = { "screen",          "Screen Recording", "record the screen", 1 },
    [SBX_INPUT]           = { "input",           "Input Control",    "see and send keys and pointer events for other apps", 1 },
    [SBX_NET_LISTEN]      = { "net-listen",      "Incoming Connections", "accept connections from the network", 1 },
    [SBX_DEV_INSTALL]     = { "dev-install",     "Install Development Builds", "install apps that are being developed", 1 },
    [SBX_JIT]             = { "jit",             "Generated code (JIT)",     "run code it creates while running", 1 },
    [SBX_WINDOWS]         = { "windows",         "See open windows", "see which windows are open, their apps and where they are", 1 },
    [SBX_WINDOW_THUMBNAILS] = { "window-thumbnails", "See window thumbnails", "see small pictures of the windows that are open", 1 },
    [SBX_NOTIFY]          = { "notifications",   "Notifications",    "show notifications", 1 },
    [SBX_CAMERA]          = { "camera",          "Camera",           "use the camera", 1 },
#ifdef CONFIG_AUDIO     /* sound is built in (AUDIO=1): /dev/dsp checks it (audio/dev_dsp.c) */
    [SBX_MICROPHONE]      = { "microphone",      "Microphone",       "use the microphone", 1 },
#else
    [SBX_MICROPHONE]      = { "microphone",      "Microphone",       "use the microphone", 0 },
#endif
    [SBX_FILES_DOWNLOADS] = { "downloads",       "Downloads",        "read and change files in your Downloads folder", 1 },
    [SBX_FILES_DESKTOP]   = { "desktop",         "Desktop",          "read and change files in your Desktop folder", 1 },
    [SBX_BACKGROUND]      = { "background",      "Background",      "keep running tasks while its windows are closed", 1 },
    [SBX_KEYCHAIN_OTHERS] = { "keychain-others", "Other apps' keys", "ask for passwords that other apps saved in the keychain", 1 },
    [SBX_CONTACTS]        = { "contacts",        "Contacts",         "read your contacts", 1 },
    [SBX_GPU]             = { "gpu",             "Graphics processor", "use the graphics processor for 3D work", 1 },
};

const struct sbx_desc *sbx_describe(int perm)
{
    return perm >= 0 && perm < SBX_COUNT ? &descs[perm] : NULL;
}

int sbx_by_key(const char *key)
{
    for (int i = 0; i < SBX_COUNT; i++) if (!strcmp(descs[i].key, key)) return i;
    return -1;
}

/* ---- manifest ---- */

/* Length of a NUL-terminated string inside a fixed field, or -1 if it is not terminated */
static int field_len(const char *s, size_t max)
{
    for (size_t i = 0; i < max; i++) if (!s[i]) return (int)i;
    return -1;
}

bool sbx_id_ok(const char *id) { return app_id_ok(id); }

/* An identity the kernel made up for something that is not a properly installed app (for example
 * "path:/home/ann/tool" for a loose program): any printable ASCII, but it never names a folder. */
static bool loose_id_ok(const char *id)
{
    int n = id ? field_len(id, 32) : -1;
    if (n < 1) return false;
    for (int i = 0; i < n; i++) if ((unsigned char)id[i] <= 0x20 || (unsigned char)id[i] >= 0x7F) return false;
    return true;
}

/* What a sandboxed app may launch: exactly one program name, nothing else. Spaces around it are ignored;
 * arguments, paths and every other character are refused, so the started program (which may be a system app
 * without restrictions) gets nothing from the caller that it could act on. */
bool sbx_launch_name(const char *line, char *name, size_t max)
{
    if (!line || !name || max < 2) return false;
    while (*line == ' ') line++;
    size_t n = 0;
    while (line[n] && line[n] != ' ') n++;
    for (const char *rest = line + n; *rest; rest++) if (*rest != ' ') return false;
    if (!n || n >= max || n > 31) return false;
    memcpy(name, line, n);
    name[n] = 0;
    return sbx_id_ok(name);
}

/* Settings a sandboxed app may read, and with the "System settings" permission change: how the system looks
 * and sounds, nothing that steers the system (session, privacy, keychain and notification keys are for system
 * apps only). The one table of prefixes. */
bool sbx_setting_key_ok(const char *key)
{
    static const char *const open_prefixes[] = { "ui.", "menubar.", "time.", "input.", "sound." };
    if (!key || field_len(key, 32) < 1) return false;       /* NULL, empty, or longer than a setting key can be */
    for (unsigned i = 0; i < sizeof(open_prefixes) / sizeof(open_prefixes[0]); i++) {
        size_t n = strlen(open_prefixes[i]);
        if (!strncmp(key, open_prefixes[i], n) && key[n]) return true;
    }
    return false;
}

/* Printable text without control characters (UTF-8 bytes pass) */
static bool text_ok(const char *s, size_t max)
{
    int n = field_len(s, max);
    if (n < 1) return false;
    for (int i = 0; i < n; i++) if ((unsigned char)s[i] < 0x20 || s[i] == 0x7F) return false;
    return true;
}

int sbx_manifest_parse(const void *blob, size_t len, struct sbx_manifest *out)
{
    struct sbx_manifest m;
    if (!blob || len < sizeof(m)) return SBX_E_SIZE;
    memcpy(&m, blob, sizeof(m));            /* the blob may be unaligned (a file, a note) */
    if (m.version != SBX_MANIFEST_VERSION) return SBX_E_VERSION;
    if (m.size != sizeof(m) || m.size > len) return SBX_E_SIZE;
    if ((m.request & ~SBX_ALL_BITS) || (m.flags & ~SBX_FLAGS_KNOWN) || m.reserved) return SBX_E_BITS;
    if (out) *out = m;
    return 0;
}

int sbx_note_find(const void *notes, size_t len, struct sbx_manifest *out)
{
    const uint8_t *b = notes;
    size_t pos = 0;
    while (b && pos + 12 <= len) {
        uint32_t h[3];
        memcpy(h, b + pos, sizeof(h));      /* namesz, descsz, type; name and descriptor are padded to 4 bytes */
        if (h[0] > len || h[1] > len) return SBX_E_SIZE;
        size_t name_at = pos + 12;
        size_t desc_at = name_at + ((h[0] + 3) & ~(size_t)3);
        size_t next = desc_at + ((h[1] + 3) & ~(size_t)3);
        if (next > len) return SBX_E_SIZE;
        if (h[2] == SBX_NOTE_TYPE && h[0] == sizeof(SBX_NOTE_OWNER) && !memcmp(b + name_at, SBX_NOTE_OWNER, h[0]))
            return sbx_manifest_parse(b + desc_at, h[1], out);
        pos = next;
    }
    return SBX_E_NONE;
}

/* The manifest of a program file (ELF64, little endian), read through `rd` so that the kernel (a file) and the
 * tests (bytes in memory) run the same code. See the result codes at sbx_elf_manifest() in sandbox.h: only "found"
 * and "well-formed program without a manifest" let an app in; a file that cannot be read, is cut short or is not
 * a program is SBX_E_FILE, never "declares nothing". */
static uint32_t le32(const uint8_t *p) { return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24); }

int sbx_elf_manifest(sbx_read_fn rd, void *ctx, uint8_t *scratch, size_t scratch_len, struct sbx_manifest *out)
{
    uint8_t eh[64], ph[56];
    if (!rd || !scratch || rd(ctx, 0, eh, sizeof(eh)) || memcmp(eh, "\177ELF\2\1", 6)) return SBX_E_FILE;
    uint32_t phoff = le32(eh + 32), phnum = eh[56] | ((uint32_t)eh[57] << 8);
    if (le32(eh + 36) || (eh[54] | (eh[55] << 8)) != sizeof(ph) || phnum > 16) return SBX_E_FILE;
    for (uint32_t i = 0; i < phnum; i++) {
        if (rd(ctx, (uint64_t)phoff + i * sizeof(ph), ph, sizeof(ph))) return SBX_E_FILE;   /* the table is cut short */
        if (le32(ph) != 4) continue;                    /* not PT_NOTE */
        uint32_t size = le32(ph + 32);
        if (le32(ph + 12) || le32(ph + 36) || size > scratch_len) return SBX_E_SIZE;
        if (rd(ctx, le32(ph + 8), scratch, size)) return SBX_E_FILE;                        /* the note is not all there */
        int r = sbx_note_find(scratch, size, out);
        if (r != SBX_E_NONE) return r;                  /* found, or malformed; other notes only: next segment */
    }
    return SBX_E_NONE;
}

/* ---- the jit declaration ---- */

#define APP_EXEC   "app.elf"
#define HELPER_DIR "libexec/"

/* One line of the declaration, without its newline: a program that may be listed */
/* "libexec/<name>" */
static bool jit_libexec_ok(const char *s, size_t n)
{
    size_t dir = sizeof(HELPER_DIR) - 1;
    return n > dir && !memcmp(s, HELPER_DIR, dir) && helper_name_rule(s + dir, n - dir);
}

/* One line of the declaration, without its newline: a program that may be listed. "app.elf" or "libexec/<name>"
 * of the package itself, or "<library id>:libexec/<name>" for a helper of a library it depends on. */
static bool jit_line_ok(const char *s, size_t n)
{
    if (n == sizeof(APP_EXEC) - 1 && !memcmp(s, APP_EXEC, n)) return true;
    const char *colon = NULL;                       /* no memchr: this file is also in the apps' C library */
    for (size_t i = 0; i < n && !colon; i++) if (s[i] == ':') colon = s + i;
    if (!colon) return jit_libexec_ok(s, n);
    size_t il = (size_t)(colon - s);
    char id[32];
    if (il >= sizeof(id)) return false;
    memcpy(id, s, il);
    id[il] = 0;
    return strlen(id) == il && sbx_id_ok(id) && jit_libexec_ok(colon + 1, n - il - 1);
}

/* Walk the whole declaration: false if anything in it is wrong. *found: a line equals `want`, when given. */
static bool jit_scan(const char *text, size_t len, const char *want, bool *found)
{
    if (!text || !len || len > SBX_JIT_BYTES) return false;
    for (size_t at = 0; at < len; ) {
        size_t n = 0;
        while (at + n < len && text[at + n] != '\n') n++;
        if (at + n == len || !jit_line_ok(text + at, n)) return false;      /* the last line ends with a newline too */
        if (want && strlen(want) == n && !memcmp(text + at, want, n)) *found = true;
        at += n + 1;
    }
    return true;
}

bool sbx_jit_declares(const char *text, size_t len) { return jit_scan(text, len, NULL, NULL); }

bool sbx_jit_listed(const char *text, size_t len, const char *id, const char *exe)
{
    size_t root = sizeof(SBX_APP_ROOT) - 1;
    if (!exe || !sbx_id_ok(id) || strncmp(exe, SBX_APP_ROOT "/", root + 1)) return false;
    size_t il = strlen(id);
    const char *rest = exe + root + 1;
    if (strncmp(rest, id, il) || rest[il] != '/') return false;
    bool found = false;
    return jit_scan(text, len, rest + il + 1, &found) && found;
}

bool sbx_package_path(const char *abs, const char *id)
{
    size_t root = sizeof(SBX_APP_ROOT) - 1;
    if (!abs || !sbx_id_ok(id) || strncmp(abs, SBX_APP_ROOT "/", root + 1)) return false;
    size_t il = strlen(id);
    const char *rest = abs + root + 1;
    return !strncmp(rest, id, il) && (rest[il] == 0 || rest[il] == '/');
}

bool sbx_package_of(const char *abs, char *id, size_t max)
{
    size_t root = sizeof(SBX_APP_ROOT) - 1;
    if (!abs || strncmp(abs, SBX_APP_ROOT "/", root + 1)) return false;
    const char *rest = abs + root + 1;
    size_t n = 0;
    while (rest[n] && rest[n] != '/') n++;
    if (!n || n >= max) return false;
    memcpy(id, rest, n);
    id[n] = 0;
    return sbx_id_ok(id);
}

const char *sbx_package_helper(const char *abs, const char *id)
{
    if (!sbx_package_path(abs, id)) return NULL;
    const char *rest = abs + sizeof(SBX_APP_ROOT) + strlen(id);    /* what follows <root>/<id> */
    if (*rest != '/' || strncmp(rest + 1, HELPER_DIR, sizeof(HELPER_DIR) - 1)) return NULL;
    const char *name = rest + 1 + sizeof(HELPER_DIR) - 1;
    return helper_name_rule(name, strlen(name)) ? name : NULL;
}

bool sbx_jit_listed_dep(const char *app_text, size_t app_len, const char *lib_text, size_t lib_len, const char *lib,
                        const char *exe)
{
    const char *name = sbx_package_helper(exe, lib);
    if (!name) return false;
    char line[32 + 1 + sizeof(HELPER_DIR) + 32];
    size_t il = strlen(lib), dl = sizeof(HELPER_DIR) - 1, nl = strlen(name);
    memcpy(line, lib, il);
    line[il] = ':';
    memcpy(line + il + 1, HELPER_DIR, dl);
    memcpy(line + il + 1 + dl, name, nl + 1);
    bool asked = false, offered = false;
    return jit_scan(app_text, app_len, line, &asked) && asked &&
           jit_scan(lib_text, lib_len, line + il + 1, &offered) && offered;
}

/* The queue of first-use questions (the code is at the end of this file; removing an app drops its questions) */
struct pq_entry { uint32_t detail; uint32_t serial, shown, polled; int app, uid, perm; uint8_t shown_set, delivered, answered; int8_t answer; };
struct pq_strike { int app, uid; uint32_t at; uint8_t n, used; };

static struct pq_entry pq[SBX_PQ_MAX];          /* in order: pq[0] is on the screen */
static int pq_n;
static uint32_t pq_serial;
static struct pq_strike pq_strikes[16];
static void pq_drop(int i);
static int pq_find(uint32_t serial);

/* ---- the tables ----
 * apps[]: who exists and what it may ask for. grants[]: what each user decided for an app; a grant belongs to
 * (user id, app slot). An app that is not installed now keeps its slot as long as somebody's decision refers
 * to it. */
enum { A_USED = 1, A_SYSTEM = 2, A_INSTALLED = 4, A_FIRST_PARTY = 8, A_MULTI = 16, A_JIT = 32 };

struct app {
    char     id[32], name[32], cmd[32];    /* cmd holds an id: an installed app is run by it */
    uint32_t request;
    uint8_t  flags;
};

struct grant {
    uint16_t uid;
    uint8_t  app;
    volatile uint8_t used;                  /* set last, cleared first: readers take no lock */
    volatile uint32_t granted, decided;
};

static struct app apps[SBX_MAX_APPS];
static struct grant grants[SBX_MAX_GRANTS];
static sbx_core_change_fn on_change;
static uint16_t dev_users[SBX_DEV_USERS];       /* who has the Developer switch on; 0 = free (root never has it) */
/* Set when the grant store was damaged: a refusal may be lost, so nothing is allowed without being asked until
 * the next boot (only the vendor's jit permission is affected, the one with a default of "allow"). */
static bool defaults_off;

void sbx_core_on_change(sbx_core_change_fn fn) { on_change = fn; }

static struct app *get(int app)
{
    return app >= 0 && app < SBX_MAX_APPS && (apps[app].flags & A_USED) ? &apps[app] : NULL;
}

/* What the app may hold: its manifest, without the restricted permissions unless it is the vendor's. The jit
 * permission comes from the package's declaration alone, never from the manifest. */
static uint32_t may_hold(const struct app *a)
{
    uint32_t r = (a->flags & (A_SYSTEM | A_FIRST_PARTY)) ? a->request : a->request & ~SBX_RESTRICTED;
    r &= ~SBX_BIT(SBX_JIT);
    return (a->flags & A_JIT) ? r | SBX_BIT(SBX_JIT) : r;
}

static struct grant *grant_of(int app, int uid, bool create)
{
    struct grant *spare = NULL;
    for (int i = 0; i < SBX_MAX_GRANTS; i++) {
        struct grant *g = &grants[i];
        if (g->used && g->app == app && g->uid == uid) return g;
        if (!g->used && !spare) spare = g;
    }
    if (!create || !spare) return NULL;
    spare->uid = (uint16_t)uid;
    spare->app = (uint8_t)app;
    spare->granted = spare->decided = 0;
    spare->used = 1;
    return spare;
}

/* How many more reports of a change the listener can take in this run (-1: any number). A change that would
 * need a report when there is no room is not made: the operation stops with SBX_E_AGAIN and the caller, having
 * passed the reports on, calls it again. Every operation here can be repeated: it continues where it stopped. */
static int change_room = -1;

void sbx_core_change_room(int n) { change_room = n; }

/* Change a grant's masks and report it if what is allowed changed. False: no room for the report, nothing done. */
static bool put(struct grant *g, uint32_t granted, uint32_t decided)
{
    uint32_t was = g->granted;
    bool report = on_change && was != granted;
    if (report && change_room == 0) return false;
    if (report && change_room > 0) change_room--;
    g->granted &= granted;                  /* never a moment with more than before and after */
    g->decided = decided;
    g->granted = granted;
    if (!decided) g->used = 0;
    if (report) on_change(apps[g->app].id, g->uid, was, granted);
    return true;
}

/* Cut every user's grants for the app down to `keep` (0 drops them). False: stopped for lack of room. */
static bool trim(int app, uint32_t keep)
{
    for (int i = 0; i < SBX_MAX_GRANTS; i++)
        if (grants[i].used && grants[i].app == app && !put(&grants[i], grants[i].granted & keep, grants[i].decided & keep))
            return false;
    return true;
}

static bool has_grants(int app)
{
    for (int i = 0; i < SBX_MAX_GRANTS; i++) if (grants[i].used && grants[i].app == app) return true;
    return false;
}

void sbx_core_reset(void)
{
    memset(apps, 0, sizeof(apps));
    memset(grants, 0, sizeof(grants));
    memset(dev_users, 0, sizeof(dev_users));
    defaults_off = false;
}

int sbx_core_find(const char *id)
{
    for (int i = 0; i < SBX_MAX_APPS; i++)
        if ((apps[i].flags & A_USED) && !strcmp(apps[i].id, id)) return i;
    return -1;
}

int sbx_core_find_cmd(const char *cmd)
{
    for (int i = 0; i < SBX_MAX_APPS; i++)
        if ((apps[i].flags & (A_USED | A_INSTALLED)) == (A_USED | A_INSTALLED) && !strcmp(apps[i].cmd, cmd)) return i;
    return -1;
}

static int free_slot(void)
{
    for (int i = 0; i < SBX_MAX_APPS; i++) if (!(apps[i].flags & A_USED)) return i;
    /* full: a saved record of an app that is not installed makes room */
    for (int i = 0; i < SBX_MAX_APPS; i++) if (!(apps[i].flags & A_INSTALLED)) return trim(i, 0) ? i : -2;
    return -1;
}

static void copy_field(char *dst, size_t max, const char *src)
{
    size_t n = strlen(src);
    if (n >= max) n = max - 1;
    memcpy(dst, src, n);
    dst[n] = 0;
}

int sbx_core_register(const char *id, const char *name, const char *cmd, const struct sbx_manifest *m, bool from_system_image)
{
    static const struct sbx_manifest nothing = { SBX_MANIFEST_VERSION, sizeof(struct sbx_manifest), 0, 0, 0 };
    if (!m) m = &nothing;
    int r = sbx_manifest_parse(m, sizeof(*m), NULL);
    if (r) return r;
    if (!loose_id_ok(id)) return SBX_E_ID;
    if (!name || !*name) name = id;
    if (!cmd || !*cmd) cmd = id;
    if (!text_ok(name, 32) || !text_ok(cmd, 32)) return SBX_E_NAME;
    int i = sbx_core_find(id);
    if (i >= 0 && (apps[i].flags & A_INSTALLED)) {
        /* The name is taken. An app from outside the system image can never take over the identity (and with
         * it the rights) of a system app; a second copy of anything else is refused too. */
        return SBX_E_ID;
    }
    if (i < 0 && (i = free_slot()) < 0) return i == -2 ? SBX_E_AGAIN : SBX_E_FULL;
    /* a saved record keeps its slot, and with it the users' grants: never more than the manifest asks for,
     * and nothing restricted (a new registration is third party until the installer vouches for it) */
    if (!trim(i, from_system_image ? 0 : (m->request & ~SBX_RESTRICTED) | SBX_BIT(SBX_JIT))) return SBX_E_AGAIN;
    struct app *a = &apps[i];
    memset(a, 0, sizeof(*a));
    copy_field(a->id, sizeof(a->id), id);
    copy_field(a->name, sizeof(a->name), name);
    copy_field(a->cmd, sizeof(a->cmd), cmd);
    a->request = m->request;
    a->flags = (uint8_t)(A_USED | A_INSTALLED | (from_system_image ? A_SYSTEM : 0) |
                         (m->flags & SBX_FLAG_MULTI_INSTANCE ? A_MULTI : 0));
    return i;
}

int sbx_core_refresh(int app, const struct sbx_manifest *m)
{
    static const struct sbx_manifest nothing = { SBX_MANIFEST_VERSION, sizeof(struct sbx_manifest), 0, 0, 0 };
    struct app *a = get(app);
    if (!a || !(a->flags & A_INSTALLED)) return -1;
    if (!m || sbx_manifest_parse(m, sizeof(*m), NULL)) m = &nothing;
    if (!(a->flags & A_SYSTEM) &&                           /* first: never a grant outside the manifest */
        !trim(app, ((a->flags & A_FIRST_PARTY) ? m->request : m->request & ~SBX_RESTRICTED) | SBX_BIT(SBX_JIT)))
        return SBX_E_AGAIN;
    a->request = m->request;
    a->flags = (uint8_t)((a->flags & ~A_MULTI) | (m->flags & SBX_FLAG_MULTI_INSTANCE ? A_MULTI : 0));
    return 0;
}

bool sbx_core_multi_instance(int app)
{
    const struct app *a = get(app);
    return a && (a->flags & A_MULTI);
}

int sbx_core_forget(const char *id)
{
    int i = sbx_core_find(id);
    if (i < 0 || (apps[i].flags & A_SYSTEM)) return -1;
    if (!trim(i, 0)) return SBX_E_AGAIN;    /* every user's grants */
    memset(&apps[i], 0, sizeof(apps[i]));
    for (int k = 0; k < pq_n; ) if (pq[k].app == i) pq_drop(k); else k++;   /* and its questions */
    return 0;
}

int sbx_core_count(void)
{
    int n = 0;
    for (int i = 0; i < SBX_MAX_APPS; i++) if (apps[i].flags & A_USED) n = i + 1;
    return n;
}

int sbx_core_room(void)
{
    int n = 0;
    for (int i = 0; i < SBX_MAX_APPS; i++) n += !(apps[i].flags & A_INSTALLED);
    return n;
}

int sbx_core_info(int app, int uid, struct sbx_app_info *out)
{
    const struct app *a = get(app);
    if (!a) return -1;
    const struct grant *g = grant_of(app, uid, false);
    memset(out, 0, sizeof(*out));
    memcpy(out->id, a->id, sizeof(out->id));
    memcpy(out->name, a->name, sizeof(out->name));
    memcpy(out->cmd, a->cmd, sizeof(out->cmd));
    out->request = may_hold(a);
    out->origin = (uint8_t)sbx_core_origin(app);
    out->granted = g ? g->granted : 0;
    out->decided = g ? g->decided : 0;
    /* allowed by default, without a record: show it as allowed */
    for (int p = 0; p < SBX_COUNT && !(a->flags & A_SYSTEM); p++)
        if (sbx_core_check(app, uid, p) == SBX_ALLOW) out->granted |= SBX_BIT(p);
    out->system = (a->flags & A_SYSTEM) != 0;
    out->installed = (a->flags & A_INSTALLED) != 0;
    return 0;
}

bool sbx_core_is(int app, const char *id)
{
    const struct app *a = get(app);
    return a && !strcmp(a->id, id);
}

bool sbx_core_installed(int app)
{
    const struct app *a = get(app);
    return a && (a->flags & A_INSTALLED);
}

int sbx_core_jit(int app, bool declared)
{
    struct app *a = get(app);
    if (!a || (a->flags & A_SYSTEM) || !(a->flags & A_INSTALLED)) return 0;
    if (declared) { a->flags |= A_JIT; return 0; }
    a->flags &= (uint8_t)~A_JIT;
    return trim(app, ~SBX_BIT(SBX_JIT)) ? 0 : SBX_E_AGAIN;      /* no longer declared: the answers go */
}

int sbx_core_trust(int app, bool first_party)
{
    struct app *a = get(app);
    if (!a || (a->flags & A_SYSTEM) || !(a->flags & A_INSTALLED)) return 0;
    if (first_party) { a->flags |= A_FIRST_PARTY; return 0; }
    a->flags &= (uint8_t)~A_FIRST_PARTY;
    return trim(app, may_hold(a)) ? 0 : SBX_E_AGAIN;       /* no longer the vendor's: restricted grants go */
}

int sbx_core_origin(int app)
{
    const struct app *a = get(app);
    if (a && (a->flags & A_SYSTEM)) return APP_ORIGIN_SYSTEM;      /* a slot only: -1 is "not found", never the system */
    return a && (a->flags & A_INSTALLED) && (a->flags & A_FIRST_PARTY) ? APP_ORIGIN_FIRST_PARTY : APP_ORIGIN_THIRD_PARTY;
}

int sbx_core_retire(int app)
{
    struct app *a = get(app);
    if (!a || (a->flags & A_SYSTEM)) return -1;
    if (!has_grants(app)) memset(a, 0, sizeof(*a));
    else a->flags &= (uint8_t)~(A_INSTALLED | A_FIRST_PARTY | A_JIT);
    return 0;
}

bool sbx_core_sandboxed(int app)
{
    const struct app *a = get(app);
    return a && !(a->flags & A_SYSTEM);
}

int sbx_core_check(int app, int uid, int perm)
{
    if (app == SBX_APP_SYSTEM) return SBX_ALLOW;
    const struct app *a = get(app);
    if (!a || perm < 0 || perm >= SBX_COUNT) return SBX_DENY;
    if (a->flags & A_SYSTEM) return SBX_ALLOW;
    uint32_t bit = SBX_BIT(perm);
    if (!(may_hold(a) & bit)) return SBX_DENY;
    const struct grant *g = grant_of(app, uid, false);
    if (g && (g->granted & bit)) return SBX_ALLOW;
    if (g && (g->decided & bit)) return SBX_DENY;
    bool vendor_jit = perm == SBX_JIT && (a->flags & A_FIRST_PARTY) && (a->flags & A_INSTALLED);
    bool dev_net = perm == SBX_NETWORK && !strcmp(a->id, SBX_DEV_ID);   /* a build fetches its sources */
    bool by_default = vendor_jit || dev_net || (bit & SBX_GRANTED_BY_DECLARING);
    return by_default && !defaults_off ? SBX_ALLOW : SBX_ASK;
}

int sbx_core_set(int app, int uid, int perm, bool allow)
{
    struct app *a = get(app);
    if (!a || uid < 0 || uid > 0xFFFF || perm < 0 || perm >= SBX_COUNT || (a->flags & A_SYSTEM)) return -1;
    uint32_t bit = SBX_BIT(perm);
    if (!(may_hold(a) & bit)) return -1;    /* only what the manifest declares, and nothing restricted for third parties */
    struct grant *g = grant_of(app, uid, true);
    if (!g) return -1;                      /* no room: stays undecided, which denies */
    return put(g, allow ? g->granted | bit : g->granted & ~bit, g->decided | bit) ? 0 : SBX_E_AGAIN;
}

int sbx_core_unset(int app, int uid, int perm)
{
    struct app *a = get(app);
    if (!a || perm < 0 || perm >= SBX_COUNT || (a->flags & A_SYSTEM)) return -1;
    struct grant *g = grant_of(app, uid, false);
    return !g || put(g, g->granted & ~SBX_BIT(perm), g->decided & ~SBX_BIT(perm)) ? 0 : SBX_E_AGAIN;
}

bool sbx_core_developer(int uid)
{
    for (int i = 0; uid > 0 && i < SBX_DEV_USERS; i++) if (dev_users[i] == uid) return true;
    return false;
}

int sbx_core_set_developer(int uid, bool on)
{
    if (uid <= 0 || uid > 0xFFFF) return -1;
    if (on == sbx_core_developer(uid)) return 0;
    for (int i = 0; i < SBX_DEV_USERS; i++)
        if (dev_users[i] == (on ? 0 : uid)) { dev_users[i] = (uint16_t)(on ? uid : 0); return 0; }
    return -1;                              /* no room: stays off */
}

int sbx_core_clear_user(int uid)
{
    sbx_core_set_developer(uid, false);
    for (int i = 0; i < SBX_MAX_GRANTS; i++)
        if (grants[i].used && grants[i].uid == uid && !put(&grants[i], 0, 0)) return SBX_E_AGAIN;
    return 0;
}

int sbx_core_clear(int app, int uid)
{
    struct app *a = get(app);
    if (!a || (a->flags & A_SYSTEM)) return -1;
    struct grant *g = grant_of(app, uid, false);
    return !g || put(g, 0, 0) ? 0 : SBX_E_AGAIN;
}

/* ---- files ---- */

/* Is abs the directory dir or something below it? */
static bool under(const char *abs, const char *dir)
{
    if (!dir) return false;
    size_t n = strlen(dir);
    if (n <= 1) return false;               /* "/" or nothing is never "a folder of its own" */
    return !strncmp(abs, dir, n) && (abs[n] == 0 || abs[n] == '/');
}

int sbx_user_dir(const char *home, int which, const char *id, char *out, size_t max)
{
    static const char *const names[] = { [SBX_DIR_OWN] = SBX_APPDATA_NAME, [SBX_DIR_DOCUMENTS] = "Documents",
                                         [SBX_DIR_DOWNLOADS] = "Downloads", [SBX_DIR_DESKTOP] = "Desktop",
                                         [SBX_DIR_DEVELOPER] = "Developer" };
    if (!home || home[0] != '/' || !home[1] || which < 0 || which > SBX_DIR_DEVELOPER) return -1;    /* "/" is nobody's home */
    if (which == SBX_DIR_OWN && !sbx_id_ok(id)) return -1;         /* only a well-formed id names a folder */
    size_t hl = strlen(home), nl = strlen(names[which]), il = which == SBX_DIR_OWN ? strlen(id) + 1 : 0;
    while (hl > 1 && home[hl - 1] == '/') hl--;
    if (hl + 1 + nl + il + 1 > max) return -1;
    memcpy(out, home, hl);
    out[hl] = '/';
    memcpy(out + hl + 1, names[which], nl);
    size_t n = hl + 1 + nl;
    if (il) { out[n] = '/'; memcpy(out + n + 1, id, il - 1); n += il; }
    out[n] = 0;
    return (int)n;
}

/* Retired app data: <home>/.appdata/.retired-<id>-<n>. An app id has no dot, so such a name is never an app's
 * own folder. Is `name` (one folder name) the retired data of exactly this id? The suffix must be all digits,
 * so the id "a" does not match the folder of "a-1". */
bool sbx_retired_name(const char *name, const char *id)
{
    size_t pl = strlen(SBX_RETIRED_PREFIX), il = id ? strlen(id) : 0;
    if (!name || !il || strncmp(name, SBX_RETIRED_PREFIX, pl) || strncmp(name + pl, id, il) || name[pl + il] != '-') return false;
    const char *d = name + pl + il + 1;
    if (!*d) return false;
    for (; *d; d++) if (*d < '0' || *d > '9') return false;
    return true;
}

/* The path of the n-th retired folder of an app in a home. Length, or -1 (no home, bad id, too long). */
int sbx_retired_dir(const char *home, const char *id, unsigned n, char *out, size_t max)
{
    char num[12];
    int digits = 0;
    if (!home || home[0] != '/' || !home[1] || !sbx_id_ok(id)) return -1;
    do { num[digits++] = (char)('0' + n % 10); n /= 10; } while (n);
    size_t hl = strlen(home), al = strlen(SBX_APPDATA_NAME), pl = strlen(SBX_RETIRED_PREFIX), il = strlen(id);
    while (hl > 1 && home[hl - 1] == '/') hl--;
    size_t need = hl + 1 + al + 1 + pl + il + 1 + (size_t)digits;
    if (need + 1 > max) return -1;
    char *o = out;
    memcpy(o, home, hl); o += hl;
    *o++ = '/';
    memcpy(o, SBX_APPDATA_NAME, al); o += al;
    *o++ = '/';
    memcpy(o, SBX_RETIRED_PREFIX, pl); o += pl;
    memcpy(o, id, il); o += il;
    *o++ = '-';
    while (digits) *o++ = num[--digits];
    *o = 0;
    return (int)need;
}

/* Is abs root/name or something below it? */
static bool below(const char *abs, const char *root, const char *name)
{
    size_t rl = strlen(root), nl = strlen(name);
    return !strncmp(abs, root, rl) && abs[rl] == '/' && !strncmp(abs + rl + 1, name, nl) &&
           (abs[rl + 1 + nl] == 0 || abs[rl + 1 + nl] == '/');
}

/* Does abs have a path component that is `name` (exact), or that starts with `name` (prefix)? */
static bool has_component(const char *abs, const char *name, bool prefix)
{
    size_t n = strlen(name);
    for (const char *c = abs; (c = strchr(c, '/')) != NULL; ) {
        c++;
        if (!strncmp(c, name, n) && (prefix || c[n] == 0 || c[n] == '/')) return true;
    }
    return false;
}

/* Is abs <home>/.<something> or below it? */
static bool home_hidden(const char *abs, const char *home)
{
    if (!home || !under(abs, home)) return false;
    size_t n = strlen(home);
    while (abs[n] == '/') n++;
    return abs[n] == '.';
}

bool sbx_system_path(const char *abs)
{
    /* Libraries and the C library's own files; then what libraries read that tells nothing about the system or its
     * users: the CA certificates (public by design), fonts and their configuration, GLib's settings schemas and
     * the keyboard layouts. */
    static const char *const trees[] = { "/lib", "/lib64", "/usr/lib", "/usr/share/zoneinfo", "/usr/share/locale", "/etc/ld.so.conf.d",
                                         "/etc/ssl/certs", "/etc/fonts", "/usr/share/fonts", "/usr/share/fontconfig",
                                         "/usr/share/glib-2.0/schemas", "/usr/share/X11/xkb", SBX_CODEC_LIBS };
    static const char *const files[] = { "/etc/ld.so.cache", "/etc/ld.so.conf", "/etc/localtime" };
    if (!abs) return false;
    for (unsigned i = 0; i < sizeof(trees) / sizeof(trees[0]); i++) if (under(abs, trees[i])) return true;
    for (unsigned i = 0; i < sizeof(files) / sizeof(files[0]); i++) if (!strcmp(abs, files[i])) return true;
    return false;
}

bool sbx_core_gpu_file(int app, int uid, const char *abs)
{
    return abs && under(abs, "/usr/share/vulkan/icd.d") && sbx_core_check(app, uid, SBX_GPU) == SBX_ALLOW;
}

bool sbx_core_net_file(int app, int uid, const char *abs)
{
    /* Undecided is enough: the C library reads the file before its first packet, which is where the question is
     * asked; a no keeps it closed. */
    return abs && !strcmp(abs, "/etc/resolv.conf") && sbx_core_check(app, uid, SBX_NETWORK) != SBX_DENY;
}

/* Is abs inside the folder dir, not the folder itself? */
static bool inside(const char *abs, const char *dir) { return under(abs, dir) && abs[strlen(dir)] == '/'; }

bool sbx_core_link_ok(const char *from, const char *to, const char *own)
{
    return from && to && inside(from, own) && inside(to, own);
}

bool sbx_core_move_ok(const char *from, const char *to, const char *own, bool dir, unsigned nlink)
{
    if (!from || !to || !own) return false;
    if (!strcmp(from, own) || !strcmp(to, own)) return false;       /* the folder is neither moved nor replaced */
    if (inside(from, own)) return inside(to, own) || (!dir && nlink <= 1);
    return !inside(to, own);
}

bool sbx_system_trusted(const char *abs, sbx_look_fn look, void *ctx)
{
    char part[256];                         /* longer than any path of the system (128 bytes) */
    size_t len = abs ? strlen(abs) : 0;
    if (!len || abs[0] != '/' || len >= sizeof(part)) return false;
    /* "/usr", "/usr/lib", ... and the whole path: a folder somebody else may write could be given new content */
    for (size_t i = 1; i <= len; i++) {
        if (abs[i] != '/' && abs[i] != 0) continue;
        memcpy(part, abs, i);
        part[i] = 0;
        unsigned uid = 0, mode = 0;
        int r = look(ctx, part, &uid, &mode);
        if (r == 1) return true;                            /* nothing there: the file system says so to the caller */
        if (r || uid != 0 || (mode & 022)) return false;
    }
    return true;
}

const char *sbx_codec_folder(const char *exe)
{
    /* One line per reader; nothing else in SBX_CODEC_ROOT is open to it */
    static const struct { const char *exe, *folder; } readers[] = {
        { "/system/apps/video-decoder", SBX_CODEC_LIBS },
    };
    for (unsigned i = 0; exe && i < sizeof(readers) / sizeof(readers[0]); i++)
        if (!strcmp(exe, readers[i].exe)) return readers[i].folder;
    return NULL;
}

bool sbx_codec_path(const char *exe, const char *abs)
{
    return abs && under(abs, sbx_codec_folder(exe));            /* under() takes no folder as "nothing" */
}

/* What no grant opens, not even for reading. It takes no lock and asks nothing, so the walk of a path may ask it
 * about the place of a link while it holds the file system. */
bool sbx_core_closed(const char *id, const char *abs, const char *home)
{
    char dir[192];
    /* The grant store decides what the sandbox allows: no grant opens it. */
    size_t sl = strlen(SBX_STORE_PATH);
    if (!strncmp(abs, SBX_STORE_PATH, sl) && (abs[sl] == 0 || abs[sl] == '.')) return true;
    if (under(abs, SBX_VAULT_PATH)) return true;    /* secrets leave the vault only through the keychain app */
    /* codecs from outside the system: only their libraries are anybody's to read */
    if (under(abs, SBX_CODEC_ROOT) && !under(abs, SBX_CODEC_LIBS)) return true;
    /* The Trash of any user, on any volume (<home>/.trash, <mount>/.Trash-<uid>): what was thrown away is not
     * for apps to read, list or bring back. Trashing is a system call of its own, not a path an app writes. */
    if (has_component(abs, SBX_TRASH_NAME, false) || has_component(abs, SBX_TRASH_VOLUME_PREFIX, true)) return true;
    if (sbx_user_dir(home, SBX_DIR_OWN, id, dir, sizeof(dir)) > 0 && under(abs, dir)) return false;
    /* Every other app data folder, of another app or of another user: never, whatever was granted. */
    for (const char *c = abs; (c = strstr(c, "/" SBX_APPDATA_NAME)) != NULL; c++) {
        char end = c[1 + sizeof(SBX_APPDATA_NAME) - 1];
        if (end == 0 || end == '/') return true;
    }
    /* /etc holds the accounts, password hashes, host keys, the settings and the start-up scripts: closed for
     * reading too, whatever was granted, except two files that tell nothing. */
    if (under(abs, "/etc") && strcmp(abs, "/etc/timezone") && strcmp(abs, "/etc/hostname")) return true;
    /* Hidden entries at the top of the home folder (.ssh with authorized_keys, .apps with development builds,
     * shell start-up files) steer the system or other programs: closed, whatever was granted. */
    return home_hidden(abs, home);
}

static bool above(const char *abs, const char *dir)
{
    if (!abs[1]) return dir[1] != 0;            /* "/" */
    return inside(dir, abs);
}

bool sbx_core_ancestor(int app, const char *abs, const char *home)
{
    char dir[192];
    const struct app *a = get(app);
    if (!a || !abs || abs[0] != '/' || !sbx_id_ok(a->id)) return false;
    if (sbx_user_dir(home, SBX_DIR_OWN, a->id, dir, sizeof(dir)) > 0 && above(abs, dir)) return true;
    return above(abs, SBX_APP_ROOT) || !strcmp(abs, SBX_APP_ROOT);     /* above SBX_APP_ROOT/<id> */
}

bool sbx_core_drop_closed(const char *id, const char *abs, const char *home)
{
    /* What no grant opens, and what a drop must not add to the app's reach although other rules let it read
     * some of it: any of /etc, the programs and their data, and the virtual files that describe processes and
     * devices. */
    return sbx_core_closed(id, abs, home) || under(abs, "/etc") || under(abs, SBX_APP_ROOT) || under(abs, "/proc") ||
           under(abs, "/dev");
}

/* The developer's folder, <home>/Developer: is abs it or inside it? */
static bool in_developer(const char *abs, const char *home)
{
    char dir[192];
    return sbx_user_dir(home, SBX_DIR_DEVELOPER, NULL, dir, sizeof(dir)) > 0 && under(abs, dir);
}

/* The user's git settings, which git and cargo read at every start and fail without an answer about. These files
 * only: .git-credentials and .config/git/credentials hold passwords and stay closed. */
static bool git_settings(const char *abs, const char *home)
{
    static const char *const files[] = { ".gitconfig", ".config/git/config", ".config/git/ignore", ".config/git/attributes" };
    if (!inside(abs, home)) return false;
    const char *rest = abs + strlen(home) + 1;
    for (unsigned i = 0; i < sizeof(files) / sizeof(files[0]); i++) if (!strcmp(rest, files[i])) return true;
    return false;
}

/* The policy an administrator sets for Claude Code. It asks for it at every start and does not go on without an
 * answer, so what is not there has to read as not there. */
static bool tool_policy(const char *abs)
{
    return !strcmp(abs, "/etc/claude-code") || inside(abs, "/etc/claude-code");
}

/* The user's or root's file, or none yet: what another user put there is not used */
static bool own_or_new(const char *abs, int uid, sbx_look_fn look, void *ctx)
{
    unsigned owner = 0, mode = 0;
    int r = look(ctx, abs, &owner, &mode);
    return r == 1 || (!r && (owner == 0 || owner == (unsigned)uid));
}

int sbx_core_dev_path(const char *abs, int uid, const char *home, bool write, sbx_look_fn look, void *ctx)
{
    static const char *const trees[] = { "/usr", "/opt", "/lib" };
    if (!abs || abs[0] != '/' || !home || !*home) return SBX_PATH_NEVER;
    /* What it reads of the system, the few files of /etc among it that sbx_core_closed() would refuse */
    bool system = sbx_system_path(abs) || !strcmp(abs, "/etc/resolv.conf") || !strcmp(abs, "/etc/gitconfig") ||
                  tool_policy(abs);
    for (unsigned i = 0; !system && i < sizeof(trees) / sizeof(trees[0]); i++) system = under(abs, trees[i]);
    if (system) return !write && sbx_system_trusted(abs, look, ctx) ? SBX_PATH_OK : SBX_PATH_NEVER;
    if (git_settings(abs, home)) return !write && own_or_new(abs, uid, look, ctx) ? SBX_PATH_OK : SBX_PATH_NEVER;
    if (sbx_core_closed(SBX_DEV_ID, abs, home)) return SBX_PATH_NEVER;
    if (in_developer(abs, home)) return own_or_new(abs, uid, look, ctx) ? SBX_PATH_OK : SBX_PATH_NEVER;
    if (under(abs, "/dev")) return SBX_PATH_OK;         /* a device with a permission of its own asks for that */
    return !write && under(abs, "/proc") ? SBX_PATH_OK : SBX_PATH_NEVER;    /* it lists its own kind only */
}

bool sbx_core_dev_ancestor(const char *abs, const char *home)
{
    char dir[192];
    return abs && abs[0] == '/' && sbx_user_dir(home, SBX_DIR_DEVELOPER, NULL, dir, sizeof(dir)) > 0 && above(abs, dir);
}

/* The contacts, one vCard file each, in the data folder of the system app: that folder and the files directly in
 * it are all the "contacts" permission opens, for reading. Nothing else opens them, "All files" included. */
static bool contacts_path(const char *abs, const char *home)
{
    char dir[192];
    if (sbx_user_dir(home, SBX_DIR_OWN, "contacts", dir, sizeof(dir)) <= 0 || !under(abs, dir)) return false;
    const char *rest = abs + strlen(dir);
    return !rest[0] || (rest[1] && !strchr(rest + 1, '/'));
}

int sbx_core_path(int app, int uid, const char *abs, const char *home, bool write)
{
    static const struct { uint8_t dir, perm; } folders[] = {
        { SBX_DIR_DOCUMENTS, SBX_FILES_DOCUMENTS }, { SBX_DIR_DOWNLOADS, SBX_FILES_DOWNLOADS }, { SBX_DIR_DESKTOP, SBX_FILES_DESKTOP },
    };
    char dir[192];
    if (app == SBX_APP_SYSTEM) return SBX_PATH_OK;
    const struct app *a = get(app);
    if (!a || !abs || abs[0] != '/') return SBX_PATH_NEVER;
    if (a->flags & A_SYSTEM) return SBX_PATH_OK;

    if (contacts_path(abs, home)) {
        if (write || !(may_hold(a) & SBX_BIT(SBX_CONTACTS))) return SBX_PATH_NEVER;
        const struct grant *c = grant_of(app, uid, false);
        return c && (c->granted & SBX_BIT(SBX_CONTACTS)) ? SBX_PATH_OK : SBX_CONTACTS;
    }
    if (sbx_core_closed(a->id, abs, home)) return SBX_PATH_NEVER;
    /* Programs are identities: an app that could change one (its own included) would take over its grants. */
    if (write && under(abs, SBX_APP_ROOT)) return SBX_PATH_NEVER;
    /* What the developer's tools build and run is changed by them and by the user only, whatever an app was
     * granted: not the folder, nothing in it, and not the folders above it, which would move it. */
    if (write && (in_developer(abs, home) || (home && (!strcmp(abs, home) || above(abs, home))))) return SBX_PATH_NEVER;

    /* Its data folder (of this user): always. Its program folder: read only. */
    if (sbx_user_dir(home, SBX_DIR_OWN, a->id, dir, sizeof(dir)) > 0 && under(abs, dir)) return SBX_PATH_OK;
    if (!write && sbx_id_ok(a->id) && below(abs, SBX_APP_ROOT, a->id)) return SBX_PATH_OK;

    /* Virtual, read-only system information, the system image and the harmless devices (null, zero, random) */
    if (under(abs, "/dev")) return SBX_PATH_OK;
    if (!write && (under(abs, "/proc") || under(abs, "/bin") || under(abs, "/system"))) return SBX_PATH_OK;

    if (write && under(abs, "/etc")) return SBX_PATH_NEVER;
    /* Writing, whatever was granted: only in the home folder of the app's own user and on other volumes.
     * Nothing under /etc, /system, /data or any other system folder is ever writable by a sandboxed app. */
    if (write && !under(abs, home) && !under(abs, "/mnt") && !under(abs, "/media")) return SBX_PATH_NEVER;

    const struct grant *g = grant_of(app, uid, false);
    uint32_t granted = g ? g->granted : 0;
    if (granted & SBX_BIT(SBX_FILES_ALL)) return SBX_PATH_OK;
    for (unsigned i = 0; i < sizeof(folders) / sizeof(folders[0]); i++) {
        if (sbx_user_dir(home, folders[i].dir, NULL, dir, sizeof(dir)) < 0 || !under(abs, dir)) continue;
        if (granted & SBX_BIT(folders[i].perm)) return SBX_PATH_OK;
        /* ask for the folder permission if the app declared it, for the whole disk otherwise */
        if (may_hold(a) & SBX_BIT(folders[i].perm)) return folders[i].perm;
    }
    return SBX_FILES_ALL;
}

/* ---- grant store ----
 * header (16 bytes): "C3PG", version u16 = 2, record count u16, record size u16 = 48, 0 u16, crc32 u32
 * record (48 bytes): id[32], granted u32, decided u32, uid u16, 6 reserved bytes (0)
 * Little endian. One record per (user, app) with a decision. The CRC covers the first 12 header bytes and all
 * records. A file that fails any check is ignored as a whole: every app is then "not decided", which denies
 * until the user answers again. Version 1 (grants per app, for all users) is not converted: nobody can say
 * which user gave those answers, so such a file is ignored like a damaged one. */
#define STORE_MAGIC "C3PG"
#define STORE_VERSION 2
#define HDR 16
#define REC 48

uint32_t sbx_crc32(const uint8_t *p, size_t n)
{
    uint32_t c = 0xFFFFFFFFu;
    while (n--) {
        c ^= *p++;
        for (int k = 0; k < 8; k++) c = (c >> 1) ^ (0xEDB88320u & (0u - (c & 1)));
    }
    return ~c;
}

static void put16(uint8_t *p, uint32_t v) { p[0] = (uint8_t)v; p[1] = (uint8_t)(v >> 8); }
static void put32(uint8_t *p, uint32_t v) { put16(p, v); put16(p + 2, v >> 16); }
static uint32_t get16(const uint8_t *p) { return (uint32_t)p[0] | ((uint32_t)p[1] << 8); }
static uint32_t get32(const uint8_t *p) { return get16(p) | (get16(p + 2) << 16); }

static uint32_t store_crc(const uint8_t *buf, size_t len)
{
    uint8_t head[12];
    memcpy(head, buf, sizeof(head));
    uint32_t c = sbx_crc32(head, sizeof(head));
    /* chain: the CRC of the records, seeded by mixing in the header CRC */
    return c ^ sbx_crc32(buf + HDR, len - HDR) ^ (uint32_t)len;
}

/* The records to save, copied out as they are: quick, for the caller's table section */
size_t sbx_core_snapshot(struct sbx_store_rec *out, size_t max)
{
    size_t n = 0;
    for (int i = 0; i < SBX_MAX_GRANTS && n < max; i++) {
        const struct grant *g = &grants[i];
        const struct app *a = g->used ? get(g->app) : NULL;
        if (!a || (a->flags & A_SYSTEM) || !g->decided) continue;
        memcpy(out[n].id, a->id, sizeof(out[n].id));
        out[n].granted = g->granted;
        out[n].decided = g->decided;
        out[n].uid = g->uid;
        n++;
    }
    for (int i = 0; i < SBX_DEV_USERS && n < max; i++) {
        if (!dev_users[i]) continue;
        memset(out[n].id, 0, sizeof(out[n].id));
        memcpy(out[n].id, SBX_DEV_SWITCH_ID, sizeof(SBX_DEV_SWITCH_ID));
        out[n].granted = out[n].decided = 1;
        out[n].uid = dev_users[i];
        n++;
    }
    return n;
}

/* The store image for those records (bytes written, 0 if it does not fit): the slow part, no tables involved */
size_t sbx_core_format(const struct sbx_store_rec *recs, size_t count, uint8_t *buf, size_t max)
{
    size_t n = HDR;
    if (max < HDR + count * REC) return 0;
    for (size_t k = 0; k < count; k++) {
        uint8_t *r = buf + n;
        memset(r, 0, REC);
        memcpy(r, recs[k].id, strlen(recs[k].id));
        put32(r + 32, recs[k].granted);
        put32(r + 36, recs[k].decided);
        put16(r + 40, recs[k].uid);
        n += REC;
    }
    memcpy(buf, STORE_MAGIC, 4);
    put16(buf + 4, STORE_VERSION);
    put16(buf + 6, (uint32_t)count);
    put16(buf + 8, REC);
    put16(buf + 10, 0);
    put32(buf + 12, store_crc(buf, n));
    return n;
}

/* Both steps in one, for callers that need no table section (tests, tools) */
size_t sbx_core_save(uint8_t *buf, size_t max)
{
    static struct sbx_store_rec recs[SBX_STORE_RECS];
    return sbx_core_format(recs, sbx_core_snapshot(recs, SBX_STORE_RECS), buf, max);
}

static int load_store(const uint8_t *buf, size_t len)
{
    if (!buf || len < HDR || memcmp(buf, STORE_MAGIC, 4)) return -1;
    unsigned count = get16(buf + 6);
    if (get16(buf + 4) != STORE_VERSION || get16(buf + 8) != REC || count > SBX_STORE_RECS) return -1;
    if (len != HDR + (size_t)count * REC || get32(buf + 12) != store_crc(buf, len)) return -1;
    for (unsigned k = 0; k < count; k++)                    /* check everything before changing anything */
        if (!loose_id_ok((const char *)buf + HDR + k * REC)) return -1;

    int taken = 0;
    for (unsigned k = 0; k < count; k++) {
        const uint8_t *r = buf + HDR + k * REC;
        const char *id = (const char *)r;
        uint32_t decided = get32(r + 36) & SBX_ALL_BITS;
        uint32_t granted = get32(r + 32) & decided;
        if (!strcmp(id, SBX_DEV_SWITCH_ID)) {               /* the Developer switch is no app */
            if ((granted & 1) && !sbx_core_set_developer((int)get16(r + 40), true)) taken++;
            continue;
        }
        int i = sbx_core_find(id);
        if (i < 0) {
            /* not installed now: keep the record so the grants are still there when the app is registered */
            if ((i = free_slot()) < 0) continue;
            struct app *a = &apps[i];
            memset(a, 0, sizeof(*a));
            copy_field(a->id, sizeof(a->id), id);
            a->flags = A_USED;
        } else {
            if (apps[i].flags & A_SYSTEM) continue;         /* a record cannot change a system app */
            if (apps[i].flags & A_INSTALLED) { decided &= may_hold(&apps[i]); granted &= decided; }
        }
        struct grant *g = decided ? grant_of(i, (int)get16(r + 40), true) : NULL;
        if (!g) continue;
        g->decided = decided;                               /* loading is not a change: nobody is told */
        g->granted = granted;
        taken++;
    }
    return taken;
}

int sbx_core_load(const uint8_t *buf, size_t len)
{
    int r = load_store(buf, len);
    if (r < 0) defaults_off = true;
    return r;
}

/* ---- the queue of first-use questions ----
 * Who asks what, in the order asked. The first entry is the one on the screen. Pure bookkeeping with the time
 * passed in, so the tests can run it; the kernel calls it with interrupts off (kernel/sandbox.c).
 *
 *   - at most SBX_PQ_MAX questions wait; one more is refused at once
 *   - at most one question per (user, app): an app cannot fill the queue
 *   - the question on the screen gives way after SBX_PQ_SHARED_MS when others wait, after SBX_PQ_ALONE_MS when
 *     nobody does; it then ends undecided (never allowed, never recorded as denied)
 *   - after SBX_PQ_STRIKES questions of an app ended that way in a row, the app is not asked about again for
 *     SBX_PQ_BACKOFF_MS or until it has a new process
 *   - an asker that stops polling (it ended) loses its place after SBX_PQ_STALE_MS */

void sbx_pq_reset(void)
{
    memset(pq, 0, sizeof(pq));
    memset(pq_strikes, 0, sizeof(pq_strikes));
    pq_n = 0;
}

static void pq_drop(int i)
{
    for (; i + 1 < pq_n; i++) pq[i] = pq[i + 1];
    pq_n--;
}

static int pq_find(uint32_t serial)
{
    for (int i = 0; i < pq_n; i++) if (pq[i].serial == serial) return i;
    return -1;
}

static struct pq_strike *pq_strike(int app, int uid, bool create)
{
    struct pq_strike *oldest = &pq_strikes[0];
    for (unsigned i = 0; i < sizeof(pq_strikes) / sizeof(pq_strikes[0]); i++) {
        struct pq_strike *s = &pq_strikes[i];
        if (s->used && s->app == app && s->uid == uid) return s;
        if (!s->used || (oldest->used && (int32_t)(s->at - oldest->at) < 0)) oldest = s;
    }
    if (!create) return NULL;
    memset(oldest, 0, sizeof(*oldest));         /* a free one, or the one that struck longest ago */
    oldest->used = 1;
    oldest->app = app;
    oldest->uid = uid;
    return oldest;
}

/* Drop the askers that are gone, and let the question on the screen give way when its time is up */
static void pq_tidy(uint32_t now)
{
    for (int i = 0; i < pq_n; )
        if (now - pq[i].polled > SBX_PQ_STALE_MS) pq_drop(i); else i++;
    if (!pq_n) return;
    struct pq_entry *e = &pq[0];
    if (!e->shown_set) { e->shown = now; e->shown_set = 1; }
    if (e->answered || now - e->shown <= (pq_n > 1 ? SBX_PQ_SHARED_MS : SBX_PQ_ALONE_MS)) return;
    struct pq_strike *s = pq_strike(e->app, e->uid, true);
    if (s->n < 255) s->n++;
    s->at = now;
    pq_drop(0);
    if (pq_n) { pq[0].shown = now; pq[0].shown_set = 1; }
}

int sbx_pq_ask(int app, int uid, int perm, uint32_t now, uint32_t *serial)
{
    pq_tidy(now);
    struct pq_strike *s = pq_strike(app, uid, false);
    if (s && s->n >= SBX_PQ_STRIKES) {
        if (now - s->at < SBX_PQ_BACKOFF_MS) return SBX_PQ_BACKOFF;
        s->used = 0;                            /* long enough ago: it may ask again */
    }
    for (int i = 0; i < pq_n; i++) if (pq[i].app == app && pq[i].uid == uid) return SBX_PQ_BUSY;
    if (pq_n == SBX_PQ_MAX) return SBX_PQ_FULL;
    struct pq_entry *e = &pq[pq_n++];
    memset(e, 0, sizeof(*e));
    do { if (!++pq_serial) pq_serial = 1; } while (pq_find(pq_serial) >= 0);    /* never the number of a waiting question */
    e->serial = pq_serial;
    e->app = app; e->uid = uid; e->perm = perm;
    e->polled = now;
    /* alone in the queue means on the screen at once: its time counts from here, not from the next call */
    if (pq_n == 1) { e->shown = now; e->shown_set = 1; }
    *serial = e->serial;
    return SBX_PQ_QUEUED;
}

int sbx_pq_poll(uint32_t serial, uint32_t now, int *answer)
{
    int i = pq_find(serial);
    if (i >= 0) pq[i].polled = now;
    pq_tidy(now);
    if ((i = pq_find(serial)) < 0) return SBX_PQ_EXPIRED;
    if (!pq[i].answered) return SBX_PQ_WAITING;
    *answer = pq[i].answer;
    struct pq_strike *s = pq_strike(pq[i].app, pq[i].uid, false);
    if (s) s->used = 0;                         /* the user reacted: no reason to keep the app quiet */
    pq_drop(i);
    return SBX_PQ_ANSWERED;
}

void sbx_pq_cancel(uint32_t serial)
{
    int i = pq_find(serial);
    if (i >= 0) pq_drop(i);
}

void sbx_pq_detail(uint32_t serial, uint32_t detail)
{
    int i = pq_find(serial);
    if (i >= 0) pq[i].detail = detail;
}

bool sbx_pq_front(uint32_t now, struct sbx_pq_item *out)
{
    pq_tidy(now);
    if (!pq_n || pq[0].answered) return false;
    out->serial = pq[0].serial;
    out->app = pq[0].app; out->uid = pq[0].uid; out->perm = pq[0].perm;
    out->delivered = pq[0].delivered;
    out->detail = pq[0].detail;
    return true;
}

void sbx_pq_delivered(uint32_t serial, bool yes)
{
    if (pq_n && pq[0].serial == serial) pq[0].delivered = yes;
}

bool sbx_pq_answer(uint32_t serial, int answer)
{
    if (!pq_n || pq[0].serial != serial || pq[0].answered) return false;    /* only the question on the screen */
    pq[0].answer = (int8_t)(answer > 0 ? 1 : answer < 0 ? -1 : 0);
    pq[0].answered = 1;
    return true;
}

void sbx_pq_new_process(int app, int uid)
{
    struct pq_strike *s = pq_strike(app, uid, false);
    if (s) s->used = 0;
}

int sbx_pq_count(void) { return pq_n; }

/* ---- screen capture and injected input ---- */
bool sbx_rule_may(const struct sbx_caller *c)
{
    return c->system || (c->origin == APP_ORIGIN_FIRST_PARTY && c->standing == SBX_ALLOW);
}

bool sbx_rule_remote(int uid, const struct sbx_screen_state *s, bool even_locked)
{
    return s->remote_dev && s->signed_in && (s->unlocked || even_locked) && s->uid == uid;
}

bool sbx_rule_screenshot(const struct sbx_caller *c, const struct sbx_screen_state *s)
{
    return sbx_rule_may(c) && sbx_rule_remote(c->uid, s, true);
}

/* Capturing the screen for an app (win_capture): the system, or any app the user granted Screen Recording, and
 * only while the caller's user is signed in with the screen unlocked. The remote development switch plays no
 * part: nothing leaves the machine through this call. */
bool sbx_rule_capture(const struct sbx_caller *c, const struct sbx_screen_state *s)
{
    return (c->system || c->standing == SBX_ALLOW) && s->signed_in && s->unlocked && s->uid == c->uid;
}

bool sbx_rule_inject(const struct sbx_caller *c, const struct sbx_screen_state *s)
{
    return sbx_rule_may(c) && sbx_rule_remote(c->uid, s, false);
}
