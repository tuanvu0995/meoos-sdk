/* The parts of the /dev/dsp and /dev/mixer device files that need no kernel: the OSS request numbers and
 * structures, joining of frames that arrive in pieces, the size a stream's buffer is granted, and the
 * packing of volumes. Private to audio/ (dev_dsp.c) and tests/host/test_dsp.c.
 *
 * The numbers and layouts are those of the published Open Sound System programming interface: a request is
 * (direction << 30) | (size of the argument << 16) | (group << 8) | number, with group 'P' for /dev/dsp and
 * 'M' for /dev/mixer, direction 1 = the caller writes the argument, 2 = the caller reads it, 3 = both. */
#pragma once
#include <stdint.h>
#include <stddef.h>
#include <stdbool.h>
#include "audio.h"

#define OSS_IO(g, n)            (((uint32_t)(g) << 8) | (n))
#define OSS_IOW(g, n, size)     ((1u << 30) | ((uint32_t)(size) << 16) | OSS_IO(g, n))
#define OSS_IOR(g, n, size)     ((2u << 30) | ((uint32_t)(size) << 16) | OSS_IO(g, n))
#define OSS_IOWR(g, n, size)    ((3u << 30) | ((uint32_t)(size) << 16) | OSS_IO(g, n))

struct oss_buf_info   { int32_t fragments, fragstotal, fragsize, bytes; };    /* GETOSPACE */
struct oss_count_info { int32_t bytes, blocks, ptr; };                       /* GETOPTR */

#define SNDCTL_DSP_RESET        OSS_IO('P', 0)                  /* drop what is buffered (with a short fade) */
#define SNDCTL_DSP_SYNC         OSS_IO('P', 1)                  /* wait until everything written was played */
#define SNDCTL_DSP_SPEED        OSS_IOWR('P', 2, 4)             /* rate; the rate in effect is written back */
#define SNDCTL_DSP_STEREO       OSS_IOWR('P', 3, 4)             /* 0 mono, 1 stereo */
#define SNDCTL_DSP_GETBLKSIZE   OSS_IOWR('P', 4, 4)
#define SNDCTL_DSP_SETFMT       OSS_IOWR('P', 5, 4)             /* only AFMT_S16_LE; written back */
#define SNDCTL_DSP_CHANNELS     OSS_IOWR('P', 6, 4)
#define SNDCTL_DSP_POST         OSS_IO('P', 8)                  /* nothing to do: playing starts with the first write */
#define SNDCTL_DSP_SETFRAGMENT  OSS_IOWR('P', 10, 4)            /* (count << 16) | log2(size): asks for a buffer size */
#define SNDCTL_DSP_GETFMTS      OSS_IOR('P', 11, 4)
#define SNDCTL_DSP_GETOSPACE    OSS_IOR('P', 12, sizeof(struct oss_buf_info))
#define SNDCTL_DSP_GETISPACE    OSS_IOR('P', 13, sizeof(struct oss_buf_info))    /* recorded bytes waiting to be read */
#define SNDCTL_DSP_GETCAPS      OSS_IOR('P', 15, 4)
#define SNDCTL_DSP_GETTRIGGER   OSS_IOR('P', 16, 4)
#define SNDCTL_DSP_SETTRIGGER   OSS_IOW('P', 16, 4)             /* PCM_ENABLE_OUTPUT clear: pause, keeping the buffer */
#define SNDCTL_DSP_GETOPTR      OSS_IOR('P', 18, sizeof(struct oss_count_info))
#define SNDCTL_DSP_GETODELAY    OSS_IOR('P', 23, 4)             /* bytes written that have not been heard yet */
#define SNDCTL_DSP_GETPLAYVOL   OSS_IOR('P', 24, 4)             /* this stream's volume: left | right << 8, 0..100 */
#define SNDCTL_DSP_SETPLAYVOL   OSS_IOWR('P', 24, 4)
#define AFMT_S16_LE             0x10
#define PCM_ENABLE_OUTPUT       0x02
#define DSP_CAP_TRIGGER         0x1000

/* MeoOS additions (numbers from 0x80, which OSS does not use) */
struct c3_dsp_pos {
    uint64_t played;            /* frames of this stream that have reached the mixer since it was opened */
    uint64_t time_us;           /* the monotonic clock at the moment 'played' was read */
    uint32_t queued;            /* frames written and not yet taken by the mixer */
    uint32_t delay;             /* frames between the mixer taking a frame and the loudspeaker (estimate) */
};
#define C3_DSP_GETPOS           OSS_IOR('P', 0x80, sizeof(struct c3_dsp_pos))
#define C3_DSP_GETOUTPUT        OSS_IOR('P', 0x81, 4)       /* enum audio_output (audio.h); opens no stream */

