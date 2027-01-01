/* Sound: the system format, the limits and the kernel interface of the audio layer (audio/). The design, the
 * state of each part and what is still planned are in docs/audio-design.md.
 *
 * Everything inside the system is one format: 48 kHz, signed 16-bit little-endian, stereo, interleaved
 * (left, right). Streams in other formats are converted by the mixer; drivers convert for their device.
 *
 * The audio layer is built only with "make AUDIO=1" until it has been tested in QEMU. */
#pragma once
#include <stdint.h>
#include <stddef.h>
#include <stdbool.h>

#define AUDIO_RATE              48000   /* frames per second */
#define AUDIO_CHANNELS          2
#define AUDIO_PERIOD_FRAMES     480     /* frames mixed at a time: 10 ms */
#define AUDIO_PERIOD_SAMPLES    (AUDIO_PERIOD_FRAMES * AUDIO_CHANNELS)
#define AUDIO_DEFAULT_VOLUME    30      /* sound.output.volume while none is saved, percent */
#define AUDIO_RATE_MIN          8000    /* lowest stream rate; the highest is AUDIO_RATE */
#define AUDIO_PLAY_MAX          16      /* playback streams open at the same time */
#define AUDIO_CAP_MAX           4       /* capture streams open at the same time */
#define AUDIO_RING_MIN          16384   /* bytes of buffer per stream: smallest (and the default) */
#define AUDIO_RING_MAX          131072  /* ... and largest: 0.74 s of 44.1 kHz stereo */
#define AUDIO_RING_TOTAL        393216  /* bytes of buffer of all open streams together: every stream at the
                                           default (320 KB) and one of them at the largest size */

/* A stream's format. Samples are always signed 16-bit little-endian, interleaved. */
struct audio_format {
    uint32_t rate;                      /* AUDIO_RATE_MIN..AUDIO_RATE for playback; AUDIO_RATE for capture */
    uint8_t  channels;                  /* 1 or 2 */
};

/* Where a capture stream gets its frames */
enum audio_source {
    AUDIO_SRC_DEVICE,                   /* the device's input (microphone, line in) */
    AUDIO_SRC_TEST,                     /* a 440 Hz tone made in the kernel: for tests without hardware */
    AUDIO_SRC_MONITOR,                  /* what the system is playing (the final mix) */
    AUDIO_SRC_COUNT
};

/* Alert tones made in code (audio/tone.c) */
enum audio_alert { AUDIO_ALERT_NOTIFICATION, AUDIO_ALERT_ALARM, AUDIO_ALERT_ERROR, AUDIO_ALERT_COUNT };

#define AUDIO_E_INVAL   (-1)            /* bad format, size, handle or argument */
#define AUDIO_E_BUSY    (-2)            /* every stream (or alert voice) of that kind is in use */
#define AUDIO_E_NODEV   (-3)            /* no sound device */
#define AUDIO_E_NOMEM   (-4)
#define AUDIO_E_DENIED  (-5)            /* the permission to record was withdrawn while the stream was open */

/* ---- kernel interface (audio/audio.c). All of it is called from tasks, never from an interrupt. ---- */

/* Look for a sound device and, if there is one, start the audio task. Called once by init. */
void audio_init(void);

/* Open a stream; ring_bytes 0 means AUDIO_RING_MIN, and less may be granted when AUDIO_RING_TOTAL is nearly
 * used up. Returns a handle (>= 0) or AUDIO_E_* (AUDIO_E_NOMEM: no buffer is left). The first open stream
 * starts the device, the last one closed stops it. */
int  audio_play_open(const struct audio_format *fmt, size_t ring_bytes);
int  audio_capture_open(const struct audio_format *fmt, enum audio_source source, size_t ring_bytes);

/* Write all of 'bytes' (whole frames) to a playback stream, waiting while its buffer is full. Returns the
 * bytes written (fewer than asked only if the stream was closed or the device stopped taking sound) or
 * AUDIO_E_INVAL. */
int  audio_write(int handle, const void *data, size_t bytes);
/* Read up to 'bytes' from a capture stream, waiting until at least one frame is there. Returns the bytes
 * read (0 after 1 s without sound), AUDIO_E_INVAL or AUDIO_E_DENIED. */
int  audio_read(int handle, void *data, size_t bytes);
/* Gain of one playback stream, 0..100 (default 100). */
int  audio_set_gain(int handle, int percent);
/* Close a stream. drain: a playback stream first plays what was written; the call does not wait for that,
 * the stream keeps its slot until it has played out. */
void audio_close(int handle, bool drain);
/* Close every stream opened by this task; capture_only: only its capture streams from the device (its
 * microphone permission was withdrawn). The streams of a task that ended are closed by the audio task
 * itself, within 100 ms, so nobody has to call this for that. */
void audio_close_owner(int task_id, bool capture_only);

/* ---- for the device files (audio/dev_dsp.c): a stream that belongs to a file descriptor, not to a task ---- */

/* Like audio_play_open(), but any task may use the handle and only audio_release() closes it. The ring is
 * what could be granted of ring_bytes (AUDIO_RING_MIN..AUDIO_RING_MAX, within AUDIO_RING_TOTAL for all
 * streams together); audio_stream_info() tells its size. */
int  audio_play_open_fd(const struct audio_format *fmt, size_t ring_bytes);
/* A capture stream for a descriptor. 'name' (the app's id, or the task's name), 'sandboxed' (false for a
 * system app) and 'uid' say who records: those of the process that opened the device. 'microphone': it
 * shows as recording. When the sandbox withdraws the permission of that app for that user, the stream gets
 * no more frames and every read answers AUDIO_E_DENIED until it is closed. */
