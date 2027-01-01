/* /dev/compose (docs/gpu-compositor.md): what the display server and the composer process say to each other.
 * Used by the kernel and by programs. */
#pragma once
#include <stdint.h>

#define COMPOSE_WAIT        0x4301u     /* ioctl(struct compose_frame *): sleep until a frame is wanted */
#define COMPOSE_DONE        0x4302u     /* ioctl(const struct compose_done *): here it is */

/* For a composer that can read the GPU buffers of other programs (layers with a buffer id of COMPOSE_GPU_FIRST and
 * up). Its frames are struct compose_frame whole; COMPOSE_WAIT fills it up to 'ngpu'. */
#define COMPOSE_WAIT_GPU    0x4303u     /* ioctl(struct compose_frame *): as COMPOSE_WAIT */
#define COMPOSE_BUFFER      0x4304u     /* ioctl(id): a read-only dma-buf descriptor of a buffer in the last frame's
                                         * list, or ENOENT: it is gone, and so is the frame that named it */
#define COMPOSE_REFUSE      0x4305u     /* ioctl(id): the driver does not take it: no frame names it again */

#define COMPOSE_DAMAGE_MAX  16
#define COMPOSE_LAYERS_MAX  96
#define COMPOSE_UPLOAD_MAX  32
#define COMPOSE_COPY_MAX    32
#define COMPOSE_WINDOWS_MAX 32          /* window buffers: ids 2 .. 2 + COMPOSE_WINDOWS_MAX - 1 */

#define COMPOSE_GPU_MAX     32          /* GPU buffers at one time */
#define COMPOSE_GPU_LAYERS  8           /* and those the layers of one frame name */
#define COMPOSE_GPU_FIRST   0x10000u    /* their ids: never used for another buffer */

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

/* With a layer per window the composer copies what an app presented from the window's own pixels (buffer
 * 2 and up, mapped read-only) into the window room of buffer 1: the display server copies nothing. A window
 * buffer of a generation stays the same pages; a new generation is other pages, which are mapped again. */
struct compose_copy {
    uint32_t buffer, generation;
    uint32_t bytes;                         /* of the window buffer: what to map */
    int32_t  src_x, src_y, src_stride;      /* in the window buffer; stride in pixels */
    int32_t  x, y, w, h;                    /* where in buffer 1 */
};

/* A GPU buffer that this frame or a later one reads. One that is no longer listed has to be let go. */
struct compose_gpu {
    uint32_t id, pad;
    uint64_t bytes;                         /* of the whole buffer */
    uint64_t offset;                        /* where the picture begins; a layer's src_x and src_y count from here */
};

struct compose_frame {
    uint32_t seq, width, height;            /* of the screen, and of the buffer to hand back (pitch width * 4) */
    uint32_t ndamage, nlayers;
    uint32_t rows, generation;              /* of buffer 1. A new generation: another buffer, map it again */
    uint32_t nupload;
    int32_t  damage[COMPOSE_DAMAGE_MAX][4]; /* what to compose again, on the screen: x0, y0, x1, y1 */
    int32_t  upload[COMPOSE_UPLOAD_MAX][4]; /* what changed in buffer 1 since the last frame, likewise */
    struct compose_layer layers[COMPOSE_LAYERS_MAX];
    uint32_t ncopy;                         /* done after the uploads */
    uint32_t pad;
    struct compose_copy copy[COMPOSE_COPY_MAX];
    /* of every window buffer, 0: none. A mapping of another generation is stale: unmap it */
    uint32_t window_generation[COMPOSE_WINDOWS_MAX];
    /* COMPOSE_WAIT_GPU only */
    uint32_t ngpu, pad2;
    struct compose_gpu gpu[COMPOSE_GPU_MAX];
};

struct compose_done {
    uint32_t seq;                           /* of the frame */
    uint32_t handle;                        /* a mappable buffer of /dev/gpu0 with the whole screen in it */
    int32_t  gpu_fd;                        /* the file the handle is of */
    uint32_t pad;
    /* where the composer's time went, for the log of a late frame */
    uint32_t upload_us, submit_us, fence_us, copy_us;
};

/* mmap(PROT_READ, MAP_SHARED) of /dev/compose at buffer << 32 maps that buffer of a layer; a window buffer
 * is asked for with its generation, and refused (EINVAL) once that is not the current one any more */
#define COMPOSE_OFFSET(buffer)  ((uint64_t)(buffer) << 32)
#define COMPOSE_WINDOW_OFFSET(buffer, generation)  (COMPOSE_OFFSET(buffer) | (uint64_t)((generation) & 0xFFFFFu) << 12)
