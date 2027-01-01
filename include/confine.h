/* confine.h - C3_sbx_confine (proc/confine.c; docs/sandbox-design.md, "The server level"): how a program that
 * serves files to the network gives up everything else. */
#pragma once
#include <stdint.h>

#define C3_CONFINE_ROOTS 8
#define C3_CONFINE_PATH  128        /* bytes with the 0: the system's path limit */

struct c3_confine {
    uint16_t uid, gid;              /* the account to become; not root */
    uint32_t count;
    struct {
        char     path[C3_CONFINE_PATH];
        uint32_t write;
    } root[C3_CONFINE_ROOTS];
};

/* For good: become uid/gid (neither 0) and keep only the calls a file server needs, on files below these folders.
 * Each folder lies below that account's home, and none in another one. 0 or a negative errno. */
int c3_confine(const struct c3_confine *c);
#define C3_sbx_confine   0x105E
