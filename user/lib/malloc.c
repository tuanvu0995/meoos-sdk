/* Heap of a process: first fit over one arena that grows with brk and gives memory back when a large
 * block at its end becomes free. Blocks are 16-byte aligned. */
#include "c3os.h"
#include "c3sys.h"
#include "c3thread.h"

struct hdr { uint64_t size; uint64_t magic; };      /* size includes the header; bit 0 = in use */
#define HMAGIC 0xC305C305A110Cull
#define USED(h)  ((h)->size & 1u)
#define SIZE(h)  ((h)->size & ~15ull)
#define NEXT(h)  ((struct hdr *)((uint8_t *)(h) + SIZE(h)))
#define GROW     (64u * 1024)
#define TRIM     (1024u * 1024)

static struct hdr *first, *end, *hint;
/* One lock for the heap, not taken while the process has a single thread */
static struct c3_mutex heap_lock;
static void lock(void)   { if (__c3_threaded) c3_mutex_lock(&heap_lock); }
static void unlock(void) { if (__c3_threaded) c3_mutex_unlock(&heap_lock); }

static bool grow(uint64_t need)
{
    uint64_t add = (need + GROW - 1) & ~(uint64_t)(GROW - 1);
    uint64_t cur = (uint64_t)SC1(SYS_brk, 0);
    if (!first) { cur = (cur + 15) & ~15ull; first = end = hint = (struct hdr *)cur; }
    uint64_t want = (uint64_t)end + add;
    if ((uint64_t)SC1(SYS_brk, want) < want) return false;
    end->size = add;                                /* the new space is one free block */
    end->magic = HMAGIC;
    end = (struct hdr *)want;
    return true;
}

/* No request this large can be met (the heap area of a process is 256 MB), and refusing it here keeps every
 * sum below (header, rounding, growth) far from wrapping around */
#define MALLOC_MAX ((size_t)1 << 32)

int *__errno_location(void);    /* user/lib/thread.c: each thread's own; set by the allocator only, system calls
                                 * return -C3_E* themselves */

static void *no_memory(void)
{
    *__errno_location() = C3_ENOMEM;
    return NULL;
}

static void *take(size_t n)
{
    if (n > MALLOC_MAX) return no_memory();
    uint64_t need = (n + sizeof(struct hdr) + 15) & ~15ull;
    for (int pass = 0; pass < 3; pass++) {
        for (struct hdr *h = pass == 0 && hint ? hint : first; h && h < end; h = NEXT(h)) {
            if (USED(h)) continue;
            while (NEXT(h) < end && !USED(NEXT(h))) h->size += SIZE(NEXT(h));       /* merge what follows */
            if (SIZE(h) < need) continue;
            if (SIZE(h) - need >= 2 * sizeof(struct hdr)) {
                struct hdr *rest = (struct hdr *)((uint8_t *)h + need);
                rest->size = SIZE(h) - need;
                rest->magic = HMAGIC;
                h->size = need;
            }
            h->size |= 1u;
            hint = NEXT(h) < end ? NEXT(h) : first;
            return h + 1;
        }
        if (pass == 1 && !grow(need)) break;
        hint = first;
    }
    return no_memory();
}

void *malloc(size_t n)
{
    lock();
    void *p = take(n);
    unlock();
    return p;
}

static void give_back(void *p)
{
    if (!p) return;
    struct hdr *h = (struct hdr *)p - 1;
    if (h->magic != HMAGIC || !USED(h)) { kprintf("free of invalid pointer %p", p); return; }
    h->size &= ~1ull;
    if (h < hint) hint = h;
    while (NEXT(h) < end && !USED(NEXT(h))) h->size += SIZE(NEXT(h));
    if (NEXT(h) == end && SIZE(h) >= TRIM) {        /* a large free tail: return it to the system */
        uint64_t keep = ((uint64_t)h + sizeof(struct hdr) + GROW - 1) & ~(uint64_t)(GROW - 1);
        if (keep < (uint64_t)end && (uint64_t)SC1(SYS_brk, keep) == keep) {
            h->size = keep - (uint64_t)h;
            end = (struct hdr *)keep;
            if (hint >= end) hint = first;
        }
    }
}

void free(void *p)
{
    lock();
    give_back(p);
    unlock();
}

void *calloc(size_t n, size_t size)
{
    if (size && n > (size_t)-1 / size) return no_memory();
    void *p = malloc(n * size);
    if (p) memset(p, 0, n * size);
    return p;
}

void *realloc(void *p, size_t n)
{
    if (!p) return malloc(n);
    struct hdr *h = (struct hdr *)p - 1;
    uint64_t have = SIZE(h) - sizeof(struct hdr);
    if (n <= have) return p;
    void *q = malloc(n);
    if (!q) return NULL;
    memcpy(q, p, have);
    free(p);
    return q;
}

/* the kernel-era names the Rust crate binds to */
void *kmalloc(size_t n) { return malloc(n); }
void  kfree(void *p) { free(p); }
