/* ssh.h - the SSH library (lib/ssh/): the encrypted connection of SSH-2 and what every program on top
 * of it needs. Its users are the SSH client (a Rust app, through rust/c3apps/src/ssh.rs), the SSH server (net/sshd.c) and any
 * other listener that speaks the SSH wire protocol. The library knows nothing about shells, terminals,
 * accounts, passwords or files: those reach it only through the callbacks below.
 *
 *   one algorithm set, no negotiation fallback:
 *     key exchange  curve25519-sha256 (RFC 8731), OpenSSH strict KEX required from the peer
 *     host key      ssh-ed25519 (RFC 8709)
 *     cipher + MAC  chacha20-poly1305@openssh.com
 *     user keys     ssh-ed25519
 *
 *   layers, each usable without the ones below it in this list:
 *     wire        ssh_put_*, ssh_get_*                      packet fields
 *     transport   ssh_handshake, ssh_send, ssh_recv         version, key exchange, packets, re-keying
 *     auth        ssh_auth_* (client), ssh_auth_serve       RFC 4252, "none", "password", "publickey"
 *     connection  ssh_conn_*, ssh_chan_*                    RFC 4254 session channels with flow control
 *     keys        ssh_key_*, ssh_known_hosts_*              text formats; they work on memory, never on files
 *     listener    ssh_lockout_*                             per-address lockout for any listener
 *
 * The library takes a connected stream socket as a number and reaches its surroundings only through
 * the five ssh_port_* functions at the end of this file, so the same sources link into the kernel image
 * (net/ssh_port.c), into a process and into a test program on another system (tools/ssh-host/).
 * It allocates no memory. Design and status: docs/ssh-client-design.md. */
#pragma once
#include <stdint.h>
#include <stddef.h>
#include <stdbool.h>
#include "sha256.h"

/* ---- wire format ---- */
struct ssh_buf    { uint8_t *p; int len, cap; bool overflow; };     /* writing: check overflow once at the end */
struct ssh_reader { const uint8_t *p; int left; bool bad; };        /* reading: check bad once at the end */

void ssh_put(struct ssh_buf *b, const void *data, int n);
void ssh_put_u8(struct ssh_buf *b, uint8_t v);
void ssh_put_u32(struct ssh_buf *b, uint32_t v);
void ssh_put_string(struct ssh_buf *b, const void *data, int n);
void ssh_put_cstring(struct ssh_buf *b, const char *s);
uint8_t  ssh_get_u8(struct ssh_reader *r);
uint32_t ssh_get_u32(struct ssh_reader *r);
const uint8_t *ssh_get_string(struct ssh_reader *r, int *len);      /* points into the packet; not terminated */
bool ssh_string_is(const uint8_t *s, int len, const char *lit);
bool ssh_namelist_has(const uint8_t *list, int len, const char *name);

enum { SSH_MSG_DISCONNECT = 1, SSH_MSG_IGNORE = 2, SSH_MSG_UNIMPLEMENTED = 3, SSH_MSG_DEBUG = 4,
       SSH_MSG_SERVICE_REQUEST = 5, SSH_MSG_SERVICE_ACCEPT = 6, SSH_MSG_EXT_INFO = 7,
       SSH_MSG_KEXINIT = 20, SSH_MSG_NEWKEYS = 21, SSH_MSG_KEX_ECDH_INIT = 30, SSH_MSG_KEX_ECDH_REPLY = 31,
       SSH_MSG_USERAUTH_REQUEST = 50, SSH_MSG_USERAUTH_FAILURE = 51, SSH_MSG_USERAUTH_SUCCESS = 52,
       SSH_MSG_USERAUTH_BANNER = 53, SSH_MSG_USERAUTH_PK_OK = 60,
       SSH_MSG_GLOBAL_REQUEST = 80, SSH_MSG_REQUEST_SUCCESS = 81, SSH_MSG_REQUEST_FAILURE = 82,
       SSH_MSG_CHANNEL_OPEN = 90, SSH_MSG_CHANNEL_OPEN_CONFIRMATION = 91, SSH_MSG_CHANNEL_OPEN_FAILURE = 92,
       SSH_MSG_CHANNEL_WINDOW_ADJUST = 93, SSH_MSG_CHANNEL_DATA = 94, SSH_MSG_CHANNEL_EXTENDED_DATA = 95,
       SSH_MSG_CHANNEL_EOF = 96, SSH_MSG_CHANNEL_CLOSE = 97, SSH_MSG_CHANNEL_REQUEST = 98,
       SSH_MSG_CHANNEL_SUCCESS = 99, SSH_MSG_CHANNEL_FAILURE = 100 };

