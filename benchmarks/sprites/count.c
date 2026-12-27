/* Counts how often a program asks for memory, and how much it has. It is loaded in front of the C library (LD_PRELOAD),
 * so C++, Rust and Juke are counted in exactly the same way. Only for Linux, and only for measuring. */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <malloc.h>
#include <stddef.h>
#include <string.h>

/* It is there from the start, so its own variables need no memory later, when somebody loads another library. */
#define MINE static __thread __attribute__((tls_model("initial-exec")))
MINE int on;
MINE long calls, held, most;
static void *(*real_malloc)(size_t), *(*real_realloc)(void *, size_t), *(*real_calloc)(size_t, size_t);
static void (*real_free)(void *);
static char early[4096]; /* dlsym asks for memory itself */
static size_t early_used;
static void find(void) {
    if (real_free) return;
    real_malloc = (void *(*)(size_t))dlsym(RTLD_NEXT, "malloc");
    real_realloc = (void *(*)(void *, size_t))dlsym(RTLD_NEXT, "realloc");
    real_calloc = (void *(*)(size_t, size_t))dlsym(RTLD_NEXT, "calloc");
    real_free = (void (*)(void *))dlsym(RTLD_NEXT, "free");
}
static void more(void *p) { if (on && p) { calls++, held += (long)malloc_usable_size(p); if (held > most) most = held; } }
static void less(void *p) { if (on && p) held -= (long)malloc_usable_size(p); }
void *malloc(size_t n) { find(); void *p = real_malloc(n); more(p); return p; }
void *calloc(size_t n, size_t m) {
    if (!real_calloc) {
        void *p = early + early_used;
        if (early_used + n * m > sizeof early) return NULL;
        early_used += (n * m + 15) & ~(size_t)15;
        return p;
    }
    void *p = real_calloc(n, m);
    more(p);
    return p;
}
void *realloc(void *old, size_t n) {
    find();
    const long before = old ? (long)malloc_usable_size(old) : 0;
    void *p = real_realloc(old, n);
    if (on && p) { calls++, held += (long)malloc_usable_size(p) - before; if (held > most) most = held; }
    return p;
}
void free(void *p) {
    if ((char *)p >= early && (char *)p < early + sizeof early) return;
    find();
    less(p);
    real_free(p);
}
/* From here on, this thread is counted. */
void counted_begin(void) { calls = held = most = 0; on = 1; }
/* Since then: how often memory was asked for, how much is held now, and how much it was at most. */
void counted_so_far(long out[3]) { out[0] = calls, out[1] = held, out[2] = most; }
/* Counts how often from zero again, and goes on with the rest. */
void counted_again(void) { calls = 0, most = held; }
void counted_end(void) { on = 0; }
/* The same count goes on. */
void counted_go_on(void) { on = 1; }
