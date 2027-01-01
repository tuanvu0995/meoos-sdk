/* c3thread.h - threads of a program: create and join, mutex, condition variable and once (user/lib/thread.c, over
 * clone() and futex()). For programs only; the kernel has tasks (kernel.h).
 *
 * What may be used from which thread: memory (malloc and friends), files and directories, sockets, time and the log
 * from any thread; windows, drawing, the clipboard and everything else of win.h and gfx.h from the first thread
 * only. errno is each thread's own. A process ends with all its threads when any of them calls exit().
 * A restricted player may make threads, at most 8 with the first one (docs/sandbox-design.md, "Threads"). */
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* All three start as zeroed memory and need no call to destroy them */
struct c3_mutex { uint32_t state; };
struct c3_cond  { uint32_t sequence; };
struct c3_once  { uint32_t state; };

struct c3_thread;

#define C3_THREAD_STACK (1024u * 1024u)     /* the stack when 0 is asked for */

/* Run fn(arg) in a thread of its own with at least `stack` bytes of stack, a guard page below it. 0 and *out, or
 * -errno (-EAGAIN: the process has all the threads it may have; -ENOMEM). */
int c3_thread_create(struct c3_thread **out, void *(*fn)(void *), void *arg, size_t stack);
/* Wait for the thread to end, free it and return what fn returned. Once for every thread. */
void *c3_thread_join(struct c3_thread *t);
/* The processor cores this process may run on, at least 1 */
int c3_cores(void);
/* Let another thread run */
void c3_yield(void);

/* Without contention no system call is made, and nothing spins. Not recursive. */
void c3_mutex_lock(struct c3_mutex *m);
bool c3_mutex_trylock(struct c3_mutex *m);
void c3_mutex_unlock(struct c3_mutex *m);

/* As POSIX: wait() gives the mutex up and takes it again, and may return without a signal */
void c3_cond_wait(struct c3_cond *c, struct c3_mutex *m);
void c3_cond_signal(struct c3_cond *c);
void c3_cond_broadcast(struct c3_cond *c);

/* The first caller runs fn; every caller returns after it has run */
void c3_once(struct c3_once *once, void (*fn)(void));

/* For the library itself: true from the first thread on (the allocator takes its lock only then) */
extern bool __c3_threaded;
