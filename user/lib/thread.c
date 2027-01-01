/* Threads of a process (include/c3thread.h): clone() for the thread, futex() to sleep, private to the process.
 * A thread is one mapping: a guard page, the stack above it and a page with struct c3_thread on top. The page is
 * freed by join, after the kernel has cleared the thread's id there, which it does when the thread no longer uses
 * its stack. */
#include "c3sys.h"
#include "c3thread.h"

#define FUTEX_WAIT_PRIVATE  (0 | 128)
#define FUTEX_WAKE_PRIVATE  (1 | 128)
#define PAGE                4096u
#define PROT_RW             3
#define MAP_PRIVATE_ANON    0x22
/* CLONE_VM, FS, FILES, SIGHAND, THREAD, SYSVSEM, SETTLS, PARENT_SETTID, CHILD_CLEARTID */
#define THREAD_FLAGS        (0x100 | 0x200 | 0x400 | 0x800 | 0x10000 | 0x40000 | 0x80000 | 0x100000 | 0x200000)

/* user/arch/<arch>/clone.c: clone() with `tid` for both id words; the new thread calls run(arg), which does not
 * return */
long __c3_clone(long flags, void *stack_top, uint32_t *tid, void *tls, void (*run)(void *), void *arg);

/* What the thread pointer points at */
struct tls {
    struct tls *self;           /* first: x86-64 reads it through the segment */
    int error;                  /* errno */
};

struct c3_thread {
    struct tls tls;
    uint32_t tid;               /* 0 once the thread has ended */
    void *(*fn)(void *);
    void *arg, *result;
    void *map;
    size_t bytes;
};

bool __c3_threaded;
static struct tls first_tls = { .self = &first_tls };     /* the first thread's */

static struct tls *thread_pointer(void)
{
    struct tls *t;
#ifdef __aarch64__
    __asm__ volatile("mrs %0, tpidr_el0" : "=r"(t));
#else
    __asm__ volatile("movq %%fs:0, %0" : "=r"(t));
#endif
    return t;
}

int *__errno_location(void) { return __c3_threaded ? &thread_pointer()->error : &first_tls.error; }

static void futex_wait(uint32_t *word, uint32_t value) { SC4(SYS_futex, word, FUTEX_WAIT_PRIVATE, value, 0); }
static void futex_wake(uint32_t *word, int n) { SC3(SYS_futex, word, FUTEX_WAKE_PRIVATE, n); }

static void run(void *arg)
{
    struct c3_thread *t = arg;
    t->result = t->fn(t->arg);
    for (;;) SC1(SYS_exit, 0);                  /* this thread only */
}

int c3_thread_create(struct c3_thread **out, void *(*fn)(void *), void *arg, size_t stack)
{
    if (!stack) stack = C3_THREAD_STACK;
    if (stack > (size_t)64 * 1024 * 1024) return -C3_ENOMEM;
    size_t bytes = PAGE + ((stack + PAGE - 1) & ~(size_t)(PAGE - 1)) + PAGE;
    long map = SC6(SYS_mmap, 0, bytes, PROT_RW, MAP_PRIVATE_ANON, -1, 0);
    if (map < 0 && map > -4096) return (int)map;
    long r = SC3(SYS_mprotect, map, PAGE, 0);
    if (r < 0) goto fail;
    struct c3_thread *t = (struct c3_thread *)(map + (long)bytes - PAGE);    /* a new mapping is zeroed */
    t->tls.self = &t->tls;
    t->fn = fn;
    t->arg = arg;
    t->map = (void *)map;
    t->bytes = bytes;
    if (!__c3_threaded) {                       /* before the first other thread exists */
        SC1(C3_set_tls, &first_tls);
        __c3_threaded = true;
    }
    r = __c3_clone(THREAD_FLAGS, t, &t->tid, &t->tls, run, t);
    if (r < 0) goto fail;
    *out = t;
    return 0;
fail:
    SC2(SYS_munmap, map, bytes);
    return (int)r;
}

void *c3_thread_join(struct c3_thread *t)
{
    uint32_t tid;
    while ((tid = __atomic_load_n(&t->tid, __ATOMIC_ACQUIRE)) != 0) futex_wait(&t->tid, tid);
    void *result = t->result;
    SC2(SYS_munmap, t->map, t->bytes);
    return result;
}

void c3_yield(void) { SC0(SYS_sched_yield); }

int c3_cores(void)
{
    uint64_t mask[16] = { 0 };
    long n = SC3(SYS_sched_getaffinity, 0, sizeof(mask), mask);
    int cores = 0;
    for (long i = 0; i < n / 8 && i < 16; i++) cores += __builtin_popcountll(mask[i]);
    return cores > 0 ? cores : 1;
}

/* ---- mutex: 0 free, 1 taken, 2 taken and somebody may sleep on it ---- */
static bool take(struct c3_mutex *m, uint32_t from, uint32_t to)
{
    return __atomic_compare_exchange_n(&m->state, &from, to, false, __ATOMIC_ACQUIRE, __ATOMIC_RELAXED);
}

/* Take it as contended: whoever unlocks wakes a sleeper */
static void lock_slow(struct c3_mutex *m)
{
    while (__atomic_exchange_n(&m->state, 2, __ATOMIC_ACQUIRE)) futex_wait(&m->state, 2);
}

bool c3_mutex_trylock(struct c3_mutex *m) { return take(m, 0, 1); }

void c3_mutex_lock(struct c3_mutex *m)
{
    if (!take(m, 0, 1)) lock_slow(m);
}

void c3_mutex_unlock(struct c3_mutex *m)
{
    if (__atomic_exchange_n(&m->state, 0, __ATOMIC_RELEASE) == 2) futex_wake(&m->state, 1);
}

/* ---- condition variable: a count of the signals; a waiter sleeps while it has not changed ---- */
void c3_cond_wait(struct c3_cond *c, struct c3_mutex *m)
{
    uint32_t seen = __atomic_load_n(&c->sequence, __ATOMIC_RELAXED);
    c3_mutex_unlock(m);
    futex_wait(&c->sequence, seen);
    lock_slow(m);                   /* others woken with this one may be asleep on the mutex */
}

static void cond_wake(struct c3_cond *c, int n)
{
    __atomic_fetch_add(&c->sequence, 1, __ATOMIC_RELAXED);
    futex_wake(&c->sequence, n);
}

void c3_cond_signal(struct c3_cond *c)    { cond_wake(c, 1); }
void c3_cond_broadcast(struct c3_cond *c) { cond_wake(c, 0x7FFFFFFF); }

/* ---- once: 0 not run, 1 running, 2 done ---- */
void c3_once(struct c3_once *once, void (*fn)(void))
{
    uint32_t state = __atomic_load_n(&once->state, __ATOMIC_ACQUIRE);
    if (state == 2) return;
    state = 0;
    if (__atomic_compare_exchange_n(&once->state, &state, 1, false, __ATOMIC_ACQUIRE, __ATOMIC_ACQUIRE)) {
        fn();
        __atomic_store_n(&once->state, 2, __ATOMIC_RELEASE);
        futex_wake(&once->state, 0x7FFFFFFF);
        return;
    }
    while (__atomic_load_n(&once->state, __ATOMIC_ACQUIRE) != 2) futex_wait(&once->state, 1);
}
