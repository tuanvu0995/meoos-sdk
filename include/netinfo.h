/* Network status for apps and commands: what System Settings > Network and "ifconfig" show.
 * Plain data, no lwIP types. Addresses are IPv4 in network byte order (first octet in the lowest byte).
 * The interfaces come from the generic driver layer in include/netdev.h. */
#pragma once
#include <stdint.h>
#include <stdbool.h>

enum net_type { NET_TYPE_OTHER, NET_TYPE_ETHERNET, NET_TYPE_WIFI };

/* Kept per interface; all counters only grow */
struct net_counters {
    uint64_t rx_packets, rx_bytes, tx_packets, tx_bytes;
    uint32_t rx_dropped, tx_dropped;
};

#define NET_UP          1       /* interface is enabled */
#define NET_LINK        2       /* carrier: cable plugged in / associated with an access point */
#define NET_DHCP        4       /* the address came from a DHCP server */
#define NET_COUNTERS    8       /* the counters are valid */
#define NET_DEFAULT     16      /* the default route goes through this interface */

struct net_info {
    char     name[8];           /* "en0", "wl1" */
    char     driver[24];        /* "virtio-net", or "" if unknown */
    uint32_t type;              /* enum net_type */
    uint32_t flags;             /* NET_* */
    uint32_t mtu;
    uint8_t  mac[6];
    uint8_t  pad[2];
    uint32_t ip, netmask, gateway;
    uint32_t dns[2];            /* 0 = not set; DNS servers are system-wide, not per interface */
    struct net_counters counters;
    /* Type-specific, filled by the driver (netdev_ops.status); zero if not applicable */
    char     ssid[33];          /* Wi-Fi: network name */
    int8_t   rssi;              /* Wi-Fi: signal in dBm (0 = unknown) */
    uint8_t  channel;           /* Wi-Fi: channel number */
    uint8_t  security;          /* Wi-Fi: 0 open, 1 WEP, 2 WPA, 3 WPA2, 4 WPA3 */
    uint32_t link_mbps;         /* link speed, 0 = unknown */
};
/* Rust declares this struct too (rust/meokit/src/net.rs, rust/c3apps/src/apps/taskmgr.rs) and asserts the
 * same size: change all of them together. */
_Static_assert(sizeof(struct net_info) == 152, "layout shared with Rust and with programs");

/* Fill *out for interface number 'index' (0, 1, ...). Returns 0, or -1 if there is no such interface.
 * Takes the TCP/IP stack's lock and may wait for it: not for code that holds another lock or runs once a
 * frame. For "is there a network?" use the two functions below. */
int net_info(int index, struct net_info *out);

/* The network at a glance, for status displays. One word that the network layer rewrites whenever an
 * interface appears or goes, its carrier changes, or it gets or loses its address (DHCP or static).
 * Reading it is one memory read: it takes no lock, never waits, and may be called from any context,
 * also with other locks held and from an interrupt handler. The value can be a moment old (it changes
 * right after the event, in the task that handled it), and a reader that needs two bits to agree takes
 * them from one call. No addresses or names in it: for those, net_info(). */
#define NET_ST_PRESENT   1      /* at least one interface is registered */
#define NET_ST_LINK      2      /* at least one has a carrier (cable, or associated with an access point) */
#define NET_ST_ONLINE    4      /* at least one is up, has a carrier and has an IPv4 address */
#define NET_ST_ETHERNET  8      /* an Ethernet interface is online */
#define NET_ST_WIFI      16     /* a Wi-Fi interface is online */
#define NET_ST_DHCP      32     /* the interface with the default route got its address from DHCP */
#define NET_ST_TYPE(f)   (((f) >> 8) & 0xFF)    /* enum net_type of the interface with the default route when
                                                   online; otherwise of the first registered one */
uint32_t net_status_flags(void);
/* The name of the first interface that is online ("" if none), kept and read like the flags: one word, no lock.
 * out has room for NET_NAME_LEN bytes and is always terminated. */
#define NET_NAME_LEN     8
void net_status_name(char out[NET_NAME_LEN]);
/* NET_ST_ONLINE as a yes or no. "Online" means an address on a live link, not that the Internet answers. */
static inline bool net_online(void) { return (net_status_flags() & NET_ST_ONLINE) != 0; }
