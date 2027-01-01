/* c3sys.h - the raw system call, for the C library and for code that wants no library at all.
 * Numbers and structures are in c3os_syscall.h. The architecture-specific parts of the user side are
 * user/arch/<arch>/c3sys_arch.h and crt0.S. */
#pragma once
#include <stdint.h>
#include "c3os_syscall.h"

#include "c3sys_arch.h"     /* user/arch/<arch>/: c3_syscall(nr, a0..a5) and c3_counter() */

#define SC0(nr)                   c3_syscall(nr, 0, 0, 0, 0, 0, 0)
#define SC1(nr, a)                c3_syscall(nr, (long)(a), 0, 0, 0, 0, 0)
#define SC2(nr, a, b)             c3_syscall(nr, (long)(a), (long)(b), 0, 0, 0, 0)
#define SC3(nr, a, b, c)          c3_syscall(nr, (long)(a), (long)(b), (long)(c), 0, 0, 0)
#define SC4(nr, a, b, c, d)       c3_syscall(nr, (long)(a), (long)(b), (long)(c), (long)(d), 0, 0)
#define SC5(nr, a, b, c, d, e)    c3_syscall(nr, (long)(a), (long)(b), (long)(c), (long)(d), (long)(e), 0)
#define SC6(nr, a, b, c, d, e, f) c3_syscall(nr, (long)(a), (long)(b), (long)(c), (long)(d), (long)(e), (long)(f))

static inline const struct c3_syspage *c3_sys(void) { return (const struct c3_syspage *)C3_SYSPAGE; }
