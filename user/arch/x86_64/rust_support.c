/* What the Rust libraries of the hard-float target (arch.mk, USER_HF_RUST_TARGET) expect of a C library beyond
 * what libc3 has for every program. */
#include <stddef.h>

int bcmp(const void *a, const void *b, size_t n);
_Noreturn void _Unwind_Resume(void *exception);

int memcmp(const void *a, const void *b, size_t n);

/* The compiler turns a memcmp that is only compared with zero into bcmp on Linux targets */
int bcmp(const void *a, const void *b, size_t n) { return memcmp(a, b, n); }

/* The target's precompiled core and alloc were built to unwind. Programs are built with panic="abort" and their
 * panic handler ends the process, so no unwinding ever starts and this is never reached. */
_Noreturn void _Unwind_Resume(void *exception)
{
    (void)exception;
    __builtin_trap();
}

/* The same libraries name a personality routine in their unwinding tables; a program that pulls in such a part
 * (a decoder's arithmetic does) needs the symbol. Never called, for the same reason. */
void rust_eh_personality(void);
void rust_eh_personality(void) { __builtin_trap(); }
