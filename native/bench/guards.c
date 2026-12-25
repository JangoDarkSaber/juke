/* guards.volley by hand, for a game in which nobody ever leaves: no links to check, no errors, no live edits. */
#include <stdint.h>
#include <stdlib.h>
#define API __attribute__((visibility("default")))
typedef struct { float amount, walked; int stunned; } Mage;
typedef struct { Mage *target; float delay, age, hits; int64_t ready, lands; int attacking; } Guard;
typedef struct { int n; float dt; int64_t tick; Mage *mages; Guard *guards; } Game;
API Game *make(int n, float dt) {
    Game *g = malloc(sizeof *g);
    *g = (Game){ n, dt, 0, calloc((size_t)n, sizeof(Mage)), calloc((size_t)n, sizeof(Guard)) };
    for (int i = 0; i < n; i++) g->mages[i].amount = 100;
    return g;
}
API void set(Game *g, int i, int target, float delay) { g->guards[i].target = &g->mages[target], g->guards[i].delay = delay; }
API float get(const Game *g, int i, int what) {
    return what == 0 ? g->mages[i].amount : what == 1 ? g->mages[i].walked : what == 2 ? g->guards[i].hits : g->guards[i].age;
}
API void tick(Game *g) {
    g->tick++;
    for (int i = 0; i < g->n; i++) {
        Mage *m = &g->mages[i];
        if (!m->stunned) m->walked += 2 * g->dt;
        if (m->amount < 30) m->amount = 100;
    }
    for (int i = 0; i < g->n; i++) {
        Guard *a = &g->guards[i];
        a->age += g->dt;
        if (a->age >= a->delay && g->tick >= a->ready) {
            a->ready = g->tick + 60;
            a->attacking = 1;
            a->lands = g->tick + 30;
            a->target->stunned++;
        }
    }
    for (int i = 0; i < g->n; i++) {
        Guard *a = &g->guards[i];
        if (a->attacking && g->tick >= a->lands) {
            a->attacking = 0;
            a->target->stunned--;
            a->target->amount -= 10;
            a->hits += 1;
        }
    }
}
