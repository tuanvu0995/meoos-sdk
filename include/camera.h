/* Cameras (docs/camera-design.md): what programs and the kernel share, then the kernel's own interface.
 *
 * A camera is a file descriptor. Two system calls give it, the requests below work on it, close() gives the
 * camera back. The kernel only moves bytes: a frame reaches the program as the camera sent it (YUY2 pixels or
 * one JPEG image) and every decoder runs in the program's own process. */
#pragma once
#include <stdint.h>

#define CAM_FMT_YUY2    0x32595559u     /* 'YUY2': 4:2:2, 2 bytes per pixel, rows top to bottom */
#define CAM_FMT_MJPG    0x47504A4Du     /* 'MJPG': one JPEG image per frame, possibly without Huffman tables */

#define CAM_MAX         4               /* cameras */
#define CAM_MODES_MAX   32              /* modes of one camera */
#define CAM_FRAME_MAX   (4u << 20)      /* bytes of one frame; a mode with larger frames is not listed */
#define CAM_BUFFERS     3               /* frame buffers of a running stream */

/* system calls, block 0x1090-0x109F */
#define C3_cam_list     0x1090          /* (struct cam_info *out, max): number of cameras written */
#define C3_cam_open     0x1091          /* (id): a descriptor; -EACCES, -EBUSY, -ENODEV, -EPERM (session not active) */

/* requests on the descriptor */
#define CAM_IOC_MODES   0xC310          /* struct cam_mode_list * */
#define CAM_IOC_START   0xC311          /* struct cam_stream *; -ENOSPC, -ENOMEM, -EIO, -ENODEV, -EACCES, -EINVAL */
#define CAM_IOC_STOP    0xC312          /* none */
#define CAM_IOC_FRAME   0xC313          /* struct cam_frame *; -EAGAIN, -ENODEV, -EACCES, -EPIPE */
#define CAM_IOC_CONTROL 0xC314          /* reserved: -ENOTTY */

#define CAM_F_BUSY      1u

/* The structures have no implicit padding. */
struct cam_info {                       /* 72 bytes */
    uint32_t id;                        /* never reused while the system runs */
    uint32_t flags;                     /* CAM_F_* */
    char     name[32];                  /* product name, NUL terminated */
    char     user[32];                  /* app that holds it, "" when free (and to programs that are not system apps) */
};
struct cam_mode {                       /* 16 bytes */
    uint32_t format;                    /* CAM_FMT_* */
    uint16_t width, height;
    uint32_t interval;                  /* time per frame in 100 ns (333333 = 30 per second) */
    uint32_t frame_max;                 /* largest frame in bytes */
};
struct cam_mode_list {                  /* 16 bytes */
    uint64_t out;                       /* address of an array of struct cam_mode */
    uint32_t max;                       /* entries it holds */
    uint32_t count;                     /* out: entries written */
};
struct cam_stream {                     /* 32 bytes */
    uint64_t buf[CAM_BUFFERS];          /* out: addresses of the frame buffers, read-only */
    uint32_t buf_size;                  /* out: bytes mapped per buffer */
    uint32_t mode;                      /* in: index into the mode list */
};
struct cam_frame {                      /* 32 bytes */
    uint32_t timeout_ms;                /* in: how long to wait for a new frame, 0: do not wait */
    uint32_t index;                     /* out: buffer that holds it; valid until the next CAM_IOC_FRAME or stop */
    uint32_t size;                      /* out: bytes of the frame */
    uint32_t seq;                       /* out: counts every completed frame; gaps are frames not taken */
    uint32_t flags;                     /* out: 0 */
    uint32_t reserved;                  /* 0 */
    uint64_t timestamp_us;              /* out: uptime when the frame arrived */
};

#ifdef C3_USER      /* user/lib/camera.c: 0 or a count, or a negative errno */
int c3_cam_list(struct cam_info *out, int max);
int c3_cam_open(uint32_t id);                                   /* the descriptor */
int c3_cam_ioctl(int fd, unsigned long req, void *arg);
int c3_cam_close(int fd);
#else
#include <stdbool.h>

/* ---- sources: a driver (the UVC driver, the fake camera of test builds) gives the core a table of functions.
 * The core never calls into a driver from an interrupt handler or with a spin lock held. ---- */
struct camera_sink;                     /* the stream a source writes into */
struct camera_source {
    int  (*modes)(void *dev, struct cam_mode *out, int max);    /* number written */
    /* Begin delivering frames of mode `mode` into s. 0, -ENOSPC (no bandwidth), -EIO, -ENODEV. May sleep. */
    int  (*start)(void *dev, int mode, struct camera_sink *s);
    /* No frame is delivered after it returns. Also called for an unplugged device. May sleep. */
    void (*stop)(void *dev);
    /* The core will not call the source for this device again (after camera_unregister()). May be NULL. */
    void (*release)(void *dev);
};

/* From task context. The camera id (>= 0), or -1 if the table is full. name is copied. */
int  camera_register(const char *name, const struct camera_source *src, void *dev);
/* The device is gone. Never sleeps and calls nothing of the source, so a detach callback may hold its own
 * locks: the stream is marked closed at once and the core's task stops the source and calls release(). */
void camera_unregister(int id);

/* For the source while a stream runs; callable where poll_notify() is. The fill buffer is the source's alone
 * until it hands it over. */
uint8_t *camera_fill_buffer(struct camera_sink *s, uint32_t *size);
void     camera_frame_done(struct camera_sink *s, uint32_t bytes, uint64_t timestamp_us);  /* 0 bytes: dropped */

/* ---- for the system call layer (proc/sys_cam.c) ---- */
struct camera_handle;                   /* an open camera */
struct camera_buffers;                  /* the frame buffers of one start, reference counted */

int  camera_list(struct cam_info *out, int max, bool with_user);
/* 0 and *out, or -EBUSY, -ENODEV, -EPERM (session not active), -ENOMEM. app and uid name the owner; system
 * apps are not held to the sandbox. The permission itself is checked by the system call gate. */
int  camera_open(uint32_t id, const char *app, int uid, bool system, struct camera_handle **out);
void camera_close(struct camera_handle *h);
int  camera_modes(struct camera_handle *h, struct cam_mode *out, int max);      /* number, or -errno */
/* Start mode `mode`: 0 and *bufs with one reference for the caller, or -errno */
int  camera_start(struct camera_handle *h, uint32_t mode, struct camera_buffers **bufs);
void camera_stop(struct camera_handle *h);
int  camera_take(struct camera_handle *h, struct cam_frame *f);                 /* never waits */
unsigned camera_poll(struct camera_handle *h);                                  /* POLL* bits; h is the key */

void     camera_buffers_get(struct camera_buffers *b);
void     camera_buffers_put(struct camera_buffers *b);
uint32_t camera_buffers_size(const struct camera_buffers *b);                   /* bytes of one, whole pages */
void    *camera_buffers_page(struct camera_buffers *b, uint64_t off);           /* page at off of the three in a row */
#endif