/* ---- transport (RFC 4253) ---- */
#define SSH_IN_MAX      4096        /* largest packet body accepted */
#define SSH_OUT_MAX     1400        /* largest payload sent */
#define SSH_KEXINIT_MAX 256
#ifndef SSH_SEQ_LIMIT               /* (overridable so that a test build can reach it quickly) */
#define SSH_SEQ_LIMIT   0xFFFFFF00u /* the connection ends before a sequence number (the nonce) can repeat under one key */
#endif
#define SSH_REKEY_BYTES (1u << 30)  /* with re-keying on: new keys after this many payload bytes ... */
#define SSH_REKEY_MS    3600000u    /* ... or after this long (RFC 4253 section 9) */

enum { SSH_CLIENT = 0, SSH_SERVER = 1 };

struct ssh_transport {
    /* set by the caller before ssh_handshake(), on a structure filled with zeros */
    int fd;                         /* connected stream socket */
    uint8_t role;                   /* SSH_CLIENT or SSH_SERVER */
    const char *version;            /* own identification, "SSH-2.0-..." without line end */
    const uint8_t *host_sk;         /* server: the 64-byte ed25519 secret key; its public half goes in host_pk */
    uint8_t host_pk[32];            /* the server's host key: ours (server) or the one the peer proved (client) */
    /* client: asked once, after the server proved that it holds the key; 0 = go on, anything else = stop */
    int (*host_key_check)(void *ctx, const uint8_t pk[32]);
    void *ctx;
    bool allow_rekey;               /* take part in key re-exchange. Off: a peer's KEXINIT after the first one is
                                       handed to the caller like any packet, and nothing starts one */
    bool timed;                     /* waiting ends at 'deadline' (a login time limit) ... */
    uint32_t deadline;              /* ... a value of ssh_port_ms() ... */
    uint32_t wait_ms;               /* ... otherwise after this long without a complete packet (0 = 30 s) */

    /* state: read-only for the caller */
    bool closed;                    /* the connection is gone or was given up; every call fails from now on */
    bool established;               /* the first key exchange is done */
    bool strict, enc_in, enc_out;
    bool kex_sent;                  /* our KEXINIT is out and the exchange is not finished: only key exchange
                                       messages may be sent; short replies are held back until it is */
    uint32_t seq_in, seq_out;
    uint32_t rekey_bytes, rekey_ms; /* thresholds; 0 = the defaults above */
    uint32_t bytes;                 /* payload bytes in both directions since the last key exchange */
    uint32_t kex_at;                /* ssh_port_ms() of the last key exchange */
    uint32_t rekeys;                /* key exchanges after the first */
    uint8_t session_id[32];
    uint8_t *payload;               /* the packet ssh_recv() returned: valid until the next call on this transport */
    int payload_len;

    /* internal */
    uint8_t key_in[64], key_out[64];
    struct sha256 vhash;            /* exchange hash up to and including both version strings */
    uint8_t my_kexinit[SSH_KEXINIT_MAX];
    int my_kexinit_len;
    uint8_t held[256];              /* replies held back during a key exchange: length byte + payload each */
    int held_len;
    int in_have, in_need;
    bool in_len_known;
    uint8_t in[4 + SSH_IN_MAX + 16];
    uint8_t out[4 + 1 + SSH_OUT_MAX + 16 + 16];
};

/* Exchange versions and keys. On a client it ends after host_key_check() agreed. False: closed. */
bool ssh_handshake(struct ssh_transport *t);
/* Send one packet. False: the connection is closed (also when the payload is too long, or it is not a
 * key exchange message and too long to hold back while kex_sent). */
