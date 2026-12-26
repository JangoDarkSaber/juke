/* game/player.volley by hand, with the movement that Volley's library does for a body. */
#include <math.h>
#include <stdint.h>
#include <stdlib.h>
#define API __attribute__((visibility("default")))
typedef struct { uint64_t who; float x, y; uint32_t flags, unused; } Input;
typedef struct { float velocity[3], push[3], dash[3], was; int64_t ground, press, tick_of_dash; int dash_step, dash_steps; } Player;
typedef struct { int n, hz; float dt; int64_t tick; Player *at; float (*moves)[3]; } Game;
API Game *make(int n, int hz) {
    Game *g = malloc(sizeof *g);
    *g = (Game){ n, hz, (float)(1.0 / hz), 0, calloc((size_t)n, sizeof(Player)), malloc((size_t)n * 12) };
    for (int i = 0; i < n; i++) g->at[i].ground = g->at[i].press = -1;
    return g;
}
static int within(const Game *g, int64_t at, float d) { return at >= 0 && (double)(g->tick - at) <= (double)d * g->hz + 0.5; }
static float eased(float t) { return t * (2 - t); }
API const float *tick(Game *g, const Input *in) {
    const float run = 6, jump = 7.5f, gravity = 20, distance = 0.9f, time = 0.15f, coyote = 0.10f, buffer = 0.12f;
    g->tick++;
    for (int i = 0; i < g->n; i++) {
        Player *p = &g->at[i];
        p->velocity[0] = in[i].x * run;
        p->velocity[2] = in[i].y * run;
        if (in[i].flags & 1) p->ground = g->tick;
        if (in[i].flags & 2) p->press = g->tick;
        if (within(g, p->ground, coyote) && within(g, p->press, buffer)) {
            p->velocity[1] = jump;
            p->ground = p->press = -1;
        }
        if (in[i].flags & 4 && (in[i].x != 0 || in[i].y != 0)) {
            double x = in[i].x, z = in[i].y, n = sqrt(x * x + z * z);
            p->dash[0] = (float)(x / n) * distance;
            p->dash[1] = 0;
            p->dash[2] = (float)(z / n) * distance;
            p->was = 0;
            p->dash_step = 0;
            p->dash_steps = (int)ceil((double)time * g->hz - 1e-3);
        }
    }
    for (int i = 0; i < g->n; i++) {
        Player *p = &g->at[i];
        if (p->dash_step >= p->dash_steps) continue;
        p->dash_step++;
        float t = p->dash_step == p->dash_steps ? 1 : (float)((double)p->dash_step * (double)g->dt) / time;
        for (int a = 0; a < 3; a++) p->push[a] += p->dash[a] * eased(t) - p->dash[a] * eased(p->was);
        p->was = t;
    }
    for (int i = 0; i < g->n; i++) {
        Player *p = &g->at[i];
        if (in[i].flags & 1 && p->velocity[1] < 0) p->velocity[1] = 0;
        float fall = gravity * g->dt;
        p->velocity[1] -= fall;
        p->push[1] += fall * g->dt * 0.5f;
        for (int a = 0; a < 3; a++) g->moves[i][a] = p->velocity[a] * g->dt + p->push[a], p->push[a] = 0;
    }
    return g->moves[0];
}
