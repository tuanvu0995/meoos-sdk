/* The service manager's system calls (block 0x1088-0x108F, docs/syscall-design.md). Shared by the kernel
 * (proc/sys_svc.c) and the C library for apps (user/lib/svc.c). */
#pragma once

#define C3_svc_switch 0x1088    /* (const char *name, on) */

/* The switch of an app's background task ("<app id>.<task>"): on starts it (by its own rules) and lets it start
 * from then on; off ends it and keeps it off, also after a restart. For root and System Settings. 0, or a
 * negative errno: -EACCES, -ENOENT no task of that name, -EIO the choice could not be saved. */
int svc_switch(const char *name, int on);
