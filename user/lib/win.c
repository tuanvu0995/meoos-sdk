/* Windows: the app draws straight into pixels it shares with the display server; events arrive in batches */
#include "c3os.h"
#include "c3sys.h"
#include "notify.h"
#include "win.h"
#include "notify.h"

#define EV_BATCH 32
/* One entry per window the program has open, and those of closed ones for the next. A list: entries are
 * added and never moved or freed, so another thread may look through it meanwhile. */
static struct uwin { struct c3_surface s; struct win_event ev[EV_BATCH]; int n, pos; bool stale, two;
                     int32_t scale, lw, lh;          /* interface size of the buffer and the logical client size */
                     struct uwin *next; } *wins;

static struct uwin *find(int id)
{
    for (struct uwin *u = wins; id > 0 && u; u = u->next) if (u->s.id == id) return u;
    return NULL;
}

/* A free entry for a new window, or NULL: no memory */
static struct uwin *free_slot(void)
{
    struct uwin *u = wins, **at = &wins;
    for (; u && u->s.id > 0; u = u->next) at = &u->next;
    bool fresh = !u;
    if (fresh) u = malloc(sizeof(*u));
    if (!u) return NULL;
    u->n = u->pos = 0;
    u->stale = u->two = false;
    u->scale = 0;
    u->s.id = 0;
    if (fresh) { u->next = NULL; __atomic_store_n(at, u, __ATOMIC_RELEASE); }
    return u;
}

int win_create(const char *title, int w, int h)
{
    struct uwin *u = free_slot();
    if (!u) return -1;
    long id = SC4(C3_win_create, title ? title : "", w, h, &u->s);
    if (id < 0) { u->s.id = 0; return -1; }
    return (int)id;
}

/* A system from before windows in real pixels refuses the flag: the window is then made without it */
int win_create_ex(const struct win_opts *opts)
{
    struct uwin *u = opts ? free_slot() : NULL;
    if (!u) return -1;
    long id = SC2(C3_win_create_ex, opts, &u->s);
    if (id == -C3_EINVAL && opts->size >= WIN_OPTS_MIN && opts->flags & WIN_F_REAL_PIXELS) {
        struct win_opts plain = { 0 };
        memcpy(&plain, opts, opts->size < sizeof(plain) ? opts->size : sizeof(plain));
        plain.size = sizeof(plain);
        plain.flags &= ~(uint32_t)WIN_F_REAL_PIXELS;
        id = SC2(C3_win_create_ex, &plain, &u->s);
    }
    if (id < 0) { u->s.id = 0; return -1; }
    u->stale = true;                /* the size in percent comes with the surface */
    return (int)id;
}

/* The window's pixels, mapped anew, and what they are in logical terms */
static int fetch(struct uwin *w)
{
    struct c3_surface_scaled out;
    long r = SC2(C3_win_surface_scaled, w->s.id, &out);
    if (r == -C3_ENOSYS) {
        if (SC2(C3_win_surface, w->s.id, &w->s) < 0) return -1;
        w->scale = 100;
        w->lw = w->s.w; w->lh = w->s.h;
        return 0;
    }
    if (r < 0) return -1;
    w->s = out.s;
    w->scale = out.scale; w->lw = out.w; w->lh = out.h;
    return 0;
}

void win_close(int id)
{
    struct uwin *w = find(id);
    if (!w) return;
    SC1(C3_win_close, id);
    w->s.id = 0;
}

int win_surface(int id, struct gfx_surface *out)
{
    struct uwin *w = find(id);
    if (!w) return -1;
    /* resized or another size: the server made new pixels, map them. With a second buffer a swap changes which
     * one is the front, so it is asked every time */
    if (w->stale || w->two || !w->scale) {
        if (fetch(w) < 0) return -1;
        w->stale = false;
    }
    gfx_surface_init(out, (uint32_t *)w->s.px, w->s.w, w->s.h, w->s.stride);
    gfx_set_scale(out, w->scale);
    return 0;
}

int win_client_size(int id, int *w, int *h)
{
    struct uwin *u = find(id);
    if (!u || ((u->stale || !u->scale) && fetch(u) < 0)) return -1;
    u->stale = false;
    *w = u->lw; *h = u->lh;
    return 0;
}

int ui_scale_prepare(int percent) { return SC1(C3_ui_scale_prepare, percent) < 0 ? -1 : 0; }

