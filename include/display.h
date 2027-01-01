/* display.h - the one interface between the display server and whatever puts pixels on the screen:
 * a plain framebuffer (ramfb, a firmware/UEFI GOP framebuffer), virtio-gpu, or a native GPU driver.
 *
 * Model: the display server owns a persistent back buffer and, as the last step of a frame, calls
 * present() with the rectangles that changed. The driver copies them to the screen (or to its own second
 * buffer and flips). The driver never draws and the display server never needs the driver's buffers, so
 * there is no buffer acquire/age in this interface.
 *
 * There is one screen. Pixels are 32-bit 0xXXRRGGBB (DISPLAY_XRGB8888, the format of include/gfx.h).
 * All calls come from the display server task; none may be called from an interrupt handler. */
#pragma once
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>

/* Half-open rectangle in screen pixels: x0 <= x < x1, y0 <= y < y1. Shared with the display server,
 * whose own rectangle types (if any) are converted at the call into this interface. */
struct display_rect { int x0, y0, x1, y1; };

#define DISPLAY_XRGB8888   0x34325258u          /* 'XR24': little-endian bytes B, G, R, X */

/* Capabilities (struct display.caps) */
#define DISPLAY_CAP_VSYNC     (1u << 0)         /* wait_vsync() follows the real vertical blank */
#define DISPLAY_CAP_ASYNC     (1u << 1)         /* present() returns before the frame is visible (it shows
                                                   at the next vertical blank); without it the pixels are
                                                   on the screen when present() returns */
#define DISPLAY_CAP_HW_CURSOR (1u << 2)         /* the cursor_* calls work: do not draw a software cursor */

struct display_mode {
    int      width, height;     /* visible pixels; fixed while the display is open */
    int      pitch;             /* bytes per row of 'front' (>= width * 4, a multiple of 4) */
    uint32_t format;            /* DISPLAY_XRGB8888: the format present() takes */
    uint32_t refresh_mhz;       /* refresh rate in 1/1000 Hz, 0 if unknown */
    void    *front;             /* the visible buffer if the CPU may draw into it directly, else NULL.
                                   Optional shortcut for simple callers; new code uses present(). */
};

/* A full-screen image in pages of memory: for flip_pages() */
struct display_pages {
    const void *(*page)(void *obj, uint64_t off);   /* the kernel address of the page at byte 'off', NULL: none */
    void *obj;                  /* which buffer it is */
    uint64_t bytes;             /* of the buffer */
    int pitch;                  /* bytes per row, a multiple of 64 */
};

struct display {
    const char *name;
    uint32_t caps;
    struct display_mode mode;

    /* Show the pixels of 'src' (a full-screen image in mode.format, src_pitch bytes per row) inside the
     * given rectangles. The rectangles may overlap and come in any order; they are clipped to the screen.
     * n == 0 or rects == NULL means the whole screen. 'src' may be changed as soon as present() returns. */
    void (*present)(const void *src, int src_pitch, const struct display_rect *rects, int n);

    /* Optional, else NULL (both or neither), for a present() that returns before the frame is out. mark() is
     * the number of the last present() call that changed anything. presented() says whether that one is out and,
     * if so, sets *when_us (platform_time_us()) to when it, or a later one, got there; if not, the driver may
     * call wake() once when it is (from a task or an interrupt handler). A caller that is not woken asks again. */
    uint32_t (*mark)(void);
    bool (*presented)(uint32_t mark, uint64_t *when_us, void (*wake)(void));

    /* Optional, else NULL: for a display whose present() would sometimes have to wait for the device. As
     * present() if that needs no wait; else nothing is done, false, and wake() is called once when it can be. A
     * device that has been silent too long is not waited for: the call presents and returns true. */
    bool (*try_present)(const void *src, int src_pitch, const struct display_rect *rects, int n, void (*wake)(void));

    /* Optional, else NULL: for a display that flips between buffers of its own. The age of the picture in the
     * buffer the next try_present() writes into:
     *   0  unknown: pass the whole screen;
     *   1  it holds everything presented so far: pass this frame's rectangles only;
     *   k  it holds the screen as of the k-th most recent present: pass this frame's rectangles and those of
     *      the k - 1 presents before it (two buffers in steady state: 2).
     * It changes only through this interface and the driver giving the screen back: ask right before drawing. */
    uint32_t (*buffer_age)(void);

