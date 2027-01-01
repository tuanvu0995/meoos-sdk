/* netapi.h - the network API for apps (C and Rust), IPv4. The same functions exist for an app that is
 * linked into the kernel image (net/netapi.c, on lwIP) and for an app that runs as a process
 * (user/lib/net.c, on the socket system calls), so app code does not change between the two.
 *
 * Every function returns 0 or a count, or a negative Linux errno (-11 EAGAIN = timeout, -111 refused, ...).
 * IPv4 addresses are in network byte order (first octet in the lowest byte); ports in host order. */
#pragma once
#include <stdint.h>
#include <stddef.h>
#include "netinfo.h"        /* struct net_info, net_info(): interface status */

#define C3_SOCK_STREAM  1   /* TCP */
#define C3_SOCK_DGRAM   2   /* UDP */

int c3_socket(int type);                                    /* a new socket: its descriptor */
int c3_connect(int fd, uint32_t ip, uint16_t port);        /* TCP: waits until connected (about 36 s at most, or c3_sock_timeout: -115) */
int c3_bind(int fd, uint32_t ip, uint16_t port);           /* ip 0 = any address, port 0 = any free port */
/* Ask the system to let others connect to a port this app listens on: proto 6 (TCP) or 17 (UDP), scope 0 the
 * local network, 1 anywhere (system and vendor-signed apps only). port 0: a free one is chosen. Asks the user
 * the first time (blocks). The port, or a negative errno; -98 (EADDRINUSE): another program has it. The port closes with c3_inbound_close(), the last listener or the process. */
int c3_inbound_allow(uint16_t port, int proto, int scope);
int c3_inbound_close(uint16_t port, int proto);

/* ---- the firewall, as System Settings shows and changes it (docs/firewall.md; that app only) ---- */
#define C3_FW_RULES  32
#define C3_FW_PORTS  32
struct c3_fw_rule {
    uint8_t  allow;
    uint8_t  proto;                 /* 0 any, 6 TCP, 17 UDP */
    uint8_t  from;                  /* 0 anywhere, 1 the local network, 2 the address */
    uint8_t  bits;                  /* from 2: prefix length */
    uint16_t port;                  /* 0: any, or the port of 'name' */
    uint16_t pad;
    uint32_t addr;                  /* from 2: host byte order, the first number highest */
    char     name[32];              /* "" or a service or app */
};
struct c3_fw_port {
    char     name[32];              /* the service or app */
    uint16_t port;
    uint8_t  proto, any_source, app, pad[3];    /* app 1: an app's, which can be revoked */
};
struct c3_fw_config {
    uint8_t  enabled, nrules, pad[2];
    struct c3_fw_rule rules[C3_FW_RULES];
};
struct c3_fw_view {
    struct c3_fw_config config;
    uint32_t dropped, nports;
    struct c3_fw_port ports[C3_FW_PORTS];
};
int c3_fw_get(struct c3_fw_view *out);
/* Replace the switch and the rules: needs an administrator's consent ("firewall", "rules") just before */
int c3_fw_set(const struct c3_fw_config *in);
int c3_fw_revoke(const char *app);   /* close the app's ports and forget the user's yes */

/* ---- Wi-Fi, as System Settings shows and changes it (docs/wifi.md; that app only) ---- */
enum { C3_WIFI_NONE, C3_WIFI_STARTING, C3_WIFI_FAILED, C3_WIFI_IDLE, C3_WIFI_JOINING, C3_WIFI_CONNECTED, C3_WIFI_OFF };
/* why the last join did not succeed: as enum wifi_error (include/wifi.h) */
enum { C3_WIFI_OK, C3_WIFI_NOT_FOUND, C3_WIFI_UNSUPPORTED, C3_WIFI_PASSWORD, C3_WIFI_TIMEOUT, C3_WIFI_REFUSED,
       C3_WIFI_DRIVER };
#define C3_WIFI_NETWORKS    32
struct c3_wifi_status {
    uint8_t  state;                 /* C3_WIFI_NONE: no adapter; C3_WIFI_OFF: the setting wifi.on is 0 */
    uint8_t  error;                 /* of the last join that failed, C3_WIFI_OK after one that worked */
    uint8_t  scanning;
    uint8_t  ssid_len;
    uint8_t  ssid[32];              /* the network joined, being joined, or that failed */
    int8_t   rssi;                  /* dBm, of the network joined */
    uint8_t  pad[3];
};
struct c3_wifi_network {
    uint8_t  ssid[32];
    uint8_t  ssid_len;              /* 0: a hidden network */
    int8_t   rssi;                  /* dBm */
    uint8_t  channel;
    uint8_t  security;              /* 0 open, 1 WPA2 (personal), 2 one this system cannot join, 3 WPA3 (not yet) */
    uint8_t  known;                 /* its password is remembered */
    uint8_t  connected;
    uint8_t  pad[2];
};
struct c3_wifi_join {
    uint8_t  ssid[32];
    uint8_t  ssid_len;
    uint8_t  pad[3];
    char     password[64];          /* NUL-terminated; "": the remembered one, or an open network */
};
int c3_wifi_status(struct c3_wifi_status *out);
int c3_wifi_scan(void);
int c3_wifi_list(struct c3_wifi_network *out, int max);    /* strongest first: the number filled */
/* Join: the result shows in c3_wifi_status(). A network joined is remembered and joined again by itself. */
int c3_wifi_join(const struct c3_wifi_join *in);
int c3_wifi_leave(void);                                     /* and join nothing by itself until the next join */
int c3_wifi_forget(const uint8_t *ssid, int len);            /* leave it if joined; -2 (ENOENT): not remembered */

int c3_listen(int fd, int backlog);
int c3_accept(int fd, uint32_t *ip, uint16_t *port);       /* waits; the new descriptor (ip/port may be NULL) */
int c3_send(int fd, const void *data, size_t n);           /* bytes taken, may be fewer than n */
int c3_recv(int fd, void *buf, size_t n);                  /* waits for at least one byte; 0 = closed by the peer */
int c3_sendto(int fd, const void *data, size_t n, uint32_t ip, uint16_t port);
int c3_recvfrom(int fd, void *buf, size_t n, uint32_t *ip, uint16_t *port);
int c3_sock_timeout(int fd, uint32_t ms);                  /* longest wait of connect, send and recv; 0 = default */
int c3_sock_nonblock(int fd, int on);                      /* on: send, recv and accept never wait, they return -11 (EAGAIN) */
int c3_shutdown(int fd, int how);                          /* 0 read, 1 write, 2 both */
int c3_sock_close(int fd);
int c3_resolve(const char *host, uint32_t *ip);            /* dotted quad or DNS name; 0 or -2 (ENOENT) */

/* Kernel image only, called when a task is collected: close the sockets that it (as an app, with its threads)
 * opened with c3_socket or got from c3_accept and did not close. An app that is ended therefore leaves no
 * socket behind. Processes have their descriptor table for this. */
void net_close_owner(int task_id);

/* Kernel image only: start the closing of sockets that were noted for it (net_close_async, net/netsock.c) and
 * are still waiting. Returns after one read when nothing waits; otherwise it may create one task and returns
 * without waiting for it. Never waits and never calls into lwIP. Call it from task context where a task slot
 * is likely to be free: after dead tasks have been collected. Not from an interrupt handler, and not with
 * interrupts masked (it creates a task). */
void net_close_retry(void);
