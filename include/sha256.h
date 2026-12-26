#pragma once
#include <stdint.h>
#include <stddef.h>

struct sha256 { uint32_t h[8]; uint64_t len; uint8_t buf[64]; };
void sha256_init(struct sha256 *s);
void sha256_update(struct sha256 *s, const void *data, size_t n);
void sha256_final(struct sha256 *s, uint8_t out[32]);

struct hmac_sha256 { struct sha256 inner, outer; };
void hmac_sha256_init(struct hmac_sha256 *h, const void *key, size_t keylen);
void hmac_sha256_update(struct hmac_sha256 *h, const void *data, size_t n);
void hmac_sha256_final(struct hmac_sha256 *h, uint8_t out[32]);

void pbkdf2_sha256(const char *password, const uint8_t *salt, size_t saltlen, uint32_t iterations, uint8_t out[32]);
