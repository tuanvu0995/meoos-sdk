/* Settings. Reads are cached: the shared system page carries a version number that changes with every
 * setting, so an app that reads the same keys every frame makes no system call until something changed. */
#include "c3os.h"
#include "c3sys.h"
#include "c3thread.h"
#include "settings.h"
#include "uitheme.h"

#define CACHE 16
static struct { char key[SETTINGS_KEY_MAX]; int def, value; bool used; } cache[CACHE];
static uint32_t cache_version;
static int cache_next;
static struct c3_mutex cache_lock;

static int cached_int(const char *key, int def)
{
    uint32_t v = c3_sys()->settings_version;
    if (v != cache_version) { memset(cache, 0, sizeof(cache)); cache_version = v; }
    for (int i = 0; i < CACHE; i++)
        if (cache[i].used && cache[i].def == def && !strcmp(cache[i].key, key)) return cache[i].value;
    int value = def;
    SC3(C3_setting_get_int, key, def, &value);
    if (strlen(key) < sizeof(cache[0].key)) {
        int i = cache_next++ % CACHE;
        strlcpy(cache[i].key, key, sizeof(cache[i].key));
        cache[i].def = def; cache[i].value = value; cache[i].used = true;
    }
    return value;
}

int setting_get_int(const char *key, int def)
{
    c3_mutex_lock(&cache_lock);
    int value = cached_int(key, def);
    c3_mutex_unlock(&cache_lock);
    return value;
}

int setting_get_str(const char *key, char *buf, int max)
{
    long r = SC3(C3_setting_get_str, key, buf, max);
    return r < 0 ? -1 : (int)r;
}

/* The kernel's answer to a write as include/settings.h defines it. -ENAMETOOLONG alone does not say which text
 * was too long, the key or a string value. */
static int set_result(const char *key, long r)
{
    if (r == -C3_ENAMETOOLONG && strlen(key) >= SETTINGS_KEY_MAX) return SETTINGS_E_KEY_LONG;
    return r < 0 ? -1 : 0;
}

/* The next read asks the system again */
static void forget(void)
{
    c3_mutex_lock(&cache_lock);
    cache_version = 0;
    c3_mutex_unlock(&cache_lock);
}

int setting_set_int(const char *key, int value)
{
    forget();
    return set_result(key, SC2(C3_setting_set_int, key, value));
}

int setting_set_str(const char *key, const char *value) { return set_result(key, SC2(C3_setting_set_str, key, value)); }
uint32_t settings_version(void) { return c3_sys()->settings_version; }
uint32_t setting_changed(const char *key) { long r = SC1(C3_setting_changed, key); return r < 0 ? 0 : (uint32_t)r; }
void settings_reset(void) { forget(); SC1(C3_settings_ctl, 1); }
void settings_flush(void) { SC1(C3_settings_ctl, 0); }
int  settings_list(int index, char *key, int max) { return SC4(C3_settings_ctl, 2, index, key, max) < 0 ? -1 : 0; }

uint32_t setting_accent_for(int idx)
{
    static const uint32_t dark[] = UI_ACCENTS_DARK, light[] = UI_ACCENTS_LIGHT;
    if (idx < 0 || idx > 6) idx = 0;
    return setting_get_int("ui.dark", 0) ? dark[idx] : light[idx];
}

uint32_t setting_accent_rgb(void) { return setting_accent_for(setting_get_int("ui.accent", 0)); }

/* system management (System Settings); needs the "system" permission */
int sys_set_time_local(const char *text) { return SC2(C3_sys_ctl, C3_SYS_SET_TIME_LOCAL, text) < 0 ? -1 : 0; }
int sys_power(int restart) { return (int)SC1(C3_sys_ctl, restart ? C3_SYS_REBOOT : C3_SYS_POWEROFF); }
int sys_power_request(int restart) { return SC2(C3_sys_ctl, C3_SYS_END_REQUEST, restart) < 0 ? -1 : 0; }
int sys_user_add(const char *name) { return (int)SC2(C3_sys_ctl, C3_SYS_USER_ADD, name); }
int user_set_password(const char *name, const char *password) { return SC3(C3_sys_ctl, C3_SYS_USER_PASSWORD, name, password) < 0 ? -1 : 0; }
int sys_user_delete(const char *name, int delete_secrets) { return SC3(C3_sys_ctl, C3_SYS_USER_DELETE, name, delete_secrets) < 0 ? -1 : 0; }
int user_create(const char *name, const char *password, bool admin)
{
    return SC4(C3_sys_ctl, C3_SYS_USER_CREATE, name, password, admin) < 0 ? -1 : 0;
}
int user_set_full_name(const char *name, const char *full) { return SC3(C3_sys_ctl, C3_SYS_USER_FULL_NAME, name, full) < 0 ? -1 : 0; }
int user_set_autologin(const char *name, bool on) { return SC3(C3_sys_ctl, C3_SYS_USER_AUTOLOGIN, name, on) < 0 ? -1 : 0; }
int user_set_picture_image(const char *name, const uint32_t *pixels) { return SC3(C3_sys_ctl, C3_SYS_USER_PICTURE_IMAGE, name, pixels) < 0 ? -1 : 0; }
int user_set_picture(const char *name, int id) { return SC3(C3_sys_ctl, C3_SYS_USER_PICTURE, name, id) < 0 ? -1 : 0; }
int user_set_admin(const char *name, bool on) { return SC3(C3_sys_ctl, C3_SYS_USER_ADMIN, name, on) < 0 ? -1 : 0; }
void time_zone_reload(void) { SC1(C3_sys_ctl, C3_SYS_TZ_RELOAD); }
int time_sync_state(void) { return (int)SC2(C3_sys_ctl, C3_SYS_TIME_SYNC, 0); }
void time_sync_now(void) { SC2(C3_sys_ctl, C3_SYS_TIME_SYNC, 1); }
int time_server_set(const char *server) { return SC2(C3_sys_ctl, C3_SYS_TIME_SERVER, server) < 0 ? -1 : 0; }
int sys_tz_table(void *buf, int max) { return (int)SC2(C3_tz_table, buf, max); }