int  audio_capture_open_fd(const struct audio_format *fmt, enum audio_source source, size_t ring_bytes,
                           const char *name, bool sandboxed, int uid, bool microphone);
/* Read what is there without waiting: bytes (possibly 0), AUDIO_E_INVAL or AUDIO_E_DENIED. */
int  audio_read_now(int handle, void *data, size_t bytes);
/* Answered by audio/dev_dsp.c from the sandbox: a counter that changes when any grant changes, and whether
 * that app of that user may (still) record. */
uint32_t audio_perm_version(void);
bool audio_perm_allowed(const char *app_id, int uid);
/* Close such a stream. Never waits and takes no lock: the audio task does the work on its next round. May
 * be called from any task, including the one that cleans up after a process was killed. */
void audio_release(int handle, bool drain);
/* Write what fits without waiting: the bytes taken (whole frames, possibly 0) or AUDIO_E_INVAL. */
int  audio_write_now(int handle, const void *data, size_t bytes);
/* Pause keeps the buffer and counts no underrun; flush drops what is buffered with a short fade, so a seek
 * does not click (audio/mixer.h). */
int  audio_pause(int handle, bool on);
int  audio_flush(int handle);
struct audio_stream_info {
    uint64_t played;                    /* frames the mixer has taken from the stream since it was opened */
    uint64_t time_us;                   /* platform_time_us() at the moment 'played' and 'queued' were read */
    uint32_t queued;                    /* frames written and not yet taken */
    uint32_t delay;                     /* frames from "taken" to the loudspeaker: resampler and device queue */
    uint32_t ring_bytes, free_bytes;    /* size of the stream's buffer and how much of it is free */
};
int  audio_stream_info(int handle, struct audio_stream_info *info);

/* Open /dev/dsp or /dev/mixer for a process: called by the open system call with the absolute path and the
 * Linux O_* flags. Returns the descriptor, -C3_ENOENT if the path is not a sound device, or another -errno. */
struct proc;
long audio_dev_open(struct proc *p, const char *path, int flags);

/* Master volume, mute, balance, input volume and alert volume are system settings (sound.*, docs/settings.md).
 * The audio task reads them whenever a setting changes; there is no other way to set them. */

/* Play an alert tone; no app has to run. loop: repeat until audio_alert_stop(). Returns a handle (> 0) or
 * AUDIO_E_*. Stopping a tone that has already finished does nothing. Both may be called from any kernel
 * task (they take the audio lock, so not from an interrupt), also while the session is locked: the service
 * manager uses them for alarms. There is no system call for them: a process cannot start or loop an alert;
 * the only sound an app can cause is the one of a notification it posts. */
int  audio_alert_start(enum audio_alert id, bool loop);
void audio_alert_stop(int handle);
/* The sound of a posted notification: played unless the setting sound.alert.notifications is off, and at
 * most once per AUDIO_NOTIFY_GAP_MS. Called by the notification service; returns at once. */
#define AUDIO_NOTIFY_GAP_MS     1000
void audio_notify_sound(void);
/* One tone of 'hz' (20..20000) for 'ms' (1..10000) milliseconds, at the alert volume. Returns at once. */
int  audio_beep(unsigned hz, unsigned ms);

/* The outputs of the sound device (jacks, built-in speakers, a monitor). One of those plugged in is used. */
#define AUDIO_PORT_MAX          4
#define AUDIO_PORT_KIND_LEN     12          /* a kind's saved name with its zero */
enum audio_port_kind  { AUDIO_PORT_SPEAKERS, AUDIO_PORT_HEADPHONES, AUDIO_PORT_MONITOR };
enum audio_port_place { AUDIO_PLACE_BUILTIN, AUDIO_PLACE_REAR, AUDIO_PLACE_FRONT, AUDIO_PLACE_HDMI };
struct audio_port {
    uint8_t id;                             /* 1..AUDIO_PORT_MAX, the same as long as the system runs */
    uint8_t kind, place;                    /* enum audio_port_kind, enum audio_port_place */
    uint8_t plugged, current;               /* 0 or 1 */
    uint8_t held;                           /* 1: listed, but only audio_port_select() takes it */
    char    name[32];                       /* a monitor's own name, else empty */
};
/* The outputs as last looked at (every half second): at most 'max' of them; returns how many. Never waits for
 * the hardware. */
int  audio_ports(struct audio_port *list, int max);
/* Use output 'id' and save the choice (sound.output.device). 0, or AUDIO_E_INVAL: there is none plugged in
 * with that id. */
int  audio_port_select(int id);
/* Called by system_shutdown() while files can still be written. */
void audio_shutdown(void);

/* Where the sound goes (/proc/audio "output", and C3_MIXER_READ_OUTPUT of /dev/mixer). STALLED: the device
 * takes no samples; streams and tones go on by the clock and are not heard. It says how things were the
 * last time something played. */
enum audio_output { AUDIO_OUTPUT_NONE, AUDIO_OUTPUT_OK, AUDIO_OUTPUT_STALLED };
enum audio_output audio_output_state(void);
/* For tests: while on, the audio layer behaves as if the device took no more samples. */
void audio_debug_fault(bool on);
/* Another: ignore the device's interrupts until audio_debug_fault(false), to show that polling alone is enough */
void audio_debug_deaf(void);

/* Microphone indicator: is a capture stream from the device open, and which tasks own them (ids written to
 * owners[], the number written is returned). */
bool audio_mic_active(void);
int  audio_mic_owners(int *owners, int max);

/* Text of /proc/audio (fs/proc.c): device counters, gains, one line per open stream */
int  audio_proc(char *buf, int max);
