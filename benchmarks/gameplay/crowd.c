/* crowd.jk by hand: `structs` as most people would write it. `columns` has every value in an array of its own and looks at
 * 64 at a time: a quick test leaves out whoever is certainly too far away, and the rest is worked out like everywhere. */
#include <math.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#define API __attribute__((visibility("default")))
enum { BLOCK = 64 };
typedef struct { float x, y, z; } Vec;
typedef struct { Vec place, goal; } Foe;
typedef struct { Vec place; int target; float closest; } Tower;
typedef struct { int foes, towers; float dt; Foe *foe; Tower *tower; float *x, *y, *z; } Crowd;
static Vec sub(Vec a, Vec b) { return (Vec){ a.x - b.x, a.y - b.y, a.z - b.z }; }
static float length(Vec v) { double x = v.x, y = v.y, z = v.z; return (float)sqrt(x * x + y * y + z * z); }
static Vec normalized(Vec v) {
    double x = v.x, y = v.y, z = v.z, n = sqrt(x * x + y * y + z * z);
    if (!(n > 0)) return (Vec){ 0, 0, 0 };
    return (Vec){ (float)(x / n), (float)(y / n), (float)(z / n) };
}
API Crowd *make(int foes, int towers, float dt) {
    Crowd *c = malloc(sizeof *c);
    const size_t n = ((size_t)foes + BLOCK) * sizeof(float);
    *c = (Crowd){ foes, towers, dt, malloc((size_t)foes * sizeof(Foe)), malloc((size_t)towers * sizeof(Tower)), malloc(n), malloc(n), malloc(n) };
    for (int i = 0; i < foes + BLOCK; i++) c->x[i] = c->y[i] = c->z[i] = INFINITY; /* behind the last one there is nobody */
    return c;
}
API void set_foe(Crowd *c, int i, const float *v) {
    c->foe[i] = (Foe){ { v[0], v[1], v[2] }, { v[3], v[4], v[5] } };
    c->x[i] = v[0], c->y[i] = v[1], c->z[i] = v[2];
}
API void set_tower(Crowd *c, int i, const float *v) { c->tower[i] = (Tower){ .place = { v[0], v[1], v[2] } }; }
API float foe(const Crowd *c, int i, int axis) { return (&c->foe[i].place.x)[axis]; }
API float tower(const Crowd *c, int i, int what) { return what ? (float)c->tower[i].target : c->tower[i].closest; }

static const float speed = 2, room = 0.8f, reach = 1000;
static Vec step(Vec place, Vec way, float dt) {
    way = normalized(way);
    return (Vec){ place.x + way.x * speed * dt, place.y + way.y * speed * dt, place.z + way.z * speed * dt };
}
API void structs(Crowd *c) {
    for (int i = 0; i < c->foes; i++) {
        Foe *me = &c->foe[i];
        Vec way = normalized(sub(me->goal, me->place));
        for (int j = 0; j < c->foes; j++) {
            Vec gap = sub(me->place, c->foe[j].place);
            if (length(gap) < room) way.x += gap.x / room, way.y += gap.y / room, way.z += gap.z / room;
        }
        me->place = step(me->place, way, c->dt);
    }
    for (int i = 0; i < c->towers; i++) {
        Tower *me = &c->tower[i];
        me->target = -1, me->closest = reach;
        for (int j = 0; j < c->foes; j++) {
            float far = length(sub(c->foe[j].place, me->place));
            if (far < me->closest) me->closest = far, me->target = j;
        }
    }
}
/* Who of these 64 may be closer than this. Rounding can make a distance a little shorter or longer, so there is a margin. */
static int close(const Crowd *c, int from, Vec to, float than, uint8_t *near) {
    const float *restrict x = c->x + from, *restrict y = c->y + from, *restrict z = c->z + from, most = than * than * 1.0001f;
    int any = 0;
    for (int j = 0; j < BLOCK; j++) {
        const float a = x[j] - to.x, b = y[j] - to.y, d = z[j] - to.z;
        near[j] = a * a + b * b + d * d < most;
    }
    for (int j = 0; j < BLOCK; j++) any |= near[j];
    return any;
}
API void columns(Crowd *c) {
    uint8_t near[BLOCK];
    const int n = c->foes;
    for (int i = 0; i < n; i++) {
        const Vec place = { c->x[i], c->y[i], c->z[i] };
        Vec way = normalized(sub(c->foe[i].goal, place));
        for (int from = 0; from < n; from += BLOCK) {
            if (!close(c, from, place, room, near)) continue;
            for (int j = from; j < from + BLOCK && j < n; j++) {
                if (!near[j - from]) continue;
                Vec gap = sub(place, (Vec){ c->x[j], c->y[j], c->z[j] });
                if (length(gap) < room) way.x += gap.x / room, way.y += gap.y / room, way.z += gap.z / room;
            }
        }
        const Vec to = step(place, way, c->dt);
        c->x[i] = to.x, c->y[i] = to.y, c->z[i] = to.z;
        c->foe[i].place = to;
    }
    for (int i = 0; i < c->towers; i++) {
        Tower *me = &c->tower[i];
        me->target = -1, me->closest = reach;
        for (int from = 0; from < n; from += BLOCK) {
            if (!close(c, from, me->place, me->closest, near)) continue;
            for (int j = from; j < from + BLOCK && j < n; j++) {
                if (!near[j - from]) continue;
                float far = length(sub((Vec){ c->x[j], c->y[j], c->z[j] }, me->place));
                if (far < me->closest) me->closest = far, me->target = j;
            }
        }
    }
}
