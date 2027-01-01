/* Installed apps, for apps: the functions of include/pkg.h on top of the package system calls
 * (kernel/pkg_sys.c). The checks and messages (pkg_id_ok, pkg_strerror) are the kernel's own source,
 * kernel/pkg_format.c, built into this library as well (tools/c3pkg/c3pkg.mk). */
#include "c3os.h"
#include "c3sys.h"
#include "pkg.h"

/* 0, a positive package error or a negative errno -> PKG_OK or PKG_E_* */
static int result(long r)
{
    if (r >= 0) return -(int)r;
    return r == -C3_EACCES || r == -C3_EPERM ? PKG_E_PERM : PKG_E_IO;
}

int pkg_list(int index, struct pkg_info *out)         { return result(SC2(C3_pkg_list, index, out)); }
int pkg_info(const char *id, struct pkg_info *out)    { return result(SC2(C3_pkg_info, id, out)); }
int pkg_remove(const char *id, unsigned flags)        { return result(SC2(C3_pkg_remove, id, flags)); }
int pkg_icon(const char *id, uint8_t *icon)           { return result(SC2(C3_pkg_icon, id, icon)); }
static int read_at(void *ctx, uint32_t off, void *buf, uint32_t n)
{
    int fd = *(int *)ctx;
    return vfs_seek(fd, off, 0) == off && vfs_read(fd, buf, n) == (int)n ? 0 : -1;
}

bool pkg_file_system_target(const char *path, char target[PKG_TARGET_LEN])
{
    int fd = vfs_open(path, VO_READ);
    if (fd < 0) return false;
    bool found = pkg_system_target(read_at, &fd, target);
    vfs_close(fd);
    return found;
}
bool pkg_file_local_target(const char *path, char target[PKG_FILE_TARGET_LEN], uint8_t digest[32])
{
    struct pkg_plan plan;
    if (pkg_plan(path, &plan) != PKG_OK) return false;         /* it would be refused: nothing to ask about */
    int fd = vfs_open(path, VO_READ);
    if (fd < 0) return false;
    bool found = pkg_file_target(read_at, &fd, plan.lib.id, target, digest);
    vfs_close(fd);
    return found;
}
bool pkg_local_remove_target(const char *id, unsigned flags, char target[PKG_FILE_TARGET_LEN])
{
    struct pkg_info info;
    if (pkg_info(id, &info) != PKG_OK) return false;
    pkg_remove_target(&info, flags, target);
    return true;
}
int pkg_install(const char *path, unsigned flags, struct pkg_info *out, uint8_t *icon)
{
    return result(SC4(C3_pkg_install, path, flags, out, icon));
}
void pkg_progress(struct pkg_progress *out, uint8_t *icon)
{
    if (SC2(C3_pkg_progress, out, icon) != 0) memset(out, 0, sizeof(*out));
}
int pkg_plan(const char *path, struct pkg_plan *out)
{
    long r = SC2(C3_pkg_plan, path, out);
    if (r < 0) memset(out, 0, sizeof(*out));
    return result(r);
}
int pkg_users(const char *id, char ids[][PKG_ID_MAX], int max)
{
    long r = SC3(C3_pkg_users, id, ids, max);
    return r < 0 ? 0 : (int)r;
}
int pkg_needed_by(const char *path, char ids[][PKG_ID_MAX], int max)
{
    long r = SC3(C3_pkg_needed_by, path, ids, max);
    return r < 0 ? 0 : (int)r;
}
int pkg_codecs_state(struct pkg_codecs *out)
{
    long r = SC3(C3_pkg_codecs, PKG_CODECS_STATE, out, 0);
    if (r < 0) memset(out, 0, sizeof(*out));                /* a kernel without the call: nothing to offer */
    return result(r);
}
int pkg_codecs_begin(void)                  { return result(SC3(C3_pkg_codecs, PKG_CODECS_BEGIN, 0, 0)); }
int pkg_codecs_remove(void)                 { return result(SC3(C3_pkg_codecs, PKG_CODECS_REMOVE, 0, 0)); }
int pkg_codecs_commit(const char *folder)   { return result(SC3(C3_pkg_codecs, PKG_CODECS_COMMIT, folder, 0)); }
int pkg_repo_add(const char *url, const char *list, size_t n, const uint8_t sig[64])
{
    return result(SC4(C3_pkg_repo_add, url, list, n, sig));
}
int pkg_repo_update(const char *id, const char *list, size_t n, const uint8_t sig[64])
{
    return result(SC4(C3_pkg_repo_update, id, list, n, sig));
}
int pkg_repo_remove(const char *id)                   { return result(SC1(C3_pkg_repo_remove, id)); }
int pkg_repo_get(int index, struct pkg_repo *out)     { return result(SC2(C3_pkg_repo_get, index, out)); }
int pkg_repo_text(const char *id, char *out, size_t max)
{
    long r = SC3(C3_pkg_repo_text, id, out, max);
    return r < 0 ? PKG_E_NOTFOUND : (int)r;
}
int pkg_source(const char *app_id, char repo[PKG_REPO_ID_MAX]) { return result(SC2(C3_pkg_source, app_id, repo)); }
int pkg_install_repo(const char *path, const char *id, const char *app, struct pkg_info *out)
{
    return result(SC4(C3_pkg_install_repo, path, id, app, out));
}
uint32_t pkg_generation(void) { long r = SC0(C3_pkg_generation); return r < 0 ? 0 : (uint32_t)r; }
