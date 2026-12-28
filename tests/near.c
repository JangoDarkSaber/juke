/* Whether anybody is left out who passes: `v_near` against the question itself, `v_length(v) < than`, and with `<=` as well,
 * for distances that are nearly all next to the limit. The first million of them are those of an independent experiment,
 * number by number, so its count has to come out as well: for 122,048 of them, a square that is less than the limit's is not
 * enough to pass. */
#include "juke_rt.h"
#include <float.h>

typedef struct Count {
    int64_t all, passes; /* how many there were, and how many pass, with `<` */
    int64_t left_out;    /* pass, with `<` or with `<=`, and `v_near` says no. There must be none */
    int64_t in_vain;     /* do not pass, and `v_near` says yes. That only costs time */
    int64_t fooled;      /* do not pass, and their square is less than the limit's all the same */
    int64_t fooled_too;  /* pass with `<=`, and their square is more than the limit's all the same */
    uint64_t cases;      /* a number that is made of all of them, in their order. Every C compiler has to get the same one */
} Count;
static uint64_t mixed(uint64_t all, float next) {
    uint32_t bits = 0x7fc00000; /* a NaN does not look the same on every system */
    if (next == next) memcpy(&bits, &next, sizeof bits);
    return (all ^ bits) * 0x100000001b3u;
}
static void compare(Count *c, VVec v, float than) {
    const double x = v.x, y = v.y, z = v.z;
    const int passes = v_length(v) < than, near = v_near(v, than), or_same = v_length(v) <= than;
    const double square = x * x + y * y + z * z, limit = (double)than * than;
    c->all++;
    c->cases = mixed(mixed(mixed(mixed(c->cases, v.x), v.y), v.z), than);
    c->passes += passes;
    c->left_out += (passes || or_same) && !near;
    c->in_vain += near && !passes;
    c->fooled += !passes && than > 0 && square < limit;
    c->fooled_too += or_same && square > limit;
}
/* In C, nobody knows which argument of a call is worked out first. So there is never more than one of these in a call. */
static uint32_t seed;
static uint32_t bits(void) { return seed ^= seed << 13, seed ^= seed >> 17, seed ^= seed << 5; }
static float unit(void) { return (float)(bits() >> 8) / 16777216.0f; }
static float side(void) { return unit() * 2 - 1; }

V_EXPORT void of_the_experiment(Count *c) {
    static const float edge[] = { 0, -0.0f, 0.8f, -0.8f, 1, 2, 100000, FLT_TRUE_MIN, FLT_MIN, FLT_MAX, INFINITY, -INFINITY, NAN };
    enum { N = sizeof edge / sizeof *edge };
    seed = 1234567;
    compare(c, v_vec(nextafterf(0.8f, 0), 0.00025f, 0), 0.8f);
    for (int i = 0; i < N * N * N * N; i++) compare(c, v_vec(edge[i / (N * N * N)], edge[i / (N * N) % N], edge[i / N % N]), edge[i % N]);
    for (int i = 0; i < 500000; i++) {
        const int power = (int)(bits() % 230) - 115;
        const float than = ldexpf(0.5f + unit(), power), x = nextafterf(than, 0);
        const double rest = (double)than * than - (double)x * x;
        compare(c, v_vec(x, (float)(sqrt(rest) * (1.2 * unit())), 0), than);
        const float a = side(), b = side(), d = side();
        compare(c, v_vec(a * than, b * than, d * than), than);
    }
}
/* Directions that are as long as the limit but for the last bits. All three parts are rounded, and so are their squares and
 * the sum. `low` and `high` say how large the limit is, as powers of two. */
