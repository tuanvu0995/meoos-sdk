/* The calls of include/share.h for programs. */
#include "c3os.h"
#include "c3sys.h"
#include "share.h"

int c3_share_get(struct c3_share_view *out) { return (int)SC3(C3_share_get, out, 0, 0); }
int c3_share_put(const char *path, int write, const char *password) { return (int)SC3(C3_share_put, path, write, password); }
int c3_share_remove(const char *path) { return (int)SC3(C3_share_remove, path, 0, 0); }
int c3_share_enable(int on) { return (int)SC3(C3_share_enable, on, 0, 0); }
int c3_share_config(struct c3_share_config *out) { return (int)SC3(C3_share_config, out, 0, 0); }
int c3_share_ready(int port) { return (int)SC3(C3_share_ready, port, 0, 0); }
int c3_share_visit(uint32_t addr, int share) { return (int)SC3(C3_share_visit, addr, share, 0); }

/* A listener that was just closed can be opened again at once (SOL_SOCKET, SO_REUSEADDR) */
int c3_sock_reuse(int fd)
{
    int one = 1;
    return (int)SC5(208, fd, 1, 2, &one, sizeof(one));
}
