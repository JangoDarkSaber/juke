/* The runtime's arithmetic without jumps (`v_smooth_...` in juke_rt.h) against the usual one, for thousands of numbers in
 * loops of which several turns are done at once. For whatever numbers there are, the same has to come out, and the processor
 * must not find anything worth a note that it does not find otherwise. Only GCC needs the former. For clang and for editing
 * both are the same. */
#include "juke_rt.h"
#include <fenv.h>
#include <float.h>
#ifndef V_IN_GROUPS
#define V_IN_GROUPS V_MANY_AT_ONCE
#endif

enum { N = 5003 };
static float a[N], b[N], c[N], x[N], y[N], z[N];
static int64_t at[N];
static uint8_t yes[N], just[N], none[N], twin[N];
static int same(float f, float g) { return memcmp(&f, &g, sizeof f) == 0 || (f != f && g != g); }

static const float special[] = { 0, -0.0f, 1, -1, FLT_TRUE_MIN, -FLT_TRUE_MIN, FLT_MIN, 1e-30f, 1e30f, FLT_MAX, -FLT_MAX, INFINITY, -INFINITY, NAN };
enum { SPECIAL = sizeof special / sizeof *special };

static uint32_t seed = 2463534242u;
static uint32_t bits(void) { return seed ^= seed << 13, seed ^= seed >> 17, seed ^= seed << 5; }
/* A third of them is special, another one can be anything that there is in 32 bits, and the rest are everyday numbers. */
static float some(void) {
    const uint32_t which = bits() % 3, r = bits();
    if (which == 0) return special[r % SPECIAL];
    float f;
    memcpy(&f, &r, sizeof f);
    return which == 1 ? f : (float)(int32_t)r / 1e8f;
}
/* Around now, around the places where a half of 64 bits is full, and any time that a game can get to. */
static int64_t some_time(int64_t now) {
    static const int64_t from_now[] = { 0, 1, -1, 2, 60, -60, INT32_MAX, INT32_MIN, (int64_t)1 << 32, -((int64_t)1 << 32), ((int64_t)1 << 32) - 1 };
    const uint32_t which = bits() % 3, r = bits(), s = bits();
    if (which == 0) return now + from_now[r % (sizeof from_now / sizeof *from_now)];
    if (which == 1) return (int64_t)(r % 4) - 1;
    return (int64_t)((uint64_t)(r % 4096) << 32 | s);
}
/* How many came out differently. */
V_EXPORT int64_t without_jumps(int rounds) {
    int64_t wrong = 0;
    for (int r = 0; r < rounds; r++) {
        VWorld w = { .hz = r % 2 ? 60 : 144 };
        w.tick = some_time((int64_t)1 << 33);
        if (w.tick < 0) w.tick = 0;
        for (int i = 0; i < N; i++) {
            a[i] = some();
            b[i] = some();
            c[i] = some();
            at[i] = some_time(w.tick);
            /* half of the durations are about as long as it is ago */
            if (bits() % 2) c[i] = (float)((double)(w.tick - at[i]) / w.hz) + (float)((int)(bits() % 5) - 2) / (float)w.hz / 2;
        }
        V_IN_GROUPS
        for (int i = 0; i < N; i++) {
            x[i] = v_smooth_min(a[i], b[i]);
            y[i] = v_smooth_max(a[i], b[i]);
            yes[i] = v_smooth_finished(&w, at[i]);
            just[i] = v_smooth_within(&w, at[i], c[i]);
            none[i] = v_smooth_is_zero(v_vec(a[i], b[i], c[i]));
            twin[i] = v_smooth_vec_same(v_vec(a[i], b[i], c[i]), v_vec(b[i], a[i], c[i]));
        }
        for (int i = 0; i < N; i++) {
            wrong += !same(x[i], v_min(a[i], b[i])) + !same(y[i], v_max(a[i], b[i]));
            wrong += (yes[i] != (w.tick >= at[i])) + (just[i] != v_within(&w, at[i], c[i]));
            wrong += none[i] != v_is_zero(v_vec(a[i], b[i], c[i]));
            wrong += twin[i] != v_vec_same(v_vec(a[i], b[i], c[i]), v_vec(b[i], a[i], c[i]));
        }
        V_IN_GROUPS
        for (int i = 0; i < N; i++) {
            const VVec v = v_smooth_normalized(v_vec(a[i], b[i], c[i]));
            x[i] = v.x, y[i] = v.y, z[i] = v.z;
        }
        for (int i = 0; i < N; i++) {
            const VVec v = v_normalized(v_vec(a[i], b[i], c[i]));
            wrong += !same(x[i], v.x) + !same(y[i], v.y) + !same(z[i], v.z);
        }
    }
    return wrong;
}

/* What the processor has found worth a note: that something was not a number, was divided by 0, or was too large. If the host
 * wants to be stopped by that, a single one is the end of it. */
V_EXPORT void forget_notes(void) { feclearexcept(FE_ALL_EXCEPT); }
V_EXPORT int notes(void) { return fetestexcept(FE_INVALID | FE_DIVBYZERO | FE_OVERFLOW); }
/* So that no compiler moves or drops what nobody but the processor sees. */
static void seen(void) {
    void *volatile all[] = { a, b, c, x, y, z, at, yes };
    __asm__ volatile("" : : "r"(all) : "memory");
}
/* How often there is one more in a group if one of its members is special, in all combinations, than if that one is alone. */
#define IN_VAIN(alone, in_group) do { \
    forget_notes(); { const int i = ODD; alone; } seen(); \
    const int before = notes(); \
    forget_notes(); V_IN_GROUPS for (int i = 0; i < 16; i++) { in_group; } seen(); \
    more += (notes() & ~before) != 0; \
} while (0)
V_EXPORT int64_t in_vain(void) {
    enum { ODD = 13 };
    int64_t more = 0;
    VWorld w = { .hz = 60 };
    w.tick = 1000;
    for (int all = 0; all < 2 * SPECIAL * SPECIAL * SPECIAL; all++) {
        for (int i = 0; i < 16; i++) a[i] = 3, b[i] = 4, c[i] = 1, at[i] = 990;
        a[ODD] = special[all / 2 % SPECIAL], b[ODD] = special[all / 2 / SPECIAL % SPECIAL], c[ODD] = special[all / 2 / SPECIAL / SPECIAL];
        if (all % 2) at[ODD] = -1;
        seen();
        IN_VAIN(x[i] = v_min(a[i], b[i]), x[i] = v_smooth_min(a[i], b[i]));
        IN_VAIN(y[i] = v_max(a[i], b[i]), y[i] = v_smooth_max(a[i], b[i]));
        IN_VAIN(yes[i] = v_within(&w, at[i], c[i]), yes[i] = v_smooth_within(&w, at[i], c[i]));
        IN_VAIN(yes[i] = v_is_zero(v_vec(a[i], b[i], c[i])), yes[i] = v_smooth_is_zero(v_vec(a[i], b[i], c[i])));
        IN_VAIN(yes[i] = v_vec_same(v_vec(a[i], b[i], c[i]), v_vec(3, 4, 1)), yes[i] = v_smooth_vec_same(v_vec(a[i], b[i], c[i]), v_vec(3, 4, 1)));
        IN_VAIN(const VVec v = v_normalized(v_vec(a[i], b[i], c[i])); x[i] = v.x; y[i] = v.y; z[i] = v.z,
                const VVec v = v_smooth_normalized(v_vec(a[i], b[i], c[i])); x[i] = v.x; y[i] = v.y; z[i] = v.z);
    }
    return more;
}
