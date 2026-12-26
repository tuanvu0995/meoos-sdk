/* The rule of a helper program's name (docs/helpers.md), for everyone who has to judge one: the process layer
 * (proc/helper.c), the package format (kernel/pkg_format.c) and the jit declaration (kernel/sandbox_core.c, which
 * is also built into the C library of apps). */
#pragma once
#include <stdbool.h>
#include <stddef.h>

/* Letters, digits, '-' and '_', 1 to 31 characters, the first a letter or a digit; no dot. s need not end after
 * its n bytes. */
static inline bool helper_name_rule(const char *s, size_t n)
{
    if (!n || n > 31) return false;
    for (size_t i = 0; i < n; i++) {
        char c = s[i];
        bool plain = (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9');
        if (!plain && (!i || (c != '-' && c != '_'))) return false;
    }
    return true;
}