    /* Optional, else NULL (both or neither): try_present() for a caller that copies by itself, such as the GPU
     * composer whose pages are not contiguous. draw_begin() returns the buffer to draw into (mode.pitch bytes a
     * row, write only) and its age; NULL: a flip is pending, and wake() is called once when it is not.
     * draw_end() puts it on the screen; it is one present for mark() and buffer_age().
     * Every non-NULL draw_begin() must be followed by draw_end(); there is no cancel. Both are called only from
     * the display server's task, and the driver holds no lock between them. */
    void *(*draw_begin)(uint32_t *age, void (*wake)(void));
    void (*draw_end)(void);

    /* Optional, else NULL. Show the given rectangles of 'buffer', a full-screen image in mode.format of
     * mode.pitch bytes per row in physically contiguous memory the device can read (a host-visible GPU buffer is
     * that), without a copy by the CPU. Returns when they are on the screen. The device goes on reading 'buffer'
     * until the next present_buffer() of another one, release_buffer() or present(); after present() the whole
     * screen has to be presented, as present()'s own memory has not seen what the buffer showed.
     * false: refused. */
    bool (*present_buffer)(const void *buffer, const struct display_rect *rects, int n);
    /* Stop reading any buffer of present_buffer() or flip_pages(). false: the device did not answer and may still
     * read it, so it must never be freed. */
    bool (*release_buffer)(void);

    /* Optional, else NULL (all three or none, with release_buffer()): present_buffer() for a full-screen image whose
     * pages need not be contiguous, shown by a page flip and without a wait.
     * flip_pages(): 1 accepted: the device reads it from the next vertical blank on, and the one before until then.
     * 0 a flip is still pending: nothing was done, and wake() is called once when it is not. -1 refused, this buffer
     * or any: copy instead. 'changed' is what differs from the image flipped to before; the driver may have to
     * flush caches there.
     * flip_done(): is the last accepted one on the screen, so that the one before is free to be drawn into? If not,
     * wake() is called once when it is.
     * The driver may keep a buffer mapped for the next time, by 'obj', at least three at once. forget_pages() ends
     * that, for a buffer that is not on the screen. false: the device may still read it; its memory must never be
     * freed. */
    int  (*flip_pages)(const struct display_pages *image, const struct display_rect *changed, int n,
                       void (*wake)(void));
    bool (*flip_done)(void (*wake)(void));
    bool (*forget_pages)(void *obj);

    /* Sleep until the next vertical blank or until timeout_ms has passed. Returns true for a vertical
     * blank. NULL (and no DISPLAY_CAP_VSYNC): the caller paces frames with its own timer. */
    bool (*wait_vsync)(uint32_t timeout_ms);

    /* Hardware cursor, only with DISPLAY_CAP_HW_CURSOR (otherwise NULL). The image is w x h pixels of
     * 0xAARRGGBB, not premultiplied, at most 64 x 64; (hot_x, hot_y) is the pixel that points.
     * cursor_move() takes the screen position of the hot spot and shows the cursor. It may be called at
     * input rate, any number of times per frame and with no present() in between: each call takes effect
     * by itself at the next vertical blank. */
    bool (*cursor_set)(const uint32_t *argb, int w, int h, int hot_x, int hot_y);
    void (*cursor_move)(int x, int y);
    void (*cursor_hide)(void);
};

/* Find and start the best display: a native driver if one matches the hardware, else virtio-gpu, else QEMU
 * ramfb, else the framebuffer the firmware handed over. want_w x want_h is used only where the driver sets the
 * mode itself (virtio-gpu, ramfb); elsewhere the mode is what the hardware has and the caller reads it from ->mode.
 * Returns NULL if there is no display. */
const struct display *display_open(int want_w, int want_h);

/* The same for the boot screen, before multitasking: only the backends that need no tasks and no interrupts
 * (ramfb, the boot loader's framebuffer), and NULL where display_open() would choose another one. Whoever
 * opens a display first keeps it: display_open() and this one are not both to succeed (gui/splash.c). */
