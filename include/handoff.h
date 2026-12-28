/* handoff.h - hand a piece of data or a file to another app (docs/handoff.md).
 *
 * The sender names a verb and a MIME type; the system finds the app that declares that pair, shows the user who
 * receives it where that needs saying, raises that app and leaves one pending item for it. No path and no
 * argument ever reaches the receiver: it gets bytes, or a read-only descriptor. */
#pragma once
#include <stdint.h>

enum c3_handoff_verb {
    C3_HANDOFF_OPEN = 1,            /* show it: the receiver opens or previews it */
    C3_HANDOFF_ADD = 2,             /* take it in: the receiver offers to add it to its own data */
};

#define C3_HANDOFF_DATA_MAX (1u << 20)  /* bytes of data */
#define C3_HANDOFF_TYPE_MAX 64          /* bytes of a MIME type, with the final 0 */
#define C3_HANDOFF_APP_MAX  32          /* bytes of an app id, with the final 0 */
#define C3_HANDOFF_EXPIRY_S 60          /* an item nobody took is dropped after this */

struct c3_handoff {
    uint32_t size;          /* sizeof(struct c3_handoff) */
    uint32_t verb;          /* enum c3_handoff_verb */
    const char *type;       /* "text/calendar": lower case, no parameters, no wildcard */
    const char *target;     /* app id, or NULL: the system finds the app (the user picks among several) */
    const void *data;       /* 1 to C3_HANDOFF_DATA_MAX bytes, copied by the call; NULL with a descriptor */
    uint32_t bytes;         /* length of data; 0 with a descriptor */
    int32_t fd;             /* a read-only descriptor of a regular file the caller holds; -1 with data */
};

struct c3_handoff_item {
    uint32_t size;          /* sizeof(struct c3_handoff_item), set by the caller */
    uint32_t verb;          /* enum c3_handoff_verb */
    char type[C3_HANDOFF_TYPE_MAX];
    char source[C3_HANDOFF_APP_MAX];    /* app id of the sender, as the kernel knows it */
    uint32_t bytes;         /* length of the data; 0 with a descriptor */
    int32_t fd;             /* a new read-only descriptor at offset 0, or -1 with data */
};

/* Send. Only while a window of the caller has the focus and within a second of a real click or key press in
 * it, once for each. 0: the system has taken the item over (the user may still cancel; the sender is not told).
 * -EPERM refused, -EINVAL a bad description, -EBADF / -EACCES not a descriptor that may be passed on, -E2BIG too
 * much data, -ENOENT no app (or not the named one) takes this verb and type, -EBUSY an item already waits for
 * that app or a question is up, -ENOMEM. */
int handoff_send(const struct c3_handoff *h);

/* Take the item that waits for the caller's app, once: at start and on WIN_EV_HANDOFF. data gets the bytes, up to
 * max (C3_HANDOFF_DATA_MAX is always enough). 0; -ENOENT nothing waits; -ERANGE data is too small (out is
 * filled in and the item keeps waiting); -EINVAL; -EPERM; -EMFILE. */
int handoff_take(struct c3_handoff_item *out, void *data, uint32_t max);
