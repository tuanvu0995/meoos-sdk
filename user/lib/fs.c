/* Files: the vfs_* calls of c3os.h over the Linux-style system calls */
#include "c3os.h"
#include "c3sys.h"
#include "c3thread.h"

#define AT_FDCWD (-100)
#define AT_REMOVEDIR 0x200
enum { O_CREAT = 0100, O_EXCL = 0200, O_TRUNC = 01000, O_APPEND = 02000, O_DIRECTORY = ABI_O_DIRECTORY, O_NOFOLLOW = ABI_O_NOFOLLOW };

static int open_flags(int flags)
{
    int acc = (flags & VO_READ) && (flags & VO_WRITE) ? 2 : (flags & VO_WRITE) ? 1 : 0;
    return acc | ((flags & VO_CREAT) ? O_CREAT : 0) | ((flags & VO_EXCL) ? O_EXCL : 0) |
           ((flags & VO_TRUNC) ? O_TRUNC : 0) | ((flags & VO_APPEND) ? O_APPEND : 0);
}

int vfs_open(const char *path, int flags) { return (int)SC4(SYS_openat, AT_FDCWD, path, open_flags(flags), 0644); }
int vfs_open_nofollow(const char *path, int flags)
{
    return (int)SC4(SYS_openat, AT_FDCWD, path, open_flags(flags) | O_NOFOLLOW, 0644);
}

int vfs_read(int fd, void *buf, uint32_t n)        { return (int)SC3(SYS_read, fd, buf, n); }
int vfs_write(int fd, const void *buf, uint32_t n) { return (int)SC3(SYS_write, fd, buf, n); }
int64_t vfs_seek(int fd, int64_t off, int whence)  { return SC3(SYS_lseek, fd, off, whence); }
/* POSIX names with 64-bit offsets: what the Rust side binds, independent of the kernel's vfs_* names */
int64_t lseek(int fd, int64_t off, int whence)     { return SC3(SYS_lseek, fd, off, whence); }
int fsync(int fd)                                  { return (int)SC1(SYS_fsync, fd); }
int fdatasync(int fd)                              { return (int)SC1(SYS_fdatasync, fd); }
int vfs_mkdir(const char *path)                    { return (int)SC3(SYS_mkdirat, AT_FDCWD, path, 0755); }
int vfs_chmod(const char *path, uint16_t mode)     { return (int)SC3(SYS_fchmodat, AT_FDCWD, path, mode); }
int vfs_chown(const char *path, uint16_t uid, uint16_t gid) { return (int)SC4(SYS_fchownat, AT_FDCWD, path, uid, gid); }
int vfs_rename(const char *from, const char *to)   { return (int)SC4(SYS_renameat, AT_FDCWD, from, AT_FDCWD, to); }
int vfs_link(const char *from, const char *to)     { return (int)SC5(SYS_linkat, AT_FDCWD, from, AT_FDCWD, to, 0); }
int vfs_symlink(const char *target, const char *path) { return (int)SC3(SYS_symlinkat, target, AT_FDCWD, path); }
/* A file or an empty folder, as the kernel's vfs_remove(); unlinkat() takes one of the two at a time */
int vfs_remove(const char *path)
{
    int r = (int)SC3(SYS_unlinkat, AT_FDCWD, path, 0);
    return r == -C3_EISDIR ? (int)SC3(SYS_unlinkat, AT_FDCWD, path, AT_REMOVEDIR) : r;
}
int vfs_trash(const char *path)                    { return (int)SC1(C3_trash, path); }
/* Creates an empty file; VE_EXIST when the name is taken (O_EXCL), so nothing is ever replaced */
int vfs_create_new(const char *path)
{
    enum { O_WRONLY_EXCL = 1 | O_CREAT | 0200 };
    long fd = SC4(SYS_openat, AT_FDCWD, path, O_WRONLY_EXCL, 0644);
    if (fd < 0) return (int)fd;
    return (int)SC1(SYS_close, fd);
}
/* A new file (folder) that only its owner can use, from the moment it exists; VE_EXIST when the name is taken */
int vfs_create_private(const char *path)
{
    enum { O_WRONLY_EXCL = 1 | O_CREAT | 0200 };
    long fd = SC4(SYS_openat, AT_FDCWD, path, O_WRONLY_EXCL, 0600);
    if (fd < 0) return (int)fd;
    return (int)SC1(SYS_close, fd);
}
int vfs_mkdir_private(const char *path)            { return (int)SC3(SYS_mkdirat, AT_FDCWD, path, 0700); }
int vfs_chdir(const char *path)                    { return (int)SC1(SYS_chdir, path); }
int vfs_getcwd(char *buf, int max)                 { return (int)SC2(SYS_getcwd, buf, max); }

