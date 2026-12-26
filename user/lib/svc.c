/* The switch of a background task (include/svc_syscall.h). */
#include "c3os.h"
#include "c3sys.h"
#include "svc_syscall.h"

int svc_switch(const char *name, int on) { return (int)SC2(C3_svc_switch, name, on); }
