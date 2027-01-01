/* appart.c - the icon art in a process: the kernel unpacks one copy and every process
 * maps it read-only (include/appicon.h, proc/atlas.c). And the memory of the scaled icons. */
#include "appicon.h"
#include "c3os.h"
#include "c3sys.h"

const struct appicon_art *appicon_art(void)
{
    return (const struct appicon_art *)(uintptr_t)c3_sys()->appicons;
}

void *appicon_alloc(size_t n) { return malloc(n); }
void appicon_free(void *p) { free(p); }
