/* KeyApp's own system calls (include/keyapp.h, proc/sys_keyapp.c). They answer only the KeyApp program. */
#include "c3sys.h"
#include "keyapp.h"

int keyapp_account(char *name, size_t max)              { return (int)SC2(C3_keyapp_account, name, max); }
int keyapp_verify_password(const char *password, int *wait_s) { return (int)SC2(C3_keyapp_verify, password, wait_s); }
int keyapp_vault_dir(char *dir, size_t max, int create) { return (int)SC3(C3_keyapp_vault_dir, dir, max, create); }