void win_present(int id) { if (find(id)) SC1(C3_win_present, id); }
void win_present_rect(int id, int x, int y, int w, int h)
{
    if (find(id)) c3_syscall(C3_win_ctl, id, 11, x, y, w, h);
}

int win_request_frame(int id, int x, int y, int w, int h)
{
    if (!find(id)) return -1;
    long r = c3_syscall(C3_win_ctl, id, 19, x, y, w, h);
    return r < 0 ? -1 : (int)r;
}

static int back(int id, int op, struct gfx_surface *out)
{
    struct uwin *w = find(id);
    if (!w) return WIN_BUF_GONE;
    struct c3_surface s;
    long r = SC3(C3_win_ctl, id, op, &s);
    if (r <= 0) return r == -C3_ENOMEM ? WIN_BUF_NOMEM : r == -C3_EBUSY ? WIN_BUF_BUSY : WIN_BUF_GONE;
    w->two = true;
    gfx_surface_init(out, (uint32_t *)s.px, s.w, s.h, s.stride);
    gfx_set_scale(out, w->scale);      /* of the front's size: win_surface() comes first */
    return (int)r;
}

int win_buffer_add(int id, struct gfx_surface *out) { return back(id, 20, out); }
int win_back(int id, struct gfx_surface *out) { return back(id, 21, out); }

int win_frame_taken(int id, int serial, uint32_t wait_us)
{
    long r = find(id) ? SC4(C3_win_ctl, id, 24, serial, wait_us) : -1;
    return r < 0 ? -1 : (int)r;
}

int win_flip(int id, int generation, int x, int y, int w, int h)
{
    if (!find(id)) return -1;
    const struct win_rect r = { x, y, w, h };
    long serial = SC4(C3_win_ctl, id, 22, generation, &r);
    return serial < 0 ? -1 : (int)serial;
}

int win_buffer_drop(int id)
{
    if (!find(id)) return WIN_BUF_GONE;
    long r = SC2(C3_win_ctl, id, 23);
    return !r ? 0 : r == -C3_EBUSY ? WIN_BUF_BUSY : WIN_BUF_GONE;
}

int win_gpu_attach(int id, const struct win_gpu_buffer *b) { return (int)SC3(C3_win_ctl, id, 26, b); }
int win_gpu_present(int id, const struct win_gpu_frame *f) { return (int)SC3(C3_win_ctl, id, 27, f); }
int win_gpu_detach(int id, int slot) { return (int)SC3(C3_win_ctl, id, 28, slot); }

int win_event_fd(void) { long r = SC0(C3_win_fd); return r < 0 ? -1 : (int)r; }

int win_events_buffered(void)
{
    for (const struct uwin *u = wins; u; u = u->next)
        if (u->s.id > 0 && u->pos < u->n) return 1;
    return 0;
}

/* 1 = event, 0 = timeout (timeout 0: nothing waiting), -1 = the window is gone */
int win_wait(int id, struct win_event *ev, uint32_t timeout_ms)
{
    struct uwin *w = find(id);
    if (!w) return -1;
    if (w->pos >= w->n) {
        long r = SC5(C3_win_wait, id, w->ev, EV_BATCH, timeout_ms, 0);
        if (r < 0) return -1;
        if (r == 0) return 0;
        w->n = (int)r; w->pos = 0;
    }
    *ev = w->ev[w->pos++];
    if (ev->type == WIN_EV_RESIZE || ev->type == WIN_EV_SCALE) w->stale = true;
    return 1;
}

int win_wait_any(const int *ids, int n, uint32_t timeout_ms)
{
    if (!ids || n < 1 || n > WIN_WAIT_ANY_MAX) return -1;
    for (int i = 0; i < n; i++)
        for (int k = 0; k < i; k++) if (ids[k] == ids[i]) return -1;
    for (int i = 0; i < n; i++) {           /* events taken from the kernel in a batch but not handed out yet */
        struct uwin *w = find(ids[i]);
        if (!w || w->pos < w->n) return ids[i];
    }
    long r = SC3(C3_win_wait_any, ids, n, timeout_ms);
    return r < 0 ? -1 : (int)r;
}

