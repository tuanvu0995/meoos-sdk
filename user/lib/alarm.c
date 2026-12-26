/* Alarms for programs (include/alarm.h): the four calls an app makes, as system calls. The kernel takes
 * the app and the user from its own record of the caller. Results: 0 or a count, or a negative ALARM_E_*. */
#include "c3os.h"
#include "c3sys.h"
#include "alarm.h"

int alarm_app_set(const struct alarm *a)             { return (int)SC1(C3_alarm_set, a); }
int alarm_app_cancel(const char *key)                { return (int)SC1(C3_alarm_cancel, key); }
int alarm_app_list(struct alarm *out, int max)       { return (int)SC2(C3_alarm_list, out, max); }
int alarm_app_dismiss(const char *key, int snooze)   { return (int)SC2(C3_alarm_dismiss, key, snooze); }
