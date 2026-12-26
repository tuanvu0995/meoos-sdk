/* repo_list.h - the signed list of a package repository (docs/repositories.md): parsing and checking.
 *
 * Text, one fact per line, every line ending in a newline; the header lines in this order, then the packages:
 *     senos-repo 1
 *     name <up to 31 bytes>
 *     owner <up to 63 bytes>
 *     serial <1 to 4294967295>
 *     expires <YYYY-MM-DD>                  not used after that day (UTC)
 *     key <64 hex digits>                   the key that signs this list
 *     next-key <64 hex digits>              optional: the key of the lists to come
 *     signer <64 hex digits>                up to 4: keys that sign packages of this repository
 *     package <id> <version> <abi> <arch> <size> <installed size> <sha256> <file name>
 *     title <up to 31 bytes>                after a package, at most once: the app's name, as it is shown. The
 *                                           reading process refuses one that reads as the system's
 *     needs <id> <abi>                      after a package: up to 4 libraries it depends on
 * The signature beside it is Ed25519 over "c3os-repository", a zero byte and the SHA-256 of the list.
 *
 * Every byte is from a server nobody trusts: a list is refused as a whole for anything this file does not know.
 * No dependencies but SHA-256 and Monocypher, so programs and the host test build the same code. */
#pragma once
#include <stdint.h>
#include <stdbool.h>
#include <stddef.h>

#define REPO_SIGN_PURPOSE  "c3os-repository"
#define REPO_LIST_MAX      (256u * 1024)    /* bytes */
#define REPO_PACKAGES_MAX  512
#define REPO_SIGNERS_MAX   4
#define REPO_NEEDS_MAX     4                /* PKG_DEPS_MAX */
#define REPO_NAME_MAX      32               /* these three with their NUL */
#define REPO_OWNER_MAX     64
#define REPO_FILE_MAX      64

struct repo_list {
    char     name[REPO_NAME_MAX];
    char     owner[REPO_OWNER_MAX];         /* what the publisher says: checked by nobody */
    uint32_t serial;
    uint32_t expires;                       /* first second (UTC) on which the list is not used any more */
    uint8_t  key[32], next_key[32];
    uint8_t  has_next, nsigners;
    uint8_t  signer[REPO_SIGNERS_MAX][32];
    uint32_t npackages;
};

struct repo_package {
    char     id[32];
    char     version[16];
    uint32_t vcode;
    uint16_t abi;                           /* of a library; 0 = an app */
    uint16_t arch;                          /* enum pkg_arch */
    uint32_t size, installed;               /* bytes of the file, and of the files in it */
    uint8_t  sha256[32];
    char     file[REPO_FILE_MAX];           /* a name ending in .c3pkg, in the repository's folder */
    uint8_t  nneeds;
    struct { char id[32]; uint16_t abi; } needs[REPO_NEEDS_MAX];
    char     title[REPO_NAME_MAX];          /* "" if the list gives none */
};
/* rust/pkgrepo/src/reader.rs mirrors both: a field added here is added there */
_Static_assert(sizeof(struct repo_list) == 304 && sizeof(struct repo_package) == 332, "layout of the Rust mirror");

enum {
    REPO_OK = 0,
    REPO_E_FORMAT = -1,     /* not a list, or one with something this system does not know */
    REPO_E_SIGNATURE = -2,  /* not signed by the key it names */
    REPO_E_KEY = -3,        /* signed with another key than the recorded one, and not announced */
    REPO_E_OLD = -4,        /* a lower serial than one already accepted */
    REPO_E_EXPIRED = -5,
    REPO_E_CLOCK = -6,      /* the date is not known, so expiry cannot be judged */
    REPO_E_NAME = -7,       /* a name kept for the system */
};
const char *repo_strerror(int err);

/* Check the whole text and fill out. REPO_OK or REPO_E_FORMAT. */
int repo_list_parse(const char *text, size_t n, struct repo_list *out);
/* Package number i (from 0) of a list that repo_list_parse() accepted: REPO_OK or REPO_E_FORMAT past the end */
int repo_list_package(const char *text, size_t n, uint32_t i, struct repo_package *out);
/* Parse, then verify: the signature by the list's own key; that key is pinned or next, unless pinned is NULL (a
 * repository that is being added); serial not below min_serial; now (UTC seconds, 0 = unknown) before expires. */
int repo_list_check(const char *text, size_t n, const uint8_t sig[64], const uint8_t *pinned, const uint8_t *next,
                    uint32_t min_serial, uint32_t now, struct repo_list *out);
bool repo_name_reserved(const char *name);  /* "SenOS" and "Built-in" in any case: only the system's own */
/* The first 128 bits of the SHA-256 of a key, as 32 hex digits: what a user is shown and can compare */
void repo_key_fingerprint(const uint8_t key[32], char out[33]);
