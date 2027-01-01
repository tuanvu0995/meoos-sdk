/* The signed list of driver modules (include/driver_list.h). */
#include "driver_list.h"
#include "list_text.h"
#include "repo_list.h"
#include "sha256.h"
#include "monocypher-ed25519.h"

static bool name_ok(const char *s)
{
    if (!*s) return false;
    for (; *s; s++)
        if (!((*s >= 'a' && *s <= 'z') || (*s >= '0' && *s <= '9') || *s == '_')) return false;
    return true;
}

static bool hex16(const char *s, uint16_t *out)
{
    uint8_t b[2];
    if (!hex(s, b, 2)) return false;
    *out = (uint16_t)(b[0] << 8 | b[1]);
    return true;
}

/* "8086:0d4f" */
static bool ids(char *s, struct driver_list_device *d)
{
    if (slen(s) != 9 || s[4] != ':') return false;
    s[4] = 0;
    d->fields = LIST_VENDOR | LIST_DEVICE;
    return hex16(s, &d->vendor) && hex16(s + 5, &d->device);
}

/* "02.00.00" */
static bool class_of(char *s, struct driver_list_device *d)
{
    if (slen(s) != 8 || s[2] != '.' || s[5] != '.') return false;
    s[2] = s[5] = 0;
    d->fields |= LIST_CLASS | LIST_SUBCLASS | LIST_PROTOCOL;
    return hex(s, &d->class, 1) && hex(s + 3, &d->subclass, 1) && hex(s + 6, &d->protocol, 1);
}

static bool device_line(char *rest, struct driver_list_device *d)
{
    *d = (struct driver_list_device){ 0 };
    char *bus = word(&rest), *a = bus ? word(&rest) : NULL;
    if (!a) return false;
    if (same(bus, "virtio")) {
        uint32_t id;
        if (*rest || !number(a, 65535, &id) || !id) return false;
        d->bus = LIST_BUS_VIRTIO;
        d->fields = LIST_DEVICE;
        d->device = (uint16_t)id;
        return true;
    }
    d->bus = same(bus, "pci") ? LIST_BUS_PCI : same(bus, "usb") ? LIST_BUS_USB : 0;
    if (!d->bus) return false;
    if (!*rest) return ids(a, d);
    char *b = word(&rest), *c = b && *rest ? word(&rest) : NULL;
    if (!b || *rest) return false;
    if (!c) return same(a, "class") && class_of(b, d);
    if (d->bus != LIST_BUS_USB || !same(b, "class") || !hex16(a, &d->vendor)) return false;
    d->fields = LIST_VENDOR;
    return class_of(c, d);
}

static bool driver_line(char *rest, struct driver_list_entry *e)
{
    char *w[7];
    for (int i = 0; i < 7; i++) if (!(w[i] = word(&rest))) return false;
    if (*rest) return false;
    for (size_t i = 0; i < sizeof(*e); i++) ((uint8_t *)e)[i] = 0;
    e->arch = same(w[2], "aarch64") ? 1 : same(w[2], "x86_64") ? 2 : 0;
    return e->arch && name_ok(w[0]) && copy(e->name, sizeof(e->name), w[0]) && version(w[1], &e->vcode) &&
           copy(e->version, sizeof(e->version), w[1]) && hex(w[3], e->interface, 32) &&
           number(w[4], DRIVER_LIST_FILE_SIZE, &e->size) && e->size && hex(w[5], e->sha256, 32) &&
           file_ok(w[6], ".kmod", sizeof(e->file)) && copy(e->file, sizeof(e->file), w[6]);
}

/* All of the list checked; driver number `want` also copied to out if asked for */
static int walk(const char *text, size_t n, struct driver_list *l, uint32_t want, struct driver_list_entry *out)
{
    char line[LINE_MAX], *v;
    size_t at = 0;
    *l = (struct driver_list){ 0 };
    if (n > DRIVER_LIST_MAX || next_line(text, n, &at, line) != 1 || !same(line, "senos-drivers 1")) return REPO_E_FORMAT;
    if (next_line(text, n, &at, line) != 1 || !(v = value(line, "serial")) || !number(v, 0xffffffffu, &l->serial) ||
        !l->serial) return REPO_E_FORMAT;
    if (next_line(text, n, &at, line) != 1 || !(v = value(line, "expires")) || !date(v, &l->expires)) return REPO_E_FORMAT;
    struct driver_list_entry e;
    e.ndevices = 1;                         /* no driver yet that lacks its devices */
    int r;
    while ((r = next_line(text, n, &at, line)) == 1) {
        size_t len = slen(line);
        if (len && line[len - 1] == ' ') return REPO_E_FORMAT;  /* word() would not notice it */
        if ((v = value(line, "driver"))) {
            if (!e.ndevices || l->ndrivers == DRIVER_LIST_DRIVERS || !driver_line(v, &e)) return REPO_E_FORMAT;
            l->ndrivers++;
        } else if (l->ndrivers && (v = value(line, "title"))) {
            if (e.title[0] || !printable(v) || !copy(e.title, sizeof(e.title), v)) return REPO_E_FORMAT;
        } else if (l->ndrivers && (v = value(line, "device"))) {
            if (!e.title[0] || e.ndevices == DRIVER_LIST_DEVICES || !device_line(v, &e.device[e.ndevices])) return REPO_E_FORMAT;
            e.ndevices++;
        } else return REPO_E_FORMAT;
        if (out && l->ndrivers == want + 1) *out = e;
    }
    return r || !e.ndevices ? REPO_E_FORMAT : REPO_OK;
}

int driver_list_parse(const char *text, size_t n, struct driver_list *out) { return walk(text, n, out, 0, NULL); }

int driver_list_entry(const char *text, size_t n, uint32_t i, struct driver_list_entry *out)
{
    struct driver_list l;
    int r = walk(text, n, &l, i, out);
    return r ? r : i < l.ndrivers ? REPO_OK : REPO_E_FORMAT;
}

int driver_list_check(const char *text, size_t n, const uint8_t sig[64], const uint8_t key[32], const uint8_t *next,
                      uint32_t min_serial, uint32_t now, struct driver_list *out)
{
    int r = driver_list_parse(text, n, out);
    if (r) return r;
    uint8_t msg[sizeof(DRIVER_LIST_PURPOSE) + 32];
    struct sha256 s;
    for (size_t i = 0; i < sizeof(DRIVER_LIST_PURPOSE); i++) msg[i] = (uint8_t)DRIVER_LIST_PURPOSE[i];
    sha256_init(&s);
    sha256_update(&s, text, n);
    sha256_final(&s, msg + sizeof(DRIVER_LIST_PURPOSE));
    if (crypto_ed25519_check(sig, key, msg, sizeof(msg)) && (!next || crypto_ed25519_check(sig, next, msg, sizeof(msg))))
        return REPO_E_SIGNATURE;
    if (out->serial < min_serial) return REPO_E_OLD;
    if (!now) return REPO_E_CLOCK;
    return now < out->expires ? REPO_OK : REPO_E_EXPIRED;
}