V_EXPORT void around_the_limit(Count *c, int low, int high, int count) {
    seed = 7654321;
    for (int i = 0; i < count; i++) {
        const int power = low + (int)(bits() % (uint32_t)(high - low + 1));
        const float than = ldexpf(1 + unit(), power);
        const double x = side(), y = side(), z = side(), k = than / sqrt(x * x + y * y + z * z) * (1 + side() * 0x1p-22);
        compare(c, v_vec((float)(x * k), (float)(y * k), (float)(z * k)), than);
    }
}
/* The hardest of three billion that were tried: they pass, and their squares in 32 bits are the furthest over the limit's, by
 * up to 5.6 of the 16 units that there is room for. */
V_EXPORT void the_hardest(Count *c) {
    static const struct { VVec v; float than; } all[] = {
        { { 0x1.8f76fap-5f, 0x1.05d2ecp+0f, 0x1.423ce6p-3f }, 0x1.0932b8p+0f }, /* 5.59, and passes with `<=` */
        { { 0x1.167922p-2f, 0x1.01914ep+0f, 0x1.19647cp-3f }, 0x1.0d1e7p+0f },  /* 5.43 */
        { { 0x1.78af1cp-1f, 0x1.7158c2p-1f, 0x1.ae52a6p-3f }, 0x1.0d3404p+0f }, /* 5.43 */
        { { 0x1.c2e2ccp-1f, 0x1.1cc0ecp+0f, 0x1.7912d2p-6f }, 0x1.6b3da4p+0f }, /* 1.99, and passes with `<` as well */
        { { 0x1.105fdap+0f, 0x1.e2852ep-1f, 0x1.72247cp-12f }, 0x1.6bdc3ap+0f }, /* 1.98 */
    };
    for (size_t i = 0; i < sizeof all / sizeof *all; i++)
        for (int power = -60; power <= 60; power += 20)
            compare(c, v_mul(all[i].v, ldexpf(1, power)), all[i].than * ldexpf(1, power));
}
/* Every so many of all limits that there are, and one step below: that one always passes, and the limit itself only with
 * `<=`. */
V_EXPORT int64_t of_all_limits(int step) {
    int64_t wrong = 0;
    for (uint32_t i = 1; i < 0x7f800000u; i += (uint32_t)step) {
        float than;
        memcpy(&than, &i, sizeof than);
        const float below = nextafterf(than, 0);
        for (int axis = 0; axis < 3; axis++) {
            const VVec v = v_vec(axis == 0 ? below : 0, axis == 1 ? below : 0, axis == 2 ? below : 0);
            wrong += !(v_length(v) < than) || !v_near(v, than);
        }
        const VVec same = v_vec(than, 0, 0);
        wrong += v_length(same) < than || !(v_length(same) <= than) || !v_near(same, than);
    }
    return wrong;
}
/* The room that the square of a limit gets, for every so many of all limits: how often it is not enough. The longest gap that
 * passes with `<=` is as long as the middle between the limit and the next number, and 32 bits can make its square 4 units
 * larger, or more if that is very small. */
V_EXPORT int64_t too_little_room(int step) {
    int64_t wrong = 0;
    for (uint32_t i = 0; i < 0x7f800000u; i += (uint32_t)step) {
        const uint32_t next = i + 1;
        float than, more;
        memcpy(&than, &i, sizeof than);
        memcpy(&more, &next, sizeof more);
        const double longest = more == INFINITY ? (double)FLT_MAX + 0x1p103 : ((double)than + (double)more) / 2;
        wrong += (float)nextafter(longest, INFINITY) <= than || (float)sqrt((double)than * than) != than;
        wrong += (double)v_near_square(than) < longest * longest * (1 + 0x1p-50) * (1 + 0x1p-22) + 0x1p-147;
    }
    return wrong;
}
/* Anywhere around, up to twice as far as the limit. Hardly anybody may be asked in vain here, or there is no use in it. */
V_EXPORT void anywhere(Count *c, int count) {
    seed = 24681357;
    for (int i = 0; i < count; i++) {
        const float x = side() * 2, y = side() * 2, z = side() * 2;
        compare(c, v_vec(x, y, z), 1);
    }
}
