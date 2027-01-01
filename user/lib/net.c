/* The network API for apps (include/netapi.h) and getrandom(), for apps that run as processes: thin wrappers
 * around the socket system calls (Linux numbers and layouts, net/net_syscalls.c in the kernel). */
#include "c3os.h"
#include "c3sys.h"
#include "netapi.h"
#include "fw_names.h"

enum { SYS_socket = 198, SYS_bind = 200, SYS_listen = 201, SYS_accept = 202, SYS_connect = 203, SYS_sendto = 206,
       SYS_recvfrom = 207, SYS_setsockopt = 208, SYS_shutdown = 210, C3_net_info = 0x1070, C3_net_resolve = 0x1071,
       C3_fw_allow = 0x1072, C3_fw_close = 0x1073,
       C3_fw_get = 0x1074, C3_fw_set = 0x1075, C3_fw_revoke = 0x1076, C3_wifi_status = 0x1150,
       C3_wifi_scan = 0x1151, C3_wifi_list = 0x1152, C3_wifi_join = 0x1153, C3_wifi_leave = 0x1154,
       C3_wifi_forget = 0x1155 };
#define SC6(nr, a, b, c, d, e, f) c3_syscall(nr, (long)(a), (long)(b), (long)(c), (long)(d), (long)(e), (long)(f))

struct sockaddr_in { uint16_t family; uint16_t port; uint32_t addr; uint8_t zero[8]; };

static uint16_t swap16(uint16_t v) { return (uint16_t)(v << 8 | v >> 8); }
static struct sockaddr_in addr_of(uint32_t ip, uint16_t port)
{
    struct sockaddr_in sa = { 2, swap16(port), ip, { 0 } };
    return sa;
}

int c3_inbound_allow(uint16_t port, int proto, int scope) { return (int)SC3(C3_fw_allow, port, proto, scope); }
int c3_inbound_close(uint16_t port, int proto) { return (int)SC3(C3_fw_close, port, proto, 0); }

int c3_fw_get(struct c3_fw_view *out) { return (int)SC3(C3_fw_get, out, 0, 0); }
int c3_fw_set(const struct c3_fw_config *in) { return (int)SC3(C3_fw_set, in, 0, 0); }
int c3_fw_revoke(const char *app) { return (int)SC3(C3_fw_revoke, app, 0, 0); }
const char *c3_fw_service_alias(const char *word) { return fw_service_alias(word); }

int c3_wifi_status(struct c3_wifi_status *out) { return (int)SC3(C3_wifi_status, out, 0, 0); }
int c3_wifi_scan(void) { return (int)SC3(C3_wifi_scan, 0, 0, 0); }
int c3_wifi_list(struct c3_wifi_network *out, int max) { return (int)SC3(C3_wifi_list, out, max, 0); }
int c3_wifi_join(const struct c3_wifi_join *in) { return (int)SC3(C3_wifi_join, in, 0, 0); }
int c3_wifi_leave(void) { return (int)SC3(C3_wifi_leave, 0, 0, 0); }
int c3_wifi_forget(const uint8_t *ssid, int len) { return (int)SC3(C3_wifi_forget, ssid, len, 0); }

int c3_socket(int type) { return (int)SC3(SYS_socket, 2, type == C3_SOCK_DGRAM ? 2 : 1, 0); }

int c3_connect(int fd, uint32_t ip, uint16_t port)
{
    struct sockaddr_in sa = addr_of(ip, port);
    return (int)SC3(SYS_connect, fd, &sa, sizeof(sa));
}

int c3_bind(int fd, uint32_t ip, uint16_t port)
{
    struct sockaddr_in sa = addr_of(ip, port);
    return (int)SC3(SYS_bind, fd, &sa, sizeof(sa));
}

int c3_listen(int fd, int backlog) { return (int)SC2(SYS_listen, fd, backlog); }

int c3_accept(int fd, uint32_t *ip, uint16_t *port)
{
    struct sockaddr_in sa = addr_of(0, 0);
    uint32_t len = sizeof(sa);
    int c = (int)SC3(SYS_accept, fd, &sa, &len);
    if (c >= 0 && ip) *ip = sa.addr;
    if (c >= 0 && port) *port = swap16(sa.port);
    return c;
}

int c3_send(int fd, const void *data, size_t n) { return (int)SC6(SYS_sendto, fd, data, n, 0, 0, 0); }
int c3_recv(int fd, void *buf, size_t n)        { return (int)SC6(SYS_recvfrom, fd, buf, n, 0, 0, 0); }

int c3_sendto(int fd, const void *data, size_t n, uint32_t ip, uint16_t port)
{
    struct sockaddr_in sa = addr_of(ip, port);
    return (int)SC6(SYS_sendto, fd, data, n, 0, &sa, sizeof(sa));
}

int c3_recvfrom(int fd, void *buf, size_t n, uint32_t *ip, uint16_t *port)
{
    struct sockaddr_in sa = addr_of(0, 0);
    uint32_t len = sizeof(sa);
    int r = (int)SC6(SYS_recvfrom, fd, buf, n, 0, &sa, &len);
    if (r >= 0 && ip) *ip = sa.addr;
    if (r >= 0 && port) *port = swap16(sa.port);
    return r;
}

int c3_sock_timeout(int fd, uint32_t ms)
{
    int64_t tv[2] = { ms / 1000, (int64_t)(ms % 1000) * 1000 };
    int r = (int)SC5(SYS_setsockopt, fd, 1, 20, tv, sizeof(tv));        /* SOL_SOCKET, SO_RCVTIMEO */
    return r ? r : (int)SC5(SYS_setsockopt, fd, 1, 21, tv, sizeof(tv)); /* SO_SNDTIMEO */
}

/* fcntl(F_GETFL / F_SETFL) with O_NONBLOCK, Linux numbers: the descriptor's flags and the socket change together */
int c3_sock_nonblock(int fd, int on)
{
    long flags = SC3(25, fd, 3, 0);
    if (flags < 0) return (int)flags;
    return (int)SC3(25, fd, 4, on ? flags | 04000 : flags & ~04000L);
}

int c3_shutdown(int fd, int how) { return (int)SC2(SYS_shutdown, fd, how); }
int c3_sock_close(int fd)        { return (int)SC1(SYS_close, fd); }
int c3_resolve(const char *host, uint32_t *ip) { return (int)SC2(C3_net_resolve, host, ip); }
int net_info(int index, struct net_info *out)  { return SC2(C3_net_info, index, out) == 0 ? 0 : -1; }

/* n, or -1 if flags has GRND_NONBLOCK (1) and the kernel generator is not seeded yet */
int getrandom(void *buf, size_t n, unsigned flags)
{
    long r = SC3(SYS_getrandom, buf, n, flags);
    return r < 0 || (size_t)r != n ? -1 : (int)r;
}
