/* App permissions for programs (include/sandbox.h, docs/sandbox-design.md): the same names as in the kernel,
 * on top of the system calls 0x1050-0x105F. Nothing here decides anything: the kernel checks every call. */
#include "c3os.h"
#include "c3sys.h"
#include "sandbox.h"

int  sbx_current(void)           { return SC1(C3_sbx_info, SBX_INFO_SELF) > 0 ? 0 : SBX_APP_SYSTEM; }
int  sbx_status(int perm)        { return (int)SC1(C3_sbx_status, perm); }
bool sbx_ask(int perm)           { return SC1(C3_sbx_request, perm) == SBX_ALLOW; }
uint32_t sbx_version(void)       { return (uint32_t)SC1(C3_sbx_info, SBX_INFO_VERSION); }
int  sbx_app_dir(char *out, int max) { long r = SC3(C3_sbx_info, SBX_INFO_APP_DIR, out, max); return r < 0 ? -1 : (int)r; }
int  sbx_home(char *out, int max)    { long r = SC3(C3_sbx_info, SBX_INFO_HOME, out, max); if (r < 0 && max > 0) out[0] = 0; return r < 0 ? -1 : (int)r; }

int  sbx_restrict_player(void)   { return (int)SC1(C3_sbx_restrict, C3_RESTRICT_PLAYER); }

/* system apps */
int  sbx_apps(struct sbx_app_info *out, int max)       { long r = SC2(C3_sbx_apps, out, max); return r < 0 ? 0 : (int)r; }
int  sbx_query(const char *app_id, int perm)           { long r = SC2(C3_sbx_query, app_id, perm); return r < 0 ? SBX_DENY : (int)r; }
int  sbx_request_for(const char *app_id, int perm)     { long r = SC2(C3_sbx_request_for, app_id, perm); return r < 0 ? SBX_DENY : (int)r; }
/* System Settings */
int  sbx_set_id(const char *app_id, int perm, int state) { return SC3(C3_sbx_set, app_id, perm, state) < 0 ? -1 : 0; }
int  sbx_developer(void)                                 { return SC1(C3_sbx_developer, SBX_DEV_GET) > 0; }
int  sbx_developer_set(bool on)                          { return SC1(C3_sbx_developer, on ? SBX_DEV_ON : SBX_DEV_OFF) < 0 ? -1 : 0; }
int  sbx_reset_all(void)                               { return SC0(C3_sbx_reset_all) < 0 ? -1 : 0; }
int  sbx_reset_id(const char *app_id)                  { return SC1(C3_sbx_reset, app_id) < 0 ? -1 : 0; }
/* the prompt service */
int  sbx_prompt_wait(struct sbx_prompt *out, uint32_t timeout_ms) { return (int)SC2(C3_sbx_prompt_wait, out, timeout_ms); }
bool sbx_prompt_pending(uint32_t serial)               { return SC2(C3_sbx_info, SBX_INFO_PROMPT_PENDING, serial) > 0; }
void sbx_prompt_answer(uint32_t serial, int allow)     { SC2(C3_sbx_prompt_answer, serial, allow); }
