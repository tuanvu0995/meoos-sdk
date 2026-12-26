/* files.c - the file calls of include/vfs.h over a folder of the Mac, which is the preview's "/". Paths are
 * normalized before they are joined to it, so "..", however written, stays inside. Symbolic links that
 * someone put into the folder are followed. See docs/sdk-design.md, "Preview on the Mac". */
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <unistd.h>

/* As user/include/c3os.h declares them to programs; that header does not mix with the Mac's own. */
#define VPATH_MAX 128
#define VNAME_MAX 64
enum { VT_FILE = 1, VT_DIR = 2 };
enum { VE_NOENT = -2, VE_IO = -5, VE_BADF = -9, VE_NOMEM = -12, VE_ACCES = -13, VE_EXIST = -17, VE_NOTDIR = -20,
       VE_ISDIR = -21, VE_INVAL = -22, VE_MFILE = -24, VE_NOSPC = -28, VE_ROFS = -30, VE_NAMETOOLONG = -36,
       VE_NOTEMPTY = -39 };
enum { VO_READ = 1, VO_WRITE = 2, VO_CREAT = 4, VO_TRUNC = 8, VO_APPEND = 16 };
struct vstat {
    uint64_t size;
    int64_t  atime, mtime, ctime;
    uint32_t atime_ns, mtime_ns, ctime_ns;
    uint8_t  type;
    uint16_t uid, gid, mode;
};
struct vdirent { char name[VNAME_MAX]; uint64_t size; uint8_t type; uint16_t uid, gid, mode; };
_Static_assert(sizeof(struct vstat) == 56 && sizeof(struct vdirent) == 80, "layout shared with programs");

#define MAX_DIRS 16
#define DIR_FD 10000            /* descriptors of open folders start here */

static DIR *dirs[MAX_DIRS];
static char dir_paths[MAX_DIRS][1024];

static int fail(void)
{
    switch (errno) {
    case ENOENT: return VE_NOENT;
    case EBADF: return VE_BADF;
    case ENOMEM: return VE_NOMEM;
    case EPERM: case EACCES: return VE_ACCES;
    case EEXIST: return VE_EXIST;
    case ENOTDIR: return VE_NOTDIR;
    case EISDIR: return VE_ISDIR;
    case EINVAL: return VE_INVAL;
    case EMFILE: return VE_MFILE;
    case ENOSPC: return VE_NOSPC;
    case EROFS: return VE_ROFS;
    case ENAMETOOLONG: return VE_NAMETOOLONG;
    case ENOTEMPTY: return VE_NOTEMPTY;
    default: return VE_IO;
    }
}

/* The Mac path of a system path (relative ones start at "/") */
static bool host(const char *path, char *out, size_t size)
{
    const char *root = getenv("MEOAPP_PREVIEW_ROOT");
    char clean[VPATH_MAX] = "";
    size_t n = 0;
    if (!root || strlen(path) >= VPATH_MAX) { errno = ENAMETOOLONG; return false; }
    for (const char *p = path; *p;) {
        while (*p == '/') p++;
        size_t len = strcspn(p, "/");
        if (len == 2 && !memcmp(p, "..", 2)) {
            while (n && clean[--n] != '/') {}
        } else if (len && !(len == 1 && *p == '.')) {
            if (n + len + 2 > sizeof(clean)) { errno = ENAMETOOLONG; return false; }
            clean[n++] = '/';
            memcpy(clean + n, p, len);
            n += len;
        }
        clean[n] = 0;
        p += len;
    }
    return (size_t)snprintf(out, size, "%s%s", root, clean) < size;
}

#define HOST(path, name) char name[1024]; if (!host(path, name, sizeof(name))) return fail()

int vfs_getcwd(char *out, int max) { return (size_t)max < 2 ? VE_INVAL : (strcpy(out, "/"), 0); }

int vfs_open(const char *path, int flags)
{
    HOST(path, at);
    int f = flags & VO_WRITE ? (flags & VO_READ ? O_RDWR : O_WRONLY) : O_RDONLY;
    if (flags & VO_CREAT) f |= O_CREAT;
    if (flags & VO_TRUNC) f |= O_TRUNC;
    if (flags & VO_APPEND) f |= O_APPEND;
    int fd = open(at, f, 0644);
    return fd < 0 ? fail() : fd;
}

int vfs_create_new(const char *path)
{
    HOST(path, at);
    int fd = open(at, O_WRONLY | O_CREAT | O_EXCL, 0644);
    return fd < 0 ? fail() : fd;
}

int vfs_read(int fd, void *buf, uint32_t n) { ssize_t r = read(fd, buf, n); return r < 0 ? fail() : (int)r; }
int vfs_write(int fd, const void *buf, uint32_t n) { ssize_t r = write(fd, buf, n); return r < 0 ? fail() : (int)r; }
int vfs_fsync(int fd) { return fsync(fd) ? fail() : 0; }

int vfs_close(int fd)
{
    if (fd >= DIR_FD && fd < DIR_FD + MAX_DIRS && dirs[fd - DIR_FD]) {
        closedir(dirs[fd - DIR_FD]);
        dirs[fd - DIR_FD] = NULL;
        return 0;
    }
    return close(fd) ? fail() : 0;
}

