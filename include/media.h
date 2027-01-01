/* media.h - what plays: an app publishes its title, picture and buttons; Quick controls, the lock screen and the
 * media keys show the entry and send play/pause, previous and next back (gui/media.c, docs/media-controls.md).
 *
 *     static struct media_info info = { .size = sizeof(info), .state = MEDIA_PLAYING, .buttons = MEDIA_ALL_BUTTONS };
 *     media_publish(&info);                        // again when the song or the state changes
 *     uint32_t button;
 *     if (media_wait(&button, 0) == 1) ...         // a command; without a window, wait here instead of sleeping
 *
 * Only system apps may publish. One entry for each process; it goes when the process ends. */
#pragma once
#include <stdint.h>

#define MEDIA_TITLE_MAX  96             /* bytes, the terminating 0 included */
#define MEDIA_ARTIST_MAX 96
#define MEDIA_COVER      32             /* pixels, square */

enum media_state  { MEDIA_NONE = 0, MEDIA_PLAYING = 1, MEDIA_PAUSED = 2 };
enum media_button { MEDIA_PREVIOUS = 1, MEDIA_PLAY_PAUSE = 2, MEDIA_NEXT = 4, MEDIA_ALL_BUTTONS = 7 };

struct media_info {
    uint32_t size;                      /* sizeof(struct media_info): a later field is added at the end */
    uint8_t  state;                     /* enum media_state; MEDIA_NONE removes the entry */
    uint8_t  buttons;                   /* the enum media_button the app takes now */
    uint8_t  has_cover;                 /* 0 or 1 */
    uint8_t  reserved;                  /* 0 */
    char     title[MEDIA_TITLE_MAX];    /* UTF-8 */
    char     artist[MEDIA_ARTIST_MAX];
    uint32_t cover[MEDIA_COVER * MEDIA_COVER];      /* 0x00RRGGBB, row by row */
};

/* The system calls (kernel side: proc/sys_media.c, user side: user/lib/media.c). Range 0x10E0 - 0x10EF. */
#define C3_media_publish    0x10E0  /* (const struct media_info *info): 0 or -errno; system apps only */
#define C3_media_wait       0x10E1  /* (uint32_t *button, timeout_ms): 1 a command, 0 none in time, -errno */

#ifdef C3_USER
/* 0, or a negative errno: -EACCES not a system app, -EINVAL a bad structure, -EBUSY too often */
int media_publish(const struct media_info *info);
/* 1 and the button, 0 none within timeout_ms (0 only looks), -ENOENT the process has no entry */
int media_wait(uint32_t *button, uint32_t timeout_ms);
#endif
