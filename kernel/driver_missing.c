/* Which devices without a driver are worth a notice, and which were mentioned before (include/driver_notice.h) */
#include "driver_notice.h"
#include <string.h>

/* The next word of a line; false at its end */
static bool word(const char **at, const char **w, size_t *n)
{
    while (**at == ' ') (*at)++;
    *w = *at;
    while (**at && **at != ' ' && **at != '\n') (*at)++;
    *n = (size_t)(*at - *w);
    return *n != 0;
}

static bool is(const char *w, size_t n, const char *s) { return n == strlen(s) && !memcmp(w, s, n); }

/* A PC has many devices that need no driver (bridges, sensors), so only these kinds count. */
static const char *kind_of(const char *bus, size_t nbus, const char *ids, const char *class)
{
    static const struct { const char *bus, *code, *kind; } kinds[] = {
        { "pci", "01.", "Storage controller" }, { "pci", "02.", "Network card" },
        { "pci", "03.", "Graphics card" },      { "pci", "04.", "Sound card" },
        { "usb", "01.", "Sound device" },       { "usb", "02.02", "Modem" },
        { "usb", "02.06", "Network adapter" },  { "usb", "02.0d", "Network adapter" },
        { "usb", "08.", "Storage device" },
        { "virtio", "0000:0001", "Network card" },  { "virtio", "0000:0002", "Storage controller" },
        { "virtio", "0000:0010", "Graphics card" }, { "virtio", "0000:0019", "Sound card" },
    };
    for (size_t i = 0; i < sizeof(kinds) / sizeof(kinds[0]); i++) {
        const char *in = kinds[i].bus[0] == 'v' ? ids : class;
        if (is(bus, nbus, kinds[i].bus) && !strncmp(in, kinds[i].code, strlen(kinds[i].code))) return kinds[i].kind;
    }
    return NULL;
}

/* A line is: bus, place, ids, class, driver, state (kernel/hardware.c) */
unsigned missing_devices(const char *hardware, struct missing_device *out, unsigned max)
{
    unsigned n = 0;
    for (const char *at = hardware; *at && n < max; at += *at == '\n') {
        const char *w[6];
        size_t len[6];
        int words = 0;
        while (words < 6 && word(&at, &w[words], &len[words])) words++;
        while (*at && *at != '\n') at++;
        if (words < 6 || *at != '\n' || !is(w[4], len[4], "-") || !is(w[5], len[5], "none")) continue;
        const char *kind = kind_of(w[0], len[0], w[2], w[3]);
        if (!kind || len[0] + 1 + len[2] >= MISSING_ID_MAX) continue;
        struct missing_device *d = &out[n];
        memcpy(d->id, w[0], len[0]);
        d->id[len[0]] = ' ';
        memcpy(d->id + len[0] + 1, w[2], len[2]);
        d->id[len[0] + 1 + len[2]] = 0;
        d->kind = kind;
        bool twice = false;
        for (unsigned i = 0; i < n; i++) twice |= !strcmp(out[i].id, d->id);
        n += !twice;
    }
    return n;
}

bool noticed_has(const char *noticed, const char *id)
{
    size_t n = strlen(id);
    for (const char *at = noticed; *at; ) {
        const char *end = strchr(at, '\n');
        size_t len = end ? (size_t)(end - at) : strlen(at);
        if (len == n && !memcmp(at, id, n)) return true;
        at += len + (end != NULL);
    }
    return false;
}

void noticed_add(char noticed[NOTICED_SIZE], const char *id)
{
    size_t n = strlen(id), used = strlen(noticed), lines = 0;
    if (!n || n >= MISSING_ID_MAX) return;
    if (used && noticed[used - 1] != '\n') used = 0;        /* not a file of ours: start again */
    for (size_t i = 0; i < used; i++) lines += noticed[i] == '\n';
    while (used && (lines >= NOTICED_MAX || used + n + 2 > NOTICED_SIZE)) {
        size_t first = (size_t)(strchr(noticed, '\n') - noticed) + 1;
        memmove(noticed, noticed + first, used - first);
        used -= first;
        noticed[used] = 0;
        lines--;
    }
    memcpy(noticed + used, id, n);
    noticed[used + n] = '\n';
    noticed[used + n + 1] = 0;
}