static int stat_host(const char *at, struct vstat *out)
{
    struct stat s;
    if (stat(at, &s)) return fail();
    *out = (struct vstat){ .size = (uint64_t)s.st_size, .atime = s.st_atimespec.tv_sec, .mtime = s.st_mtimespec.tv_sec,
                           .ctime = s.st_ctimespec.tv_sec, .type = S_ISDIR(s.st_mode) ? VT_DIR : VT_FILE,
                           .mode = s.st_mode & 07777 };
    return 0;
}

int vfs_stat(const char *path, struct vstat *st)
{
    HOST(path, at);
    return stat_host(at, st);
}

int vfs_fstat(int fd, struct vstat *st)
{
    char at[1024];                      /* MAXPATHLEN, what F_GETPATH writes */
    if (fd >= DIR_FD && fd < DIR_FD + MAX_DIRS && dirs[fd - DIR_FD]) fd = dirfd(dirs[fd - DIR_FD]);
    return fcntl(fd, F_GETPATH, at) ? fail() : stat_host(at, st);
}

/* there are no symbolic links of MeoOS here: the real path is the path, cleaned, if it exists */
int vfs_real_path(const char *path, char *out, int max, int for_write)
{
    (void)for_write;
    HOST(path, at);
    struct stat s;
    if (stat(at, &s)) return fail();
    const char *inside = at + strlen(getenv("MEOAPP_PREVIEW_ROOT"));
    if (!*inside) inside = "/";
    size_t n = strlen(inside) + 1;
    if (max < 0 || n > (size_t)max) return VE_NAMETOOLONG;
    memcpy(out, inside, n);
    return (int)n;
}

int vfs_fchown(int fd, uint16_t uid, uint16_t gid) { (void)fd; (void)uid; (void)gid; return VE_ACCES; }
int vfs_fchmod(int fd, uint16_t mode) { return fchmod(fd, mode & 0777) ? fail() : 0; }

int vfs_opendir(const char *path)
{
    HOST(path, at);
    for (int i = 0; i < MAX_DIRS; i++) {
        if (dirs[i]) continue;
        if (!(dirs[i] = opendir(at))) return fail();
        strlcpy(dir_paths[i], at, sizeof(dir_paths[i]));
        return DIR_FD + i;
    }
    return VE_MFILE;
}

int vfs_readdir(int fd, struct vdirent *de)
{
    if (fd < DIR_FD || fd >= DIR_FD + MAX_DIRS || !dirs[fd - DIR_FD]) return VE_BADF;
    for (struct dirent *e; (e = readdir(dirs[fd - DIR_FD]));) {
        if (!strcmp(e->d_name, ".") || !strcmp(e->d_name, "..") || strlen(e->d_name) >= VNAME_MAX) continue;
        char at[2048];
        struct vstat s;
        snprintf(at, sizeof(at), "%s/%s", dir_paths[fd - DIR_FD], e->d_name);
        if (stat_host(at, &s)) continue;
        *de = (struct vdirent){ .size = s.size, .type = s.type, .mode = s.mode };
        strlcpy(de->name, e->d_name, sizeof(de->name));
        return 1;
    }
    return 0;
}

int vfs_mkdir(const char *path) { HOST(path, at); return mkdir(at, 0755) ? fail() : 0; }
int vfs_remove(const char *path) { HOST(path, at); return remove(at) ? fail() : 0; }

int vfs_rename(const char *from, const char *to)
{
    HOST(from, a);
    HOST(to, b);
    return rename(a, b) ? fail() : 0;
}

int vfs_chmod(const char *path, uint16_t mode) { HOST(path, at); return chmod(at, mode & 0777) ? fail() : 0; }

/* not stood in for: no accounts and no trash */
int vfs_chown(const char *path, uint16_t uid, uint16_t gid) { return VE_ACCES; }
int vfs_trash(const char *path) { return VE_ACCES; }

int vfs_statfs(uint32_t *block_size, uint64_t *blocks, uint64_t *used)
{
    HOST("/", at);
    struct statfs s;
    if (statfs(at, &s)) return fail();
    *block_size = s.f_bsize;
    *blocks = s.f_blocks;
    *used = s.f_blocks - s.f_bfree;
    return 0;
}

const char *vfs_strerror(int err)
{
    static const struct { int e; const char *text; } all[] = {
        { VE_NOENT, "no such file or folder" }, { VE_IO, "input/output error" }, { VE_ACCES, "permission denied" },
        { VE_EXIST, "already exists" }, { VE_NOTDIR, "not a folder" }, { VE_ISDIR, "is a folder" },
        { VE_INVAL, "invalid argument" }, { VE_NOSPC, "no space left" }, { VE_NOTEMPTY, "folder not empty" },
        { VE_NAMETOOLONG, "name too long" },
    };
    for (size_t i = 0; i < sizeof(all) / sizeof(all[0]); i++) if (all[i].e == err) return all[i].text;
    return "file error";
}