#define SOUND_MIXER_READ_VOLUME     OSS_IOR('M', 0, 4)          /* master: left | right << 8, 0..100 */
#define SOUND_MIXER_WRITE_VOLUME    OSS_IOWR('M', 0, 4)
#define SOUND_MIXER_READ_MIC        OSS_IOR('M', 7, 4)          /* input volume */
#define SOUND_MIXER_WRITE_MIC       OSS_IOWR('M', 7, 4)
#define SOUND_MIXER_READ_DEVMASK    OSS_IOR('M', 0xfe, 4)       /* bit n: control n exists */
#define C3_MIXER_READ_MUTE          OSS_IOR('M', 0x80, 4)       /* 0 or 1 */
#define C3_MIXER_WRITE_MUTE         OSS_IOWR('M', 0x80, 4)
#define C3_MIXER_READ_OUTPUT        OSS_IOR('M', 0x81, 4)       /* enum audio_output (audio.h) */

/* ---- frames that arrive in pieces ----
 * A write may end in the middle of a frame (the system call hands over one page at a time). The bytes of
 * the unfinished frame wait here for the rest. */
struct dsp_join { uint8_t part[4]; uint8_t have; };

/* Takes up to n whole-frame bytes; returns how many it took (a multiple of the frame size, possibly 0). */
typedef size_t (*dsp_sink)(void *ctx, const void *frames, size_t n);

/* Pass 'n' bytes on to 'sink' as whole frames of 'frame' bytes (2 or 4), joining them with what was left
 * from the call before. Returns the bytes consumed from data: n, or fewer when the sink is full. */
size_t dsp_join_write(struct dsp_join *j, unsigned frame, const void *data, size_t n, dsp_sink sink, void *ctx);

/* The same for reading: a read may ask for less than a frame (or a number of bytes that is not whole
 * frames). 'source' fills whole frames; the bytes of a frame that was only partly handed out wait in 'j' for
 * the next read. Returns the bytes put into buf: n, or fewer when the source has no more now. */
typedef size_t (*dsp_source)(void *ctx, void *frames, size_t n);
size_t dsp_split_read(struct dsp_join *j, unsigned frame, void *buf, size_t n, dsp_source source, void *ctx);

/* ---- buffer size ---- */
/* Bytes asked for with SNDCTL_DSP_SETFRAGMENT (0 if the argument makes no sense) */
size_t dsp_fragment_bytes(uint32_t arg);
/* The ring a stream gets when it asks for 'wanted' bytes (0: the default) and 'used' bytes of rings are
 * already open: between AUDIO_RING_MIN and AUDIO_RING_MAX, a multiple of 4 KB, never more than what is
 * left of AUDIO_RING_TOTAL. 0: not even the smallest ring is left. */
size_t dsp_ring_grant(size_t wanted, size_t used);

/* ---- who records, and whether they still may ----
 * Grants belong to a user and an app. A recorder is remembered with the app id and the user of the process
 * that opened the device, and it is those two that are asked about again when a grant changes: never the
 * task that happens to be running at that moment (the audio task, or another process reading). */
struct dsp_recorder {
    char name[32];              /* the app's id, or the task's name when it has none */
    int  uid;                   /* the user the process ran as when it opened the device */
    bool sandboxed;             /* false: a system app, which is never refused */
    bool active;                /* it shows as recording */
    bool revoked;               /* the permission was withdrawn: reads fail until the close */
};
/* May the app 'app_id' of user 'uid' record? Asked without a prompt. */
typedef bool (*dsp_allowed_fn)(const char *app_id, int uid);
/* Look every recorder in r[0..n-1] up again. Returns a bit for each one that just lost the permission: it
 * is marked revoked and no longer active. Recorders that are not sandboxed, not active or already revoked
 * are not asked about. */
unsigned dsp_recheck(struct dsp_recorder *r, int n, dsp_allowed_fn allowed);

/* ---- volumes ---- */
static inline uint32_t dsp_vol_pack(int left, int right) { return (uint32_t)left | (uint32_t)right << 8; }
/* The louder side of left | right << 8, limited to 0..100 */
int    dsp_vol_unpack(uint32_t v);
