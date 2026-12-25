/* sparks.volley by hand: `structs` as most people would write it, `columns` with every value in an array of its own. */
#include <stdlib.h>
#define API __attribute__((visibility("default")))
typedef struct { float place[3], velocity[3]; } Spark;
typedef struct { int n; float gravity, bounce, dt; Spark *at; float *c[6]; } Sparks;
API Sparks *make(int n, float dt) {
    Sparks *s = malloc(sizeof *s);
    *s = (Sparks){ .n = n, .gravity = 10, .bounce = 0.8f, .dt = dt, .at = malloc(sizeof(Spark) * (size_t)n) };
    for (int i = 0; i < 6; i++) s->c[i] = malloc(sizeof(float) * (size_t)n);
    return s;
}
API void set(Sparks *s, int i, const float *v) {
    for (int a = 0; a < 3; a++) {
        s->at[i].place[a] = s->c[a][i] = v[a];
        s->at[i].velocity[a] = s->c[a + 3][i] = v[a + 3];
    }
}
API float get(const Sparks *s, int columns, int i, int what) {
    return columns ? s->c[what][i] : what < 3 ? s->at[i].place[what] : s->at[i].velocity[what - 3];
}
API void structs(Sparks *s) {
    float dt = s->dt, gravity = s->gravity, bounce = s->bounce;
    for (int i = 0; i < s->n; i++) {
        Spark *p = &s->at[i];
        p->velocity[1] -= gravity * dt;
        for (int a = 0; a < 3; a++) p->place[a] += p->velocity[a] * dt;
        if (p->place[1] < 0) {
            p->place[1] = -p->place[1];
            p->velocity[1] = -p->velocity[1] * bounce;
        }
    }
}
API void columns(Sparks *s) {
    float dt = s->dt, gravity = s->gravity, bounce = s->bounce;
    float *restrict x = s->c[0], *restrict y = s->c[1], *restrict z = s->c[2];
    float *restrict vx = s->c[3], *restrict vy = s->c[4], *restrict vz = s->c[5];
    for (int i = 0; i < s->n; i++) {
        float v = vy[i] - gravity * dt;
        x[i] += vx[i] * dt;
        float h = y[i] + v * dt;
        z[i] += vz[i] * dt;
        int under = h < 0;
        y[i] = under ? -h : h;
        vy[i] = under ? -v * bounce : v;
    }
}