void win_set_resizable(int id) { SC2(C3_win_ctl, id, 1); }
int  win_begin_move(int id) { return SC2(C3_win_ctl, id, 3) < 0 ? -1 : 0; }
/* The new pixels exist when the call returns, so the next win_surface() maps them, as it does in the kernel */
int  win_resize(int id, int w, int h)
{
    struct uwin *u = find(id);
    if (!u || SC4(C3_win_ctl, id, 4, w, h) < 0) return -1;
    u->stale = true;
    return 0;
}
int  win_get_rect(int id, struct win_rect *out) { return SC3(C3_win_ctl, id, 5, out) < 0 ? -1 : 0; }
int  win_set_over(int id, int base) { return SC3(C3_win_ctl, id, 8, base) < 0 ? -1 : 0; }
void win_set_min_size(int id, int w, int h) { SC4(C3_win_ctl, id, 10, w, h); }
bool win_minimized(int id)
{
    struct win_rect r;
    long state = SC3(C3_win_ctl, id, 5, &r);
    return state > 0 && (state & 1);
}
/* In the same answer, which a restricted player may ask for */
bool win_is_fullscreen(int id)
{
    struct win_rect r;
    long state = SC3(C3_win_ctl, id, 5, &r);
    return state > 0 && (state & 2);
}
int win_set_fullscreen(int id, int on)
{
    long r = SC2(C3_win_set_fullscreen, id, on);
    /* the pixels of the new size exist when the call returns, as after win_resize() */
    struct uwin *u = find(id);
    if (!r && u) u->stale = true;
    return (int)r;
}
int  win_hide_pointer(int id) { return SC2(C3_win_ctl, id, 17) < 0 ? -1 : 0; }
int  win_set_pointer_lock(int id, int on) { return (int)SC3(C3_win_ctl, id, 25, on); }
int win_raise(int id)
{
    long r = SC2(C3_win_ctl, id, 9);
    return r >= 0 ? 0 : r == -C3_EPERM ? WIN_ERR_PERM : -1;
}
int  win_set_tabs_width(int id, int width) { return SC3(C3_win_ctl, id, 18, width) < 0 ? -1 : 0; }
int  win_hold_close(int id, const char *text) { return SC3(C3_win_ctl, id, 13, text ? text : "") < 0 ? -1 : 0; }
void win_set_title(int id, const char *title) { SC2(C3_win_set_title, id, title); }
void win_set_menus(int id, const char *spec) { SC2(C3_win_set_menus, id, spec); }
void win_screen_size(int *w, int *h) { *w = c3_sys()->screen_w; *h = c3_sys()->screen_h; }
void win_work_area(struct win_rect *out)
{
    if (SC1(C3_win_work_area, out) < 0) *out = (struct win_rect){ 0, 0, c3_sys()->screen_w, c3_sys()->screen_h };
}
int  win_list(struct win_list_item *out, int max) { long n = SC2(C3_win_list, out, max); return n < 0 ? -1 : (int)n; }
int  win_list_icon(int id, void *out, int max) { long n = SC3(C3_win_list_icon, id, out, max); return n < 0 ? -1 : (int)n; }
int  win_thumbnail(int id, uint32_t *pixels, int max, int *w, int *h)
{
    int size[2] = { 0, 0 };
    long r = SC4(C3_win_thumbnail, id, pixels, max, size);
    if (r < 0) return r == -C3_EAGAIN ? WIN_THUMB_LATER : WIN_THUMB_REFUSED;
    *w = size[0];
    *h = size[1];
    return 0;
}
int  win_set_cursor(int id, int shape) { return SC3(C3_win_ctl, id, 15, shape) < 0 ? -1 : 0; }
int  win_set_no_capture(int id, bool on) { return SC3(C3_win_ctl, id, 14, on) < 0 ? -1 : 0; }
int  win_set_recording(int id, bool on) { return SC3(C3_win_ctl, id, 16, on) < 0 ? -1 : 0; }
int  win_set_document(int id, const char *path) { return SC2(C3_win_set_document, id, path) < 0 ? -1 : 0; }
int  win_take_open(char *out, int max) { long n = SC2(C3_win_take_open, out, max); return n < 0 ? -1 : (int)n; }
int  win_launch(const char *command_line) { return (int)SC1(C3_launch, command_line); }
int  win_show_in_files(int fd) { return SC1(C3_show_in_files, fd) < 0 ? -1 : 0; }
int  win_app_exists(const char *name) { return SC1(C3_app_exists, name) == 1; }
int  win_app_list_at(int index, struct win_app *out) { return SC2(C3_app_list, index, out) == 1; }
bool win_available(void) { return c3_sys()->gui != 0; }
void win_text_input(int id, int mode) { SC3(C3_win_ctl, id, 2, mode); }
int  win_pointer_info(int id) { long r = SC2(C3_win_ctl, id, 6); return r < 0 ? -1 : (int)r; }
int  win_set_trusted(int id)
{
    long r = SC2(C3_win_ctl, id, 7);
    return !r ? 0 : r == -C3_EPERM ? WIN_ERR_PERM : -1;
}
int win_drag_begin(int id, const struct win_drag_desc *desc) { return SC2(C3_win_drag_begin, id, desc) < 0 ? -1 : 0; }
int win_drag_answer(int id, int op, int word) { return SC3(C3_win_drag_answer, id, op, word) < 0 ? -1 : 0; }
int win_drag_take(uint32_t token, void *out, int max) { long r = SC3(C3_win_drag_take, token, out, max); return r < 0 ? -1 : (int)r; }
int win_drag_open(uint32_t token, int index) { long r = SC2(C3_win_drag_open, token, index); return r < 0 ? -1 : (int)r; }
int win_drag_peek(uint32_t serial, void *out, int max) { long r = SC3(C3_win_drag_peek, serial, out, max); return r < 0 ? -1 : (int)r; }

