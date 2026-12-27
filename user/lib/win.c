/* Windows: the app draws straight into pixels it shares with the display server; events arrive in batches */
#include "c3os.h"
#include "c3sys.h"
#include "notify.h"
#include "win.h"
#include "notify.h"

#define MAX_WINS 8
#define EV_BATCH 32
static struct uwin { struct c3_surface s; struct win_event ev[EV_BATCH]; int n, pos; bool stale; } *wins[MAX_WINS];

static struct uwin *find(int id)
{
    for (int i = 0; i < MAX_WINS; i++) if (wins[i] && wins[i]->s.id == id && id > 0) return wins[i];
    return NULL;
}

/* A free entry for a new window, or NULL */
static struct uwin *free_slot(void)
{
    for (int i = 0; i < MAX_WINS; i++) {
        if (wins[i] && wins[i]->s.id > 0) continue;
        if (!wins[i]) wins[i] = malloc(sizeof(struct uwin));
        if (!wins[i]) return NULL;
        wins[i]->n = wins[i]->pos = 0;
        wins[i]->stale = false;
        wins[i]->s.id = 0;
        return wins[i];
    }
    return NULL;
}

int win_create(const char *title, int w, int h)
{
    struct uwin *u = free_slot();
    if (!u) return -1;
    long id = SC4(C3_win_create, title ? title : "", w, h, &u->s);
    if (id < 0) { u->s.id = 0; return -1; }
    return (int)id;
}

int win_create_ex(const struct win_opts *opts)
{
    struct uwin *u = opts ? free_slot() : NULL;
    if (!u) return -1;
    long id = SC2(C3_win_create_ex, opts, &u->s);
    if (id < 0) { u->s.id = 0; return -1; }
    return (int)id;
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
    if (w->stale) {                     /* resized: the display server made new pixels, map them */
        if (SC2(C3_win_surface, id, &w->s) < 0) return -1;
        w->stale = false;
    }
    gfx_surface_init(out, (uint32_t *)w->s.px, w->s.w, w->s.h, w->s.stride);
    return 0;
}

void win_present(int id) { if (find(id)) SC1(C3_win_present, id); }
void win_present_rect(int id, int x, int y, int w, int h)
{
    if (find(id)) c3_syscall(C3_win_ctl, id, 11, x, y, w, h);
}

int win_event_fd(void) { long r = SC0(C3_win_fd); return r < 0 ? -1 : (int)r; }

int win_events_buffered(void)
{
    for (int i = 0; i < MAX_WINS; i++)
        if (wins[i] && wins[i]->s.id > 0 && wins[i]->pos < wins[i]->n) return 1;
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
    if (ev->type == WIN_EV_RESIZE) w->stale = true;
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
int  win_set_no_capture(int id, bool on) { return SC3(C3_win_ctl, id, 14, on) < 0 ? -1 : 0; }
int  win_set_document(int id, const char *path) { return SC2(C3_win_set_document, id, path) < 0 ? -1 : 0; }
int  win_take_open(char *out, int max) { long n = SC2(C3_win_take_open, out, max); return n < 0 ? -1 : (int)n; }
int  win_launch(const char *command_line) { return (int)SC1(C3_launch, command_line); }
int  win_app_exists(const char *name) { return SC1(C3_app_exists, name) == 1; }
bool win_available(void) { return c3_sys()->gui != 0; }
void win_text_input(int id, int mode) { SC3(C3_win_ctl, id, 2, mode); }
int  win_pointer_info(int id) { long r = SC2(C3_win_ctl, id, 6); return r < 0 ? -1 : (int)r; }
int  win_set_trusted(int id)
{
    long r = SC2(C3_win_ctl, id, 7);
    return !r ? 0 : r == -C3_EPERM ? WIN_ERR_PERM : -1;
}
int  win_clip_set(const char *text, int bytes) { return SC2(C3_clip_set, text, bytes) < 0 ? -1 : 0; }
int  win_clip_set_secret(const char *text, int bytes, uint32_t ttl_ms) { return SC3(C3_clip_set_secret, text, bytes, ttl_ms) < 0 ? -1 : 0; }
int  win_clip_clear_own(void) { long r = SC0(C3_clip_clear_own); return r < 0 ? 0 : (int)r; }
int  win_clip_get(char *out, int max) { long r = SC2(C3_clip_get, out, max); return r < 0 ? -1 : (int)r; }
int  win_clip_size(void) { long r = SC0(C3_clip_size); return r < 0 ? -1 : (int)r; }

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