bool ssh_send(struct ssh_transport *t, const uint8_t *payload, int len);
/* Receive one packet into t->payload. 1 = there is one, 0 = none yet (only with wait false), -1 = closed,
 * timed out or damaged. With allow_rekey a key re-exchange is carried out inside this call. */
int  ssh_recv(struct ssh_transport *t, bool wait);
static inline bool ssh_can_send(const struct ssh_transport *t) { return !t->closed && !t->kex_sent; }
void ssh_disconnect(struct ssh_transport *t, uint32_t reason, const char *text);     /* tell the peer, then closed */
void ssh_wipe(struct ssh_transport *t);         /* erase the keys; the caller closes the socket */

/* ---- authentication (RFC 4252) ---- */
#define SSH_USER_MAX 32

/* Client. Results: 1 = logged in, 0 = refused (the connection is still usable), -1 = connection lost. */
bool ssh_auth_start(struct ssh_transport *t);                   /* ask for the "ssh-userauth" service */
/* "none": never succeeds on a sane server, but its answer lists the methods the server offers for this user */
int  ssh_auth_none(struct ssh_transport *t, const char *user, char *methods, int max);
int  ssh_auth_password(struct ssh_transport *t, const char *user, const char *password);
/* Asks first whether the key would be accepted and signs only then */
int  ssh_auth_pubkey(struct ssh_transport *t, const char *user, const uint8_t sk[64], const uint8_t pk[32]);

/* Server. The application decides who may log in; the library runs the exchange, verifies signatures,
 * answers a failure a fixed time after its request and counts attempts. A user name that could not be an
 * account name (other than a-z 0-9 _ -, or too long) reaches the callbacks as "*". */
struct ssh_auth_ops {
    bool (*pubkey)(void *ctx, const char *user, const uint8_t key[32]);     /* may this key log in as this user? */
    bool (*password)(void *ctx, const char *user, const char *password);    /* NULL: passwords are not offered */
    /* After every counted attempt (not after key queries). For a failure: return true to drop the connection now
     * (for example because ssh_lockout_fail() locked the address). May be NULL. */
    bool (*result)(void *ctx, const char *user, const char *method, bool ok);
};
struct ssh_auth_cfg {
    uint16_t max_tries;             /* failed attempts per connection */
    uint16_t max_requests;          /* requests of any kind per connection */
    uint32_t delay_password_ms, delay_pubkey_ms;    /* from a request to its failure reply */
};
/* True: logged in, 'user' holds the name. The caller sets t->timed and t->deadline for the login time limit. */
bool ssh_auth_serve(struct ssh_transport *t, const struct ssh_auth_ops *ops, void *ctx,
                    const struct ssh_auth_cfg *cfg, char user[SSH_USER_MAX]);

/* ---- connection protocol (RFC 4254): "session" channels ---- */
#define SSH_CHANNELS    4           /* open at the same time on one connection */
#define SSH_CHAN_PACKET 3072        /* largest data packet we accept */
#define SSH_CHAN_WRITE  (SSH_OUT_MAX - 13)      /* most data one ssh_chan_write() sends */

enum { SSH_CH_FREE = 0, SSH_CH_OPENING, SSH_CH_OPEN };

struct ssh_chan {
    uint8_t state;
    bool eof_rcvd, eof_sent, close_rcvd, close_sent;
    int8_t reply;                   /* answer to our last request that asked for one: 0 not yet, 1 yes, -1 no */
    bool has_exit;                  /* the peer reported how its program ended */
    uint32_t exit_status;
    uint32_t remote_id, remote_window, remote_max;
    uint32_t window;                /* bytes the peer may still send */
    uint32_t consumed;              /* taken by the application and not yet given back to the peer */
    void *user;                     /* the application's */
};

struct ssh_conn;
/* Every callback may be NULL. What is not registered is refused: no open callback, no channels from the peer;
 * a request the callback does not know (it returns false) is answered with a failure. */
