/* share.h - folders shared on the local network (docs/sharing.md). The list is kept by the kernel
 * (net/share.c, /etc/shares, readable by root only); System Settings and Files change it, and the sharing server
 * (rust/c3apps/src/bin/sharesrv.rs) serves it. Every call answers -EACCES to any other program.
 *
 * Calls return 0 or a count, or a negative Linux errno. */
#pragma once
#include <stddef.h>
#include <stdint.h>

#define C3_SHARE_MAX          8
#define C3_SHARE_PATH         128      /* bytes with the 0: the system's path limit */
#define C3_SHARE_NAME         64       /* the name in the address: the folder's, made unique */
#define C3_SHARE_PASSWORD_MIN 8
#define C3_SHARE_PASSWORD_MAX 63
#define C3_SHARE_VISITORS     8
#define C3_SHARE_REALM        "MeoOS "  /* followed by the share's name */

struct c3_share {
    char     path[C3_SHARE_PATH];
    char     name[C3_SHARE_NAME];
    uint8_t  write, pad[3];
};
struct c3_share_visitor {
    uint32_t addr;                  /* network byte order; 0: none */
    uint32_t seconds_ago;
    char     name[C3_SHARE_NAME];
};
/* What Files and System Settings show. No password and no hash leaves the kernel by this. */
struct c3_share_view {
    uint8_t  on, count, pad[2];
    uint16_t port;                  /* the server's while it listens, else 0 */
    uint16_t pad2;
    char     user[24];              /* the name to sign in with */
    struct c3_share share[C3_SHARE_MAX];
    struct c3_share_visitor visitor[C3_SHARE_VISITORS];     /* the latest first */
};
/* What the server is told: the account to become and the password hashes. */
struct c3_share_config {
    uint16_t uid, gid;
    uint8_t  count, pad[3];
    char     user[24];
    struct c3_share share[C3_SHARE_MAX];
    char     hash[C3_SHARE_MAX][33];        /* MD5(user:realm:password) */
};

int c3_share_get(struct c3_share_view *out);
/* Share a folder of the caller's, or change one that is shared. password NULL or "": keep the one it has. */
int c3_share_put(const char *path, int write, const char *password);
int c3_share_remove(const char *path);
/* The one switch: off closes the server and keeps the list. */
int c3_share_enable(int on);
/* The server only: what to serve; "I listen on this port" (the firewall opens it while the server lives);
 * "this address used that share". */
int c3_share_config(struct c3_share_config *out);
int c3_share_ready(int port);
int c3_share_visit(uint32_t addr, int share);
int c3_sock_reuse(int fd);      /* SO_REUSEADDR: listen on a port that was just closed */

#define C3_share_get     0x1077
#define C3_share_put     0x1078
#define C3_share_remove  0x1079
#define C3_share_enable  0x107A
#define C3_share_config  0x107B
#define C3_share_ready   0x107C
#define C3_share_visit   0x107D
