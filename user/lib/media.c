/* What plays, for apps: the functions of include/media.h on top of the system calls (proc/sys_media.c). */
#include "c3os.h"
#include "c3sys.h"
#include "media.h"

int media_publish(const struct media_info *info) { return (int)SC1(C3_media_publish, info); }

int media_wait(uint32_t *button, uint32_t timeout_ms) { return (int)SC2(C3_media_wait, button, timeout_ms); }
