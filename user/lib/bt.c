/* Bluetooth for System Settings (include/bt_service.h): the two system calls. Other programs get -13. */
#include "c3os.h"
#include "c3sys.h"
#include "bt_service.h"

int c3_bt_status(struct c3_bt_status *out)                { return (int)SC1(C3_bt_status, out); }
int c3_bt_request(int op, const struct c3_bt_target *t)   { return (int)SC2(C3_bt_request, op, t); }