#define AT_SYMLINK_NOFOLLOW 0x100
#define AT_EMPTY_PATH       0x1000     /* an empty path: the open file `dirfd` itself */

static int stat_at_ino(int dirfd, const char *path, int flags, struct vstat *st, uint64_t *ino)
{
    struct linux_stat ls;
    long r = SC4(SYS_newfstatat, dirfd, path, &ls, flags);
    if (r < 0) return (int)r;
    st->size = (uint64_t)ls.size;
    st->atime = ls.atime; st->atime_ns = (uint32_t)ls.atime_ns;
    st->mtime = ls.mtime; st->mtime_ns = (uint32_t)ls.mtime_ns;
    st->ctime = ls.ctime; st->ctime_ns = (uint32_t)ls.ctime_ns;
    st->type = (ls.mode & 0170000) == 0040000 ? VT_DIR : (ls.mode & 0170000) == 0020000 ? VT_DEV :
               (ls.mode & 0170000) == 0120000 ? VT_LINK : (ls.mode & 0170000) == 0010000 ? VT_FIFO :
               (ls.mode & 0170000) == 0140000 ? VT_SOCK : VT_FILE;
    st->uid = (uint16_t)ls.uid; st->gid = (uint16_t)ls.gid; st->mode = (uint16_t)(ls.mode & 07777);
    st->nlink = (uint32_t)ls.nlink;
    if (ino) *ino = ls.ino;
    return 0;
}

static int stat_at(int dirfd, const char *path, int flags, struct vstat *st) { return stat_at_ino(dirfd, path, flags, st, 0); }

int vfs_stat(const char *path, struct vstat *st)
{
    return stat_at(AT_FDCWD, path, AT_SYMLINK_NOFOLLOW, st);        /* a link itself, not what it names */
}

int vfs_fstat(int fd, struct vstat *st)
{
    return stat_at(fd, "", AT_EMPTY_PATH, st);
}

/* As vfs_fstat(), with the file's number: two open files with one number are one file (there is one volume) */
int vfs_fstat_ino(int fd, struct vstat *st, uint64_t *ino) { return stat_at_ino(fd, "", AT_EMPTY_PATH, st, ino); }

int vfs_stat_follow(const char *path, struct vstat *st) { return stat_at(AT_FDCWD, path, 0, st); }

int vfs_fchown(int fd, uint16_t uid, uint16_t gid) { return (int)SC3(55 /* fchown */, fd, uid, gid); }
int vfs_fchmod(int fd, uint16_t mode) { return (int)SC2(52 /* fchmod */, fd, mode); }

int vfs_link_text_at(int dir, const char *name, char *buf, int max)
{
    if (max < 1) return -C3_EINVAL;
    long n = SC4(SYS_readlinkat, dir, name, buf, max - 1);
    if (n < 0) return (int)n;
    buf[n] = 0;
    return (int)n;
}
int vfs_link_text(const char *path, char *buf, int max) { return vfs_link_text_at(AT_FDCWD, path, buf, max); }

int vfs_real_path(const char *path, char *out, int max, int for_write)
{
    return (int)SC4(C3_realpath, path, out, max, for_write ? C3_REALPATH_WRITE : 0);
}

