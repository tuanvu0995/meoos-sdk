/* clone() for user/lib/thread.c (x86-64): the new thread starts on its own stack, so what it calls is put there. */
#include <stdint.h>

long __c3_clone(long flags, void *stack_top, uint32_t *tid, void *tls, void (*run)(void *), void *arg)
{
    uint64_t *sp = (uint64_t *)((uintptr_t)stack_top & ~(uintptr_t)15) - 2;
    sp[0] = (uint64_t)(uintptr_t)run;
    sp[1] = (uint64_t)(uintptr_t)arg;
    register long r10 __asm__("r10") = (long)tid;   /* child_tid: cleared when the thread ends */
    register long r8 __asm__("r8") = (long)tls;
    long ret;
    __asm__ volatile("syscall\n\t"
                     "testq %%rax, %%rax\n\t"
                     "jnz 1f\n\t"
                     "popq %%rax\n\t"
                     "popq %%rdi\n\t"
                     "xorl %%ebp, %%ebp\n\t"
                     "callq *%%rax\n\t"
                     "ud2\n"
                     "1:"
                     : "=a"(ret) : "a"(56l), "D"(flags), "S"(sp), "d"(tid), "r"(r10), "r"(r8)
                     : "rcx", "r11", "memory");
    return ret;
}
