/* Lets sources shared with the kernel (lib/string.c, lib/printf.c, the drawing library) build for user space */
#pragma once
#include "c3os.h"
typedef void (*putc_fn)(void *ctx, char c);
void kvfmt(putc_fn put, void *ctx, const char *fmt, va_list ap);
