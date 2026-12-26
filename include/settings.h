/* settings.h - system-wide settings: a registry of typed key/value pairs, saved in /etc/settings.conf on the
 * (writable) data partition, with a version counter apps poll to notice changes.
 *
 *   setting_get_int("ui.dark", 0)            read (the registered default is used if the key was never set)
 *   setting_set_int("ui.dark", 1)            write: visible to every app at once, saved within ~0.3 s
 *   settings_version()                       increases on every change; remember it and compare
 *
 * Keys are "group.name", up to SETTINGS_KEY_MAX - 1 bytes. A longer key is refused, never cut: a write returns
 * SETTINGS_E_KEY_LONG, a read behaves as for a key that was never set. Known keys (with defaults and ranges)
 * are in kernel/settings.c; other keys can be created freely by apps. Values: bool/int (stored as integers)
 * and strings up to 47 bytes. */
#pragma once
#include <stdint.h>

/* Bytes of a key, including the terminating 0. The longest key in use is "notify.mute.<app id>": 12 + 31 + 1.
 * Rust copy: settings::KEY_MAX. */
#define SETTINGS_KEY_MAX 44

enum { SETTINGS_E_KEY_LONG = -2 };      /* the key has SETTINGS_KEY_MAX bytes or more */

int      setting_get_int(const char *key, int def);
int      setting_get_str(const char *key, char *buf, int max);     /* length, or -1 if never set and no default */
int      setting_set_int(const char *key, int value);              /* 0, SETTINGS_E_KEY_LONG or -1 (refused, table full) */
int      setting_set_str(const char *key, const char *value);
uint32_t settings_version(void);                                   /* changes whenever any setting changes */
uint32_t setting_changed(const char *key);                         /* version at which this key last changed */
void     settings_reset(void);                                     /* back to the defaults (deletes the saved file) */
void     settings_flush(void);                                     /* write to disk now */
int      settings_list(int index, char *key, int max);             /* list keys: 0, -1 = no more; max: SETTINGS_KEY_MAX */
uint32_t setting_accent_rgb(void);
uint32_t setting_accent_for(int index);                           /* accent number 0-6 in the current light/dark theme (0xRRGGBB) */
