/* /dev/compose (docs/gpu-compositor.md): what the display server and the composer process say to each other.
 * Used by the kernel and by programs. */
#pragma once
#include <stdint.h>

#define COMPOSE_WAIT        0x4301u     /* ioctl(struct compose_frame *): sleep until a frame is wanted */
#define COMPOSE_DONE        0x4302u     /* ioctl(const struct compose_done *): here it is */

#define COMPOSE_DAMAGE_MAX  16
#define COMPOSE_LAYERS_MAX  96
#define COMPOSE_UPLOAD_MAX  32

#define COMPOSE_OPAQUE      255

/* Buffer 1 has the screen's width and compose_frame.rows rows: the display server's picture of the screen, the
 * pictures of the windows in a transition, and, with a layer per window, the window room. */
#define COMPOSE_WINDOW_SCREENS  2           /* the window room, in screens */
#define COMPOSE_ROWS_MAX(height)  ((2 + COMPOSE_WINDOW_SCREENS) * (height))

/* compose_layer.flags: the low byte is the radius of all four corners on the screen (0: square) */
#define COMPOSE_RADIUS      0xFFu
#define COMPOSE_SCREEN      0x100u      /* the source of a pixel is the screen's own picture at that place */

/* A layer, drawn over the ones before it: the source rectangle of 'buffer' (0: the colour) placed at x, y,
 * scaled to w x h (bilinear), mixed by 'opacity' and by the coverage of its rounded corners, nothing outside
 * 'clip'. The source rectangle starts at pixel src_x of row src_y. */
struct compose_layer {
    uint32_t buffer, colour;                /* colour: 0x00RRGGBB */
    int32_t  x, y, w, h;
    int32_t  src_x, src_y, src_w, src_h, src_stride;    /* stride in pixels */
    int32_t  clip[4];                       /* x0, y0, x1, y1 on the screen, half open */
    uint16_t opacity, flags;
};

struct compose_frame {
    uint32_t seq, width, height;            /* of the screen, and of the buffer to hand back (pitch width * 4) */
    uint32_t ndamage, nlayers;
    uint32_t rows, generation;              /* of buffer 1. A new generation: another buffer, map it again */
    uint32_t nupload;
    int32_t  damage[COMPOSE_DAMAGE_MAX][4]; /* what to compose again, on the screen: x0, y0, x1, y1 */
    int32_t  upload[COMPOSE_UPLOAD_MAX][4]; /* what changed in buffer 1 since the last frame, likewise */
    struct compose_layer layers[COMPOSE_LAYERS_MAX];
};

struct compose_done {
    uint32_t seq;                           /* of the frame */
    uint32_t handle;                        /* a mappable buffer of /dev/gpu0 with the whole screen in it */
    int32_t  gpu_fd;                        /* the file the handle is of */
    uint32_t pad;
    /* where the composer's time went, for the log of a late frame */
    uint32_t upload_us, submit_us, fence_us, copy_us;
};

/* mmap(PROT_READ, MAP_SHARED) of /dev/compose at buffer << 32 maps that buffer of a layer */
#define COMPOSE_OFFSET(buffer)  ((uint64_t)(buffer) << 32)