const struct display *display_open_early(int want_w, int want_h);

/* For whoever opened a display with display_open_early() and can now wait and sleep: a native driver takes
 * over the screen the early backend shows (same mode), else 'early' is returned. Call it at most once. */
const struct display *display_open_native(const struct display *early);

/* A platform that shows something else on the screen first (the boot log of a PC) returns from this when the
 * desktop may have it. The display server calls it once, before its first frame; no such platform: absent. */
__attribute__((weak)) void platform_screen_wait(void);
/* The next display server start is to wait: something went wrong before this boot, and its log should be seen */
__attribute__((weak)) void platform_screen_hold(void);
/* The same platform gives the screen up at once, to a question that must be seen (gui/splash.c) */
__attribute__((weak)) void platform_screen_take(void);

/* A native backend that changed what the firmware set up puts it back: before a kexec, a restart or a power-off
 * (final) and when a fault needs the firmware framebuffer. Does nothing where no such backend runs. */
void display_restore_firmware(bool final);

/* Weak hook of drivers/video/bootfb.c: see there. */
const struct display *platform_screen_gate(const struct display *d);

/* ---- for drivers ---- */

/* A linear framebuffer somebody else set up (boot loader, firmware, ramfb) */
struct display_fb_info {
    void    *base;              /* CPU address of the first pixel */
    int      width, height, pitch;
    uint32_t format;            /* DISPLAY_XRGB8888 or DISPLAY_XBGR8888 */
};
#define DISPLAY_XBGR8888   0x34324258u          /* 'XB24': bytes R, G, B, X (some firmware) */

/* The plain-framebuffer backend: present() copies rectangles into the framebuffer. One instance. */
const struct display *display_fb_open(const struct display_fb_info *fb, const char *name);

/* Copy rectangles between two full-screen XRGB8888 images (clipped to w x h; n == 0: everything) */
void display_copy_rects(void *dst, int dst_pitch, const void *src, int src_pitch, int w, int h,
                        const struct display_rect *rects, int n);

/* The native driver of this machine's GPU: linked in, or a module that comes with the root file system. */
struct display_native {
    const struct display *(*open)(void);    /* NULL: the firmware did not light the screen on this GPU */
    void (*restore)(bool final);            /* display_restore_firmware(); NULL: nothing to put back */
    /* Page flips, set or only asked for, and the vertical blanks and lost flips counted so far (each may be NULL).
     * False: not the state asked for, or the driver does not have the screen. NULL: it has no flips. */
    bool (*flips)(bool set, bool on, uint32_t *frames, uint32_t *lost);
    /* The panel's brightness in percent, set (0..100) or only read (-1); -1: no control. NULL: it has none. */
    int (*brightness)(int percent);
};
/* From the driver's start function. The first one stays; false for any other. */
bool display_native_register(const struct display_native *driver);
/* The driver's flips(); false without a driver */
bool display_native_flips(bool set, bool on, uint32_t *frames, uint32_t *lost);
/* The screen's brightness in percent: set (0..100, the driver keeps a minimum) or only read (-1). Returns the
 * brightness now, or -1 when no driver controls it. */
int  display_brightness(int percent);
/* A module faulted: if the native driver is in this memory, it is not called again and the screen keeps the picture
 * it has. From the trap handler. */
void display_module_lost(const void *start, size_t size);
bool display_native_is_lost(void);      /* for a task of the driver's own that outlives such a fault */

/* Backends that display_open() tries: the native driver above if one is registered, then these, in this order. A
 * platform links the ones it has (SOC_SRCS in its soc.mk); display_open() refers to them weakly and skips those that
 * are not in the image.
 *   vgpu_display_open   virtio-gpu (drivers/vgpu_display.c)
 *   ramfb_display_open  QEMU ramfb (drivers/display.c)
 *   bootfb_display_open the framebuffer the boot loader handed over, include/bootfb.h (drivers/video/bootfb.c) */
const struct display *vgpu_display_open(int w, int h);
const struct display *ramfb_display_open(int w, int h);
const struct display *bootfb_display_open(void);
/* A virtio-gpu is on the bus (found without using it) */
bool vgpu_device_present(void);
