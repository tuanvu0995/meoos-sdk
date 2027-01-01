/* MD5 (RFC 1321), for HTTP Digest authentication (docs/sharing.md): what Finder, Explorer and browsers speak.
 * Not a secure hash: do not use it for anything else. */
#pragma once
#include <stddef.h>
#include <stdint.h>

/* The digest of n bytes as 32 lower-case hexadecimal digits and a 0. */
void md5_hex(const void *data, size_t n, char out[33]);
