/* The Linux ABI of this architecture, as far as it differs between architectures: the kernel and the programs
 * (user/lib) both include it. AArch64 uses Linux's "generic" numbers and layouts, which are also the ones the
 * kernel works with (include/c3os_syscall.h), so nothing is translated here. */
#pragma once
#include <stdint.h>

#define C3_SYSPAGE       0x13f000000ull     /* struct c3_syspage (c3os_syscall.h) */

/* open() flags that are not the same everywhere */
#define ABI_O_DIRECTORY  040000
#define ABI_O_NOFOLLOW   0100000
#define ABI_O_LARGEFILE  0400000

/* clone(): which argument is which */
#define ABI_CLONE_ARG_TLS   3
#define ABI_CLONE_ARG_CTID  4

/* struct stat (128 bytes) */
struct linux_stat {
    uint64_t dev, ino; uint32_t mode, nlink, uid, gid; uint64_t rdev, pad1; int64_t size; int32_t blksize, pad2;
    int64_t blocks, atime, atime_ns, mtime, mtime_ns, ctime, ctime_ns; uint32_t unused[2];
};

/* struct epoll_event */
struct linux_epoll_event { uint32_t events, pad; uint64_t data; };

/* A system call number as a program passes it, and the kernel's number for it */
static inline long abi_from_native(long nr) { return nr; }
static inline long abi_to_native(long nr) { return nr; }