int  win_clip_set(const char *text, int bytes) { return SC2(C3_clip_set, text, bytes) < 0 ? -1 : 0; }
int  win_clip_set_secret(const char *text, int bytes, uint32_t ttl_ms) { return SC3(C3_clip_set_secret, text, bytes, ttl_ms) < 0 ? -1 : 0; }
int  win_clip_clear_own(void) { long r = SC0(C3_clip_clear_own); return r < 0 ? 0 : (int)r; }
int  win_clip_get(char *out, int max) { long r = SC2(C3_clip_get, out, max); return r < 0 ? -1 : (int)r; }
int  win_clip_size(void) { long r = SC0(C3_clip_size); return r < 0 ? -1 : (int)r; }
int  win_clip_has(void) { long r = SC0(C3_clip_has); return r < 0 ? -1 : (int)r; }

/* Notifications (include/notify.h) */
bool notify_get(int index, struct notify_item *out) { return SC3(C3_notify_ctl, C3_NOTIFY_GET, index, out) == 1; }
bool notify_muted(const char *app, bool system) { return SC3(C3_notify_ctl, C3_NOTIFY_MUTED, app, system) == 1; }
int  notify_set_muted(const char *app, bool system, bool muted) { return SC4(C3_notify_ctl, C3_NOTIFY_SET_MUTED, app, muted, system) < 0 ? -1 : 0; }
int  notify_post_n(int kind, const char *title, int title_len, const char *body, int body_len)
{
    long r = SC5(C3_notify_post, title, title_len, body, body_len, kind);
    return r == -C3_EACCES ? NOTIFY_DENIED : (int)r;    /* the system call layer refuses an app without the permission */
}

/* Software Update (include/update.h) */
struct update_info;
struct update_progress;
int  update_get_info(struct update_info *out) { return (int)SC2(C3_update, C3_UPDATE_INFO, out); }
void update_get_progress(struct update_progress *out) { SC2(C3_update, C3_UPDATE_PROGRESS, out); }
int  update_apply_start(const char *path) { return (int)SC2(C3_update, C3_UPDATE_APPLY, path); }
int  update_restart(void) { return (int)SC1(C3_update, C3_UPDATE_RESTART); }

/* ---- capture (include/win.h) ---- */
static int capture_code(long r)
{
    switch (r) {
    case -C3_ENODEV: return WIN_CAP_NODISPLAY;
    case -C3_EACCES: case -C3_EPERM: return WIN_CAP_DENIED;
    case -C3_EAGAIN: case -C3_ENOMEM: return WIN_CAP_BUSY;
    case -C3_EBUSY:  return WIN_CAP_LOCKED;
    case -C3_ENOENT: return WIN_CAP_NOWIN;
    case -C3_ERANGE: return WIN_CAP_SIZE;
    default:         return WIN_CAP_BAD;
    }
}

int win_capture(const struct win_capture_req *req, uint32_t *dst, int dst_pitch, int dst_w, int dst_h,
                struct win_capture_info *out)
{
    long r = c3_syscall(C3_win_capture, (long)req, (long)dst, dst_pitch, dst_w, dst_h, (long)out);
    return r < 0 ? capture_code(r) : 0;
}

int win_capture_targets(struct win_capture_target *out, int max)
{
    long r = SC2(C3_win_capture_targets, out, max);
    return r < 0 ? capture_code(r) : (int)r;
}
