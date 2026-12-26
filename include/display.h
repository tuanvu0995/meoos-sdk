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

struct display {
    const char *name;
    uint32_t caps;
    struct display_mode mode;

    /* Show the pixels of 'src' (a full-screen image in mode.format, src_pitch bytes per row) inside the
     * given rectangles. The rectangles may overlap and come in any order; they are clipped to the screen.
     * n == 0 or rects == NULL means the whole screen. 'src' may be changed as soon as present() returns. */
    void (*present)(const void *src, int src_pitch, const struct display_rect *rects, int n);

    /* Optional, else NULL. Show the given rectangles of 'buffer', a full-screen image in mode.format of
     * mode.pitch bytes per row in physically contiguous memory the device can read (a host-visible GPU buffer is
     * that), without a copy by the CPU. Returns when they are on the screen. The device goes on reading 'buffer'
     * until the next present_buffer() of another one, release_buffer() or present(); after present() the whole
     * screen has to be presented, as present()'s own memory has not seen what the buffer showed.
     * false: refused. */
    bool (*present_buffer)(const void *buffer, const struct display_rect *rects, int n);
    /* Stop reading any buffer of present_buffer(). false: the device did not answer and may still read it, so
     * it must never be freed. */
    bool (*release_buffer)(void);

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

/* Backends that display_open() tries, in this order. A platform links the ones it has (SOC_SRCS in its
 * soc.mk); display_open() refers to them weakly and skips those that are not in the image.
 *   intel_igd_open      native Intel integrated graphics (drivers/intel/); declines unless the firmware lit
 *                       the screen on that GPU
 *   vgpu_display_open   virtio-gpu (drivers/vgpu_display.c)
 *   ramfb_display_open  QEMU ramfb (drivers/display.c)
 *   bootfb_display_open the framebuffer the boot loader handed over, include/bootfb.h (drivers/video/bootfb.c) */
const struct display *intel_igd_open(void);
const struct display *vgpu_display_open(int w, int h);
const struct display *ramfb_display_open(int w, int h);
const struct display *bootfb_display_open(void);
/* A virtio-gpu is on the bus (found without using it) */
bool vgpu_device_present(void);
