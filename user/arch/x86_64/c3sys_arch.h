/* c3sys_arch.h (amd64) - the two things of the user side that are instructions of the CPU: the system call
 * and the counter read. Included by user/include/c3sys.h. */
#pragma once
#include <stdint.h>
#include "abi.h"

/* syscall: number in rax, arguments in rdi rsi rdx r10 r8 r9, result in rax; rcx and r11 are destroyed. nr is
 * the kernel's number (c3os_syscall.h); the program passes x86-64's (abi.h). */
__attribute__((always_inline)) static inline long c3_syscall(long nr, long a0, long a1, long a2, long a3, long a4, long a5)
{
    register long r10 __asm__("r10") = a3;
    register long r8 __asm__("r8") = a4;
    register long r9 __asm__("r9") = a5;
    long ret;
    __asm__ volatile("syscall" : "=a"(ret) : "a"(abi_to_native(nr)), "D"(a0), "S"(a1), "d"(a2), "r"(r10), "r"(r8), "r"(r9)
                     : "rcx", "r11", "memory");
    return ret;
}
/* The CPU counter: the time without asking the kernel */
static inline uint64_t c3_counter(void)
{
    uint32_t lo, hi;
    __asm__ volatile("lfence\n\trdtsc" : "=a"(lo), "=d"(hi));      /* not ahead of the reads before it */
    return ((uint64_t)hi << 32) | lo;
}
