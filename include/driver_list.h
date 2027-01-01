/* driver_list.h - the signed list of driver modules in the MeoOS repository (docs/missing-drivers.md).
 *
 * Text, one fact per line, every line ending in a newline; the header lines in this order, then the drivers:
 *     senos-drivers 1
 *     serial <1 to 4294967295>
 *     expires <YYYY-MM-DD>                  not used after that day (UTC)
 *     driver <name> <version> <arch> <interface> <size> <sha256> <file name>
 *     title <up to 47 bytes>                after a driver, once: what a user is shown
 *     device pci|usb <vendor>:<device>      after the title, 1 to 64: what the driver is for, in lower-case hex
 *     device pci|usb class <cc>.<ss>.<pp>
 *     device usb <vendor> class <cc>.<ss>.<pp>
 *     device virtio <id>                    decimal
 * The signature beside it is Ed25519 over "meoos-driver-list", a zero byte and the SHA-256 of the list. The list does
 * not name its key: it is the repository's.
 *
 * As in repo_list.h, a list is refused as a whole for anything this file does not know. The kernel checks a module
 * again when it is installed; the list only says what to offer. */
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define DRIVER_LIST_PURPOSE   "meoos-driver-list"
#define DRIVER_LIST_MAX       (256u * 1024) /* bytes */
#define DRIVER_LIST_DRIVERS   64
#define DRIVER_LIST_DEVICES   64            /* of one driver: DRIVER_DEVICES_MAX */
#define DRIVER_LIST_FILE_SIZE (1u << 20)    /* KMOD_MAX_FILE */

struct driver_list {
    uint32_t serial;
    uint32_t expires;                       /* first second (UTC) on which the list is not used any more */
    uint32_t ndrivers;
};

/* The numbers and the layout of struct driver_device (include/driver.h), as they are in a module file */
enum { LIST_BUS_PCI = 1, LIST_BUS_USB, LIST_BUS_VIRTIO };
enum { LIST_VENDOR = 1, LIST_DEVICE = 2, LIST_CLASS = 4, LIST_SUBCLASS = 8, LIST_PROTOCOL = 16 };
struct driver_list_device {
    uint8_t  bus, fields;                   /* which of the others count */
    uint16_t vendor, device;
    uint8_t  class, subclass, protocol, zero;
};

struct driver_list_entry {
    char     name[32];                      /* a-z 0-9 _ */
    char     version[16];
    uint32_t vcode;                         /* as in the module's header */
    uint32_t arch;                          /* enum pkg_arch */
    uint32_t size;
    uint8_t  interface[32];                 /* of the kernel it was built for */
    uint8_t  sha256[32];
    char     file[64];                      /* a name ending in .kmod, in the repository's folder */
    char     title[48];
    uint32_t ndevices;
    struct driver_list_device device[DRIVER_LIST_DEVICES];
};
_Static_assert(sizeof(struct driver_list_device) == 10 && sizeof(struct driver_list_entry) == 880, "layout of a Rust mirror");

/* These return REPO_OK or a REPO_E_ code of repo_list.h; repo_strerror() names it. */
int driver_list_parse(const char *text, size_t n, struct driver_list *out);
/* Driver number i (from 0) of a list that driver_list_parse() accepted; REPO_E_FORMAT past the end */
int driver_list_entry(const char *text, size_t n, uint32_t i, struct driver_list_entry *out);
/* Parse, then verify: signed by key, or by next unless that is NULL; serial not below min_serial; now (UTC seconds,
 * 0 = unknown) before expires. */
int driver_list_check(const char *text, size_t n, const uint8_t sig[64], const uint8_t key[32], const uint8_t *next,
                      uint32_t min_serial, uint32_t now, struct driver_list *out);
