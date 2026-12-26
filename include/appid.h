/* What an app id is: the one rule for the package installer, the sandbox and the firewall's rule file. */
#pragma once
#include <stdbool.h>
#include <stddef.h>

#define APP_ID_MAX 32                   /* bytes of an id, with its end */

/* 1 to 31 of a-z, 0-9 and '-', not starting with '-'. It may start with a digit, and be digits only. */
static inline bool app_id_ok(const char *id)
{
    size_t n = 0;
    if (!id || id[0] == '-') return false;
    for (; n < APP_ID_MAX && id[n]; n++) {
        char c = id[n];
        if (!((c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '-')) return false;
    }
    return n > 0 && n < APP_ID_MAX;
}
