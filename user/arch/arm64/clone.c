/* clone() for user/lib/thread.c (AArch64): the new thread starts on its own stack, so what it calls is put there. */
#include <stdint.h>

long __c3_clone(long flags, void *stack_top, uint32_t *tid, void *tls, void (*run)(void *), void *arg)
{
    uint64_t *sp = (uint64_t *)((uintptr_t)stack_top & ~(uintptr_t)15) - 2;
    sp[0] = (uint64_t)(uintptr_t)run;
    sp[1] = (uint64_t)(uintptr_t)arg;
    register long x8 __asm__("x8") = 220;           /* SYS_clone */
    register long x0 __asm__("x0") = flags;
    register long x1 __asm__("x1") = (long)sp;
    register long x2 __asm__("x2") = (long)tid;     /* parent_tid */
    register long x3 __asm__("x3") = (long)tls;
    register long x4 __asm__("x4") = (long)tid;     /* child_tid: cleared when the thread ends */
    __asm__ volatile("svc #0\n\t"
                     "cbnz x0, 1f\n\t"
                     "ldp x9, x0, [sp], #16\n\t"
                     "mov x29, #0\n\t"
                     "blr x9\n\t"
                     "brk #0\n"
                     "1:"
                     : "+r"(x0) : "r"(x8), "r"(x1), "r"(x2), "r"(x3), "r"(x4) : "memory", "x9", "x30");
    return x0;
}
