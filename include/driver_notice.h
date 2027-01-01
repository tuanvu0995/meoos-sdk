/* driver_notice.h - telling the user about devices without a driver (docs/missing-drivers.md) */
#pragma once
#include <stdbool.h>
#include <stddef.h>

/* ---- kernel/driver_missing.c: no hardware and no kernel state, tested by tests/host/driver_missing_test.c ---- */
#define MISSING_MAX     16          /* devices in one notice */
#define MISSING_ID_MAX  24
#define NOTICED_MAX     64          /* ids that are remembered */
#define NOTICED_SIZE    (NOTICED_MAX * MISSING_ID_MAX + 1)

struct missing_device {
    char id[MISSING_ID_MAX];        /* "pci 8086:0d4f" */
    const char *kind;               /* "Network card" */
};
/* The devices in the text of /proc/hardware that have no driver and are of a kind worth a notice, each id once */
unsigned missing_devices(const char *hardware, struct missing_device *out, unsigned max);
/* The text of the remembered ids, one per line */
bool noticed_has(const char *noticed, const char *id);
void noticed_add(char noticed[NOTICED_SIZE], const char *id);       /* the oldest one makes room */

/* ---- kernel/driver_notice.c ---- */
void driver_notice_session(int uid);        /* a user signed in: look, and say it once per device. Returns at once */
