/* The system calls of include/keyapp.h (proc/sys_keyapp.c, proc/sys_keyask.c): KeyApp's own, and an app's two
 * for web passwords. */
#include "c3sys.h"
#include "keyapp.h"

int keyapp_account(char *name, size_t max)              { return (int)SC2(C3_keyapp_account, name, max); }
int keyapp_verify_password(const char *password, int *wait_s) { return (int)SC2(C3_keyapp_verify, password, wait_s); }
int keyapp_vault_dir(char *dir, size_t max, int create) { return (int)SC3(C3_keyapp_vault_dir, dir, max, create); }

int keyapp_ask(int win, const struct c3_keyapp_ask *ask) { return (int)SC3(C3_keyapp_ask, win, ask, 0); }
int keyapp_cancel(int win, int request)                 { return (int)SC3(C3_keyapp_ask, win, 0, request); }
int keyapp_take(int win, struct c3_keyapp_result *out)  { return (int)SC2(C3_keyapp_take, win, out); }

int keyapp_agent_request(struct c3_keyapp_request *out, uint32_t timeout_ms)
{
    return (int)SC3(C3_keyapp_agent, KEYAPP_AGENT_REQUEST, out, timeout_ms);
}
int keyapp_agent_attach(int win)                        { return (int)SC2(C3_keyapp_agent, KEYAPP_AGENT_ATTACH, win); }
int keyapp_agent_answer(uint32_t id, const struct c3_keyapp_result *result)
{
    return (int)SC3(C3_keyapp_agent, KEYAPP_AGENT_ANSWER, id, result);
}
int keyapp_agent_pending(uint32_t id)                 { return (int)SC2(C3_keyapp_agent, KEYAPP_AGENT_PENDING, id); }
int keyapp_ctl(int op)                                  { return (int)SC1(C3_keyapp_ctl, op); }
