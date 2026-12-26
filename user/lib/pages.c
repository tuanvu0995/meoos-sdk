/* Whole pages of a process's own, outside the heap: for a large buffer that must go back to the system as
 * soon as it is not needed (the toolkit's back buffer). Zeroed, and backed by memory only once touched. */
#include "c3os.h"
#include "c3sys.h"

void *c3_pages_map(size_t bytes)
{
    long r = (long)SC5(SYS_mmap, 0, bytes, 3 /* read, write */, 0x22 /* private, anonymous */, -1);
    return r < 0 ? NULL : (void *)r;
}

void c3_pages_unmap(void *p, size_t bytes)
{
    SC2(SYS_munmap, p, bytes);
}