struct ssh_conn_ops {
    bool (*open)(struct ssh_conn *c, int ch);       /* the peer opened a session channel: accept it? */
    /* A request on a channel: "exec", "subsystem", "shell", "pty-req", "window-change", "env", "signal", ...;
     * args is positioned after the want-reply flag. */
    bool (*request)(struct ssh_conn *c, int ch, const char *type, struct ssh_reader *args);
    /* Data: all of it must be taken or buffered now; never more arrives than 'window' minus what was not yet
     * given back with ssh_chan_consumed(). err: the peer's stderr. */
    void (*data)(struct ssh_conn *c, int ch, const uint8_t *p, int n, bool err);
    void (*eof)(struct ssh_conn *c, int ch);        /* the peer sends no more data */
    void (*closed)(struct ssh_conn *c, int ch);     /* the channel is gone, its slot is free */
};

struct ssh_conn {
    struct ssh_transport *t;
    const struct ssh_conn_ops *ops;
    void *ctx;
    uint32_t window;                /* per channel: the application's buffer for incoming data */
    struct ssh_chan ch[SSH_CHANNELS];
    uint32_t last_rx;               /* ssh_port_ms() of the last packet */
    uint8_t unanswered;             /* keep-alive requests without an answer */
};
/* The Rust binding (rust/meokit/src/ssh.rs) declares these structs too, allocates them itself and asserts the
 * same sizes: change both together. Offsets are compared by the host test (tools/ssh-host/layout.c). */
_Static_assert(sizeof(struct ssh_transport) == 6488 && sizeof(struct ssh_conn) == 200 &&
               sizeof(struct ssh_chan) == 40, "layout shared with Rust");
_Static_assert(sizeof(struct ssh_reader) == 16 && sizeof(struct ssh_conn_ops) == 40, "layout shared with Rust");

void ssh_conn_init(struct ssh_conn *c, struct ssh_transport *t, const struct ssh_conn_ops *ops, void *ctx, uint32_t window);
/* Receive and handle at most one packet, then send what is due (window updates, close replies).
 * 1 = a packet was handled, 0 = nothing arrived, -1 = the connection is closed. */
int  ssh_conn_poll(struct ssh_conn *c, bool wait);
/* Dead peer detection: call regularly. After idle_ms without a packet it sends keepalive@openssh.com; false
 * when 'max' of them in a row stayed unanswered. */
bool ssh_conn_alive(struct ssh_conn *c, uint32_t idle_ms, int max);

int  ssh_chan_open(struct ssh_conn *c);         /* client: channel number (state SSH_CH_OPENING until answered) or -1 */
/* Send a channel request; 'extra' is the type-specific part. With want_reply, ch->reply shows the answer. */
bool ssh_chan_request(struct ssh_conn *c, int ch, const char *type, bool want_reply, const void *extra, int extra_len);
int  ssh_chan_wait_reply(struct ssh_conn *c, int ch);       /* polls until answered: 1, or -1 (refused or closed) */
/* Send up to n bytes as one packet: how many were taken (0: the peer's window is full or a key exchange runs) or -1 */
int  ssh_chan_write(struct ssh_conn *c, int ch, const void *data, int n, bool err);
void ssh_chan_consumed(struct ssh_conn *c, int ch, uint32_t n);     /* the application has dealt with n received bytes */
bool ssh_chan_eof(struct ssh_conn *c, int ch);
bool ssh_chan_exit_status(struct ssh_conn *c, int ch, uint32_t status);     /* server */
bool ssh_chan_close(struct ssh_conn *c, int ch);

/* ---- keys and their text formats ---- */
#define SSH_KEY_BLOB_LEN    51      /* string "ssh-ed25519" + string key[32] */
#define SSH_SIG_BLOB_LEN    83      /* string "ssh-ed25519" + string signature[64] */
#define SSH_FP_MAX          52      /* "SHA256:" + 43 characters + 0 */
#define SSH_KEY_LINE_MAX    200     /* a bare ed25519 line has 80 characters; longer lines are skipped */
#define SSH_PRIVKEY_MAX     768     /* text of an unencrypted ed25519 private key file with a short comment */

