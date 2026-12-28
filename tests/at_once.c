/* The runtime's arithmetic without jumps (`v_smooth_...` in juke_rt.h) against the usual one, for thousands of numbers in
 * loops of which several turns are done at once. For whatever numbers there are, the same has to come out. Only GCC needs
 * the former. For clang and for editing both are the same. */
#include "juke_rt.h"
#include <float.h>
#ifndef V_IN_GROUPS
#define V_IN_GROUPS V_MANY_AT_ONCE
#endif

enum { N = 5003 };
static float a[N], b[N], c[N], x[N], y[N], z[N];
static int64_t at[N];
static uint8_t yes[N], just[N], none[N], twin[N];
static int same(float f, float g) { return memcmp(&f, &g, sizeof f) == 0 || (f != f && g != g); }

static uint32_t seed = 2463534242u;
static uint32_t bits(void) { return seed ^= seed << 13, seed ^= seed >> 17, seed ^= seed << 5; }
/* A third of them is special, another one can be anything that there is in 32 bits, and the rest are everyday numbers. */
static float some(void) {
    static const float special[] = { 0, -0.0f, 1, -1, FLT_TRUE_MIN, -FLT_TRUE_MIN, FLT_MIN, 1e-30f, 1e30f, FLT_MAX, -FLT_MAX, INFINITY, -INFINITY, NAN };
    const uint32_t which = bits() % 3, r = bits();
    if (which == 0) return special[r % (sizeof special / sizeof *special)];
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
