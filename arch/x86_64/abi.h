/* The Linux ABI of x86-64, as far as it differs between architectures: the kernel and the programs (user/lib)
 * both include it. Programs pass x86-64 system call numbers; the kernel works with the "generic" numbers
 * (include/c3os_syscall.h) and translates at the entry, so that the handlers and the restriction levels are the
 * same on every architecture. MeoOS's own calls (0x1000 and up) are not translated. */
#pragma once
#include <stdint.h>

#define C3_SYSPAGE       0x3f400000ull      /* struct c3_syspage (c3os_syscall.h) */

/* open() flags that are not the same everywhere */
#define ABI_O_DIRECTORY  0200000
#define ABI_O_NOFOLLOW   0400000
#define ABI_O_LARGEFILE  0100000

/* clone(): which argument is which (x86-64 has the child's id before the thread pointer) */
#define ABI_CLONE_ARG_TLS   4
#define ABI_CLONE_ARG_CTID  3

/* struct stat (144 bytes) */
struct linux_stat {
    uint64_t dev, ino, nlink; uint32_t mode, uid, gid, pad1; uint64_t rdev; int64_t size, blksize, blocks;
    int64_t atime, atime_ns, mtime, mtime_ns, ctime, ctime_ns, unused[3];
};

/* struct epoll_event: packed on x86-64 only */
struct linux_epoll_event { uint32_t events; uint64_t data; } __attribute__((packed));

/* The one table of the calls the kernel has: X(generic number, x86-64 number) */
#define ABI_SYSCALLS(X) \
    X(17, 79)   X(19, 290)  X(20, 291)  X(21, 233)  X(22, 281)  X(23, 32)   X(24, 292)  X(25, 72)   \
    X(26, 294)  X(27, 254)  X(28, 255)  X(29, 16)   X(32, 73)   X(33, 259)  X(34, 258)  X(35, 263)  X(36, 266)  X(37, 265)  X(38, 264)  \
    X(43, 137)  X(44, 138)  X(46, 77)   X(47, 285)  X(48, 269)  X(49, 80)   X(50, 81)   X(52, 91)   X(53, 268)  X(54, 260)  X(55, 93)   \
    X(56, 257)  X(57, 3)    X(59, 293)  X(61, 217)  X(62, 8)    X(63, 0)    X(64, 1)    X(65, 19)   \
    X(66, 20)   X(67, 17)   X(68, 18)   X(69, 295)  X(70, 296)  X(71, 40)   X(72, 270)  X(73, 271)  X(78, 267)  X(79, 262)  X(80, 5)    \
    X(81, 162)  X(82, 74)   X(83, 75)   X(85, 283)  X(86, 286)  X(87, 287)  X(88, 280)  X(93, 60)   X(94, 231)  \
    X(96, 218)  X(98, 202)  X(99, 273)  X(101, 35)  X(113, 228) X(114, 229) X(115, 230) X(118, 142) \
    X(119, 144) X(120, 145) X(121, 143) X(122, 203) X(123, 204) X(124, 24)  X(125, 146) X(126, 147) \
    X(129, 62)  X(130, 200) X(131, 234) X(132, 131) X(133, 130) X(134, 13)  X(135, 14)  X(136, 127) \
    X(137, 128) X(139, 15)  X(140, 141) X(141, 140) X(154, 109) X(155, 121) X(157, 112) X(160, 63)  X(163, 97)  X(165, 98)  X(166, 95)  \
    X(167, 157) X(169, 96)  X(172, 39)  X(173, 110) X(174, 102) X(175, 107) X(176, 104) X(177, 108) \
    X(178, 186) X(179, 99)  X(198, 41)  X(199, 53)  X(200, 49)  X(201, 50)  X(202, 43)  X(203, 42)  \
    X(204, 51)  X(205, 52)  X(206, 44)  X(207, 45)  X(208, 54)  X(209, 55)  X(210, 48)  X(211, 46)  \
    X(212, 47)  X(214, 12)  X(215, 11)  X(216, 25)  X(220, 56)  X(221, 59)  X(222, 9)   X(226, 10)  X(227, 26)  \
    X(233, 28)  X(242, 288) X(243, 299) X(260, 61)  X(261, 302) X(269, 307) X(274, 314) X(275, 315) X(276, 316) \
    X(278, 318) X(279, 319) X(285, 326) X(291, 332) \
    X(436, 436) X(437, 437) X(452, 452)

/* A number that stands for no call: it names the one that was asked for in the kernel's log */
#define ABI_UNKNOWN (1l << 32)

/* The kernel's number for the number a program passed */
static inline long abi_from_native(long nr)
{
    if ((unsigned long)nr >= 0x1000) return nr;
    switch (nr) {
#define ABI_CASE(generic, native) case native: return generic;
    ABI_SYSCALLS(ABI_CASE)
#undef ABI_CASE
    default: return ABI_UNKNOWN | (uint32_t)nr;
    }
}

/* The number a program passes for one of the kernel's (the C library; a constant folds away) */
__attribute__((always_inline)) static inline long abi_to_native(long nr)
{
    if ((unsigned long)nr >= 0x1000) return nr;
    switch (nr) {
#define ABI_CASE(generic, native) case generic: return native;
    ABI_SYSCALLS(ABI_CASE)
#undef ABI_CASE
    default: return ABI_UNKNOWN | (uint32_t)nr;    /* the kernel says which, and ENOSYS */
    }
}