void ssh_key_blob(const uint8_t pk[32], uint8_t blob[SSH_KEY_BLOB_LEN]);
/* The 32 or 64 raw bytes inside an "ssh-ed25519" key or signature blob; NULL for anything else */
const uint8_t *ssh_key_from_blob(const uint8_t *blob, int len, int want);
void ssh_key_fingerprint(const uint8_t pk[32], char out[SSH_FP_MAX]);      /* as "ssh-keygen -l" prints it */
/* Strict base64 (RFC 4648, with padding, no white space): the length, or -1 */
int  ssh_b64_decode(const char *in, int len, uint8_t *out, int max);
int  ssh_b64_encode(const uint8_t *in, int len, char *out, int max);       /* length without the 0, or -1 */
/* "ssh-ed25519 AAAA... [comment]" (a .pub file, a line of authorized_keys without options) */
bool ssh_key_parse_line(const char *line, uint8_t pk[32]);
int  ssh_key_format_line(const uint8_t pk[32], char *out, int max);        /* without line end; length or -1 */
/* Is 'key' on one of the lines of an authorized-keys text? Always reads to the end. */
bool ssh_key_in_text(const char *text, int len, const uint8_t key[32]);

/* An OpenSSH private key file ("-----BEGIN OPENSSH PRIVATE KEY-----"), ed25519 only */
enum { SSH_KEY_OK = 0, SSH_KEY_BAD = -1, SSH_KEY_ENCRYPTED = -2, SSH_KEY_TYPE = -3 };
int  ssh_privkey_parse(const char *text, int len, uint8_t sk[64], uint8_t pk[32]);
/* Write one (not encrypted) from a 32-byte seed; 'check' is 4 random bytes. Length, or -1. Wipes nothing. */
int  ssh_privkey_format(const uint8_t seed[32], const uint8_t check[4], const char *comment, char *out, int max);

/* known_hosts text: "host ssh-ed25519 AAAA..." or "[host]:port ssh-ed25519 AAAA..." per line. Hashed names,
 * patterns, markers (@revoked, @cert-authority) and other key types are not understood and never match. */
enum { SSH_HOST_NEW = 0, SSH_HOST_MATCH = 1, SSH_HOST_CHANGED = -1 };
int  ssh_known_hosts_check(const char *text, int len, const char *host, uint16_t port, const uint8_t pk[32]);
int  ssh_known_hosts_line(const char *host, uint16_t port, const uint8_t pk[32], char *out, int max);

/* ---- listener: failed logins per source address (IPv4, network order) ----
 * One table per listener, filled with zeros at the start. From the 5th failure on, the address is refused
 * for 30 s, twice as long after every further one, up to an hour; an entry is forgotten 15 minutes after
 * its last failure or lock, or at a successful login. 'now' is the caller's clock in seconds (it must not
 * wrap: seconds since boot). The caller keeps two tasks from using one table at the same moment. */
#define SSH_LOCK_SLOTS 8
struct ssh_lockout {
    struct { uint32_t addr, last, until; uint8_t fails; bool reported; } e[SSH_LOCK_SLOTS];
};
/* Seconds still locked; *first (may be NULL): this lock has not been reported before */
uint32_t ssh_lockout_remaining(struct ssh_lockout *l, uint32_t addr, uint32_t now, bool *first);
uint32_t ssh_lockout_fail(struct ssh_lockout *l, uint32_t addr, uint32_t now);  /* count a failure; seconds locked from now */
void     ssh_lockout_clear(struct ssh_lockout *l, uint32_t addr, uint32_t now);

/* ---- what the library needs from its surroundings ---- */
int      ssh_port_send(int fd, const void *data, size_t n);     /* bytes taken (> 0), or <= 0: lost or timed out */
int      ssh_port_recv(int fd, void *buf, size_t n);            /* never waits: bytes, 0 = nothing now, < 0 = closed */
uint32_t ssh_port_ms(void);                                     /* milliseconds, monotonic, may wrap */
void     ssh_port_sleep(uint32_t ms);
void     ssh_port_random(void *out, size_t n);                  /* the system's secure generator, nothing else */
