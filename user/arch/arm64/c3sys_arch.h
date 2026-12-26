/* c3sys_arch.h (ARM64) - the two things of the user side that are instructions of the CPU: the system call
 * and the counter read. Included by user/include/c3sys.h; each architecture has its own file of this name in
 * user/arch/<arch>/, found through the include path (user/user.mk). */
#pragma once
#include <stdint.h>
#include "abi.h"

/* svc #0: number in x8, arguments in x0-x5, result in x0 */
static inline long c3_syscall(long nr, long a0, long a1, long a2, long a3, long a4, long a5)
{
    register long x8 __asm__("x8") = nr;
    register long x0 __asm__("x0") = a0;
    register long x1 __asm__("x1") = a1;
    register long x2 __asm__("x2") = a2;
    register long x3 __asm__("x3") = a3;
    register long x4 __asm__("x4") = a4;
    register long x5 __asm__("x5") = a5;
    __asm__ volatile("svc #0" : "+r"(x0) : "r"(x8), "r"(x1), "r"(x2), "r"(x3), "r"(x4), "r"(x5) : "memory");
    return x0;
}
/* The CPU counter: the time without asking the kernel */
static inline uint64_t c3_counter(void)
{
    uint64_t v;
    __asm__ volatile("isb\n\tmrs %0, cntvct_el0" : "=r"(v));    /* not ahead of the reads before it */
    return v;
}
