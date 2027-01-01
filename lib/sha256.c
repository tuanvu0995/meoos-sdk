/* SHA-256, HMAC-SHA256 and PBKDF2 (FIPS 180-4, RFC 2104, RFC 8018) */
#include "kernel.h"
#include "sha256.h"
#include "sha256_block.h"
#include "monocypher.h"     /* crypto_wipe() */

void sha256_init(struct sha256 *s)
{
    static const uint32_t iv[8] = SHA256_IV;
    memcpy(s->h, iv, sizeof(iv));
    s->len = 0;
}

void sha256_update(struct sha256 *s, const void *data, size_t n)
{
    const uint8_t *p = data;
    size_t fill = (size_t)(s->len & 63);
    s->len += n;
    while (n) {
        size_t take = 64 - fill < n ? 64 - fill : n;
        memcpy(s->buf + fill, p, take);
        fill += take; p += take; n -= take;
        if (fill == 64) { sha256_block(s->h, s->buf); fill = 0; }
    }
}

void sha256_final(struct sha256 *s, uint8_t out[32])
{
    uint64_t bits = s->len * 8;
    uint8_t pad[72] = { 0x80 };
    size_t fill = (size_t)(s->len & 63);
    size_t padlen = (fill < 56 ? 56 : 120) - fill;
    for (int i = 0; i < 8; i++) pad[padlen + i] = (uint8_t)(bits >> (56 - 8 * i));
    sha256_update(s, pad, padlen + 8);
    for (int i = 0; i < 8; i++) {
        out[4 * i] = (uint8_t)(s->h[i] >> 24); out[4 * i + 1] = (uint8_t)(s->h[i] >> 16);
        out[4 * i + 2] = (uint8_t)(s->h[i] >> 8); out[4 * i + 3] = (uint8_t)s->h[i];
    }
}

void hmac_sha256_init(struct hmac_sha256 *h, const void *key, size_t keylen)
{
    uint8_t k[64] = { 0 }, pad[64];
    if (keylen > 64) {
        struct sha256 s;
        sha256_init(&s); sha256_update(&s, key, keylen); sha256_final(&s, k);
    } else {
        memcpy(k, key, keylen);
    }
    for (int i = 0; i < 64; i++) pad[i] = k[i] ^ 0x36;
    sha256_init(&h->inner); sha256_update(&h->inner, pad, 64);
    for (int i = 0; i < 64; i++) pad[i] = k[i] ^ 0x5c;
    sha256_init(&h->outer); sha256_update(&h->outer, pad, 64);
    crypto_wipe(k, sizeof(k));                  /* the key, or its hash */
    crypto_wipe(pad, sizeof(pad));
}

void hmac_sha256_update(struct hmac_sha256 *h, const void *data, size_t n)
{
    sha256_update(&h->inner, data, n);
}

void hmac_sha256_final(struct hmac_sha256 *h, uint8_t out[32])
{
    uint8_t inner[32];
    sha256_final(&h->inner, inner);
    sha256_update(&h->outer, inner, 32);
    sha256_final(&h->outer, out);
}

/* One 32-byte block of PBKDF2-HMAC-SHA256 */
void pbkdf2_sha256(const char *password, const uint8_t *salt, size_t saltlen, uint32_t iterations, uint8_t out[32])
{
    struct hmac_sha256 base, h;
    uint8_t u[32];
    static const uint8_t block1[4] = { 0, 0, 0, 1 };
    hmac_sha256_init(&base, password, strlen(password));
    h = base;
    hmac_sha256_update(&h, salt, saltlen);
    hmac_sha256_update(&h, block1, 4);
    hmac_sha256_final(&h, u);
    memcpy(out, u, 32);
    for (uint32_t i = 1; i < iterations; i++) {
        h = base;
        hmac_sha256_update(&h, u, 32);
        hmac_sha256_final(&h, u);
        for (int j = 0; j < 32; j++) out[j] ^= u[j];
    }
    crypto_wipe(&base, sizeof(base));           /* the keyed state stands for the password */
    crypto_wipe(&h, sizeof(h));
    crypto_wipe(u, sizeof(u));
}