/* A name a folder descriptor takes: one of an entry, nothing that leads elsewhere */
static int one_name(const char *name)
{
    if (!name[0] || !strcmp(name, ".") || !strcmp(name, "..")) return 0;
    for (const char *s = name; *s; s++) if (*s == '/') return 0;
    return 1;
}

int vfs_folder_open(const char *path)
{
    struct { uint64_t flags, mode, resolve; } how = { O_DIRECTORY, 0, 4 /* RESOLVE_NO_SYMLINKS */ };
    return (int)SC4(SYS_openat2, AT_FDCWD, path, &how, sizeof(how));
}
int vfs_folder_open_at(int dir, const char *name)
{
    return one_name(name) ? (int)SC4(SYS_openat, dir, name, O_DIRECTORY | O_NOFOLLOW, 0) : -C3_EINVAL;
}
int vfs_folder_again(int dir) { return (int)SC4(SYS_openat, dir, ".", O_DIRECTORY, 0); }
int vfs_open_at(int dir, const char *name, int flags)
{
    return one_name(name) ? (int)SC4(SYS_openat, dir, name, open_flags(flags) | O_NOFOLLOW, 0644) : -C3_EINVAL;
}
int vfs_stat_at(int dir, const char *name, struct vstat *st)
{
    return one_name(name) ? stat_at(dir, name, AT_SYMLINK_NOFOLLOW, st) : -C3_EINVAL;
}
int vfs_mkdir_at(int dir, const char *name)
{
    return one_name(name) ? (int)SC3(SYS_mkdirat, dir, name, 0755) : -C3_EINVAL;
}
int vfs_symlink_at(const char *target, int dir, const char *name)
{
    return one_name(name) ? (int)SC3(SYS_symlinkat, target, dir, name) : -C3_EINVAL;
}
int vfs_remove_at(int dir, const char *name, int is_dir)
{
    return one_name(name) ? (int)SC3(SYS_unlinkat, dir, name, is_dir ? AT_REMOVEDIR : 0) : -C3_EINVAL;
}
int vfs_rename_at(int dir, const char *name, int to_dir, const char *to_name)
{
    return one_name(name) && one_name(to_name) ? (int)SC4(SYS_renameat, dir, name, to_dir, to_name) : -C3_EINVAL;
}
int vfs_folder_read(int dir, struct vdirent *entries, int max) { return (int)SC3(C3_readdir2, dir, entries, max); }

int vfs_statfs_at(const char *path, uint32_t *block_size, uint64_t *blocks, uint64_t *used)
{
    int64_t s[15];
    long r = SC2(SYS_statfs, path, s);
    if (r < 0) return (int)r;
    *block_size = (uint32_t)s[1]; *blocks = (uint64_t)s[2]; *used = (uint64_t)(s[2] - s[3]);
    return 0;
}

int vfs_statfs(uint32_t *block_size, uint64_t *blocks, uint64_t *used) { return vfs_statfs_at("/", block_size, blocks, used); }

/* Directories are read 16 entries per system call, sizes and modes included */
#define DIR_SLOTS 4
#define DIR_BATCH 16
static struct dirbuf { int fd; int n, pos; struct vdirent e[DIR_BATCH]; } *dirs[DIR_SLOTS];
static struct c3_mutex dirs_lock;       /* threads share the table */

int vfs_opendir(const char *path)
{
    int fd = (int)SC4(SYS_openat, AT_FDCWD, path, O_DIRECTORY | O_NOFOLLOW, 0);
    if (fd < 0) return fd;
    c3_mutex_lock(&dirs_lock);
    for (int i = 0; i < DIR_SLOTS; i++) {
        if (dirs[i] && dirs[i]->fd >= 0) continue;
        if (!dirs[i]) dirs[i] = malloc(sizeof(struct dirbuf));
        if (!dirs[i]) break;
        dirs[i]->fd = fd; dirs[i]->n = dirs[i]->pos = 0;
        c3_mutex_unlock(&dirs_lock);
        return fd;
    }
    c3_mutex_unlock(&dirs_lock);
    SC1(SYS_close, fd);
    return -C3_EMFILE;
}

