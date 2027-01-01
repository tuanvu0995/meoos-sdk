/* The Bluetooth service (kernel/bluetooth.c) as the top bar, System Settings and the `bt` command see it: the
 * state of the adapter, the paired devices and the ones nearby, and the requests that change them. Programs
 * reach it through two system calls, for System Settings only (user/lib/bt.c, rust/meokit/src/bt.rs); the
 * display server calls the functions. Drivers use include/bluetooth.h. See docs/bluetooth.md. */
#pragma once
#include <stdint.h>

#define C3_bt_status    0x1160      /* (struct c3_bt_status *) */
#define C3_bt_request   0x1161      /* (op, const struct c3_bt_target *): 0 or a negative errno */

enum { C3_BT_NONE, C3_BT_OFF, C3_BT_STARTING, C3_BT_ON, C3_BT_FAILED };            /* the adapter */
enum { C3_BT_OTHER, C3_BT_KEYBOARD, C3_BT_MOUSE, C3_BT_AUDIO, C3_BT_PHONE };       /* what a device is */
/* a paired device: not connected, waited for (connects when it is in reach), connected, or waited for in
 * vain (no answer within C3_BT_REACH_MS) */
enum { C3_BT_IDLE, C3_BT_CONNECTING, C3_BT_CONNECTED, C3_BT_UNREACHABLE };
enum {
    C3_BT_POWER_ON = 1, C3_BT_POWER_OFF,
    C3_BT_SCAN,                     /* look for devices to pair for C3_BT_SCAN_MS; asked again while shown */
    C3_BT_CONNECT,                  /* a paired device */
    C3_BT_DISCONNECT,               /* a paired device: also stops waiting for it */
    C3_BT_PAIR,                     /* a device nearby */
    C3_BT_CANCEL,                   /* the pairing under way */
    C3_BT_FORGET,                   /* a paired device: its keys are deleted */
};
#define C3_BT_DEVICES   8           /* paired (BT_MAX_BONDS) */
#define C3_BT_NEARBY    8
#define C3_BT_SCAN_MS   4000
#define C3_BT_REACH_MS  15000

struct c3_bt_target {
    uint8_t  type;                  /* 0 public, 1 random */
    uint8_t  addr[6];               /* least significant byte first */
};
struct c3_bt_device {
    struct c3_bt_target id;
    uint8_t  kind;                  /* C3_BT_KEYBOARD... */
    uint8_t  state;                 /* paired: C3_BT_IDLE...; nearby: 0 */
    char     name[33];
};
struct c3_bt_status {
    uint8_t  state;                 /* C3_BT_NONE: no adapter */
    uint8_t  ndevices, nnearby;
    uint8_t  pairing;               /* 1: a pairing is under way with 'pair'; 2: type 'passkey' on it */
    uint32_t passkey;
    uint32_t version;               /* moves whenever anything here changes */
    struct c3_bt_device pair;
    struct c3_bt_device devices[C3_BT_DEVICES];
    struct c3_bt_device nearby[C3_BT_NEARBY];
};
_Static_assert(sizeof(struct c3_bt_device) == 42, "layout shared with Rust");
_Static_assert(sizeof(struct c3_bt_status) == 728, "layout shared with Rust");

/* in the kernel; t is NULL for the requests without a device */
void bluetooth_status(struct c3_bt_status *out);
int  bluetooth_request(int op, const struct c3_bt_target *t);
uint32_t bluetooth_version(void);       /* the version bluetooth_status() would give, without waiting */
/* in programs (libc3) */
int c3_bt_status(struct c3_bt_status *out);
int c3_bt_request(int op, const struct c3_bt_target *t);