static int next_entry(int fd, struct vdirent *de)
{
    for (int i = 0; i < DIR_SLOTS; i++) {
        struct dirbuf *d = dirs[i];
        if (!d || d->fd != fd) continue;
        if (d->pos >= d->n) {
            long r = SC3(C3_readdir2, fd, d->e, DIR_BATCH);
            if (r <= 0) return (int)r;
            d->n = (int)r; d->pos = 0;
        }
        *de = d->e[d->pos++];
        return 1;
    }
    return -C3_EBADF;
}

int vfs_readdir(int fd, struct vdirent *de)
{
    c3_mutex_lock(&dirs_lock);
    int r = next_entry(fd, de);
    c3_mutex_unlock(&dirs_lock);
    return r;
}

int vfs_close(int fd)
{
    c3_mutex_lock(&dirs_lock);
    for (int i = 0; i < DIR_SLOTS; i++) if (dirs[i] && dirs[i]->fd == fd) dirs[i]->fd = -1;
    c3_mutex_unlock(&dirs_lock);
    return (int)SC1(SYS_close, fd);
}

int vfs_fsync(int fd) { return (int)SC1(SYS_fsync, fd); }
int vfs_sync(void)    { return (int)SC0(SYS_sync); }

static int put_file(const char *path, const void *data, int len, int flags)
{
    int fd = vfs_open(path, flags);
    if (fd < 0) return fd;
    int r = len ? vfs_write(fd, data, (uint32_t)len) : 0;
    int c = vfs_close(fd);
    return r < 0 ? r : c < 0 ? c : r;
}

int file_write(const char *path, const void *data, int len)  { return put_file(path, data, len, VO_WRITE | VO_CREAT | VO_TRUNC); }
int file_append(const char *path, const void *data, int len) { return put_file(path, data, len, VO_WRITE | VO_CREAT | VO_APPEND); }

int file_read(const char *path, void *buf, int max)
{
    int fd = vfs_open(path, VO_READ);
    if (fd < 0) return fd;
    int total = 0;
    while (total < max) {
        int r = vfs_read(fd, (char *)buf + total, (uint32_t)(max - total));
        if (r < 0) { vfs_close(fd); return r; }
        if (r == 0) break;
        total += r;
    }
    vfs_close(fd);
    return total;
}

const char *vfs_strerror(int err)
{
    switch (-err) {
    case C3_EPERM: return "Operation not permitted";
    case C3_ENOENT: return "No such file or directory";
    case C3_EIO: return "Input/output error";
    case C3_EBADF: return "Bad file descriptor";
    case C3_ECHILD: return "No child processes";
    case C3_EPIPE: return "Broken pipe";
    case C3_ENOMEM: return "Cannot allocate memory";
    case C3_EACCES: return "Permission denied";
    case C3_EFAULT: return "Bad address";
    case C3_EEXIST: return "File exists";
    case C3_ENODEV: return "No such device";
    case C3_ENOTDIR: return "Not a directory";
    case C3_EISDIR: return "Is a directory";
    case C3_EINVAL: return "Invalid argument";
    case C3_EMFILE: return "Too many open files";
    case 27: return "File too large";
    case C3_ENOSPC: return "No space left on device";
    case 30: return "Read-only file system";
    case C3_ENAMETOOLONG: return "File name too long";
    case C3_ENOSYS: return "Function not implemented";
    case 39: return "Directory not empty";
    case C3_ELOOP: return "Too many levels of symbolic links";
    case C3_EXDEV: return "Cross-device link";
    case 131: return "Filesystem needs repair";
    case 117: return "Filesystem is corrupted";
    case 75: return "Value too large";
    case 84: return "Filesystem is corrupted";
    default: return "Unknown error";
    }
}
