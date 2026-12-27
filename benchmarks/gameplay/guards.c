/* guards.jk by hand, for a game in which nobody ever leaves: no links to check, no errors, no live edits. Below it is the
 * same once more with links that are checked, and with steps that can be undone. */
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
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

/* Whoever is gone can still be somebody's target, so everybody is found through a slot, which knows whether it is still the
 * same one. And whoever a step changes is copied before, so that a step that fails can be undone as a whole. */
typedef struct { uint32_t slot, generation; } Link;
typedef struct { uint32_t generation, row; } Slot;
typedef struct { Link target; float delay, age, hits; int64_t ready, lands; int attacking; } SafeGuard;
typedef struct { void *at; size_t size; char was[sizeof(SafeGuard)]; } Was;
typedef struct { int n, kept; float dt; int64_t tick; Mage *mages; SafeGuard *guards; Slot *slots; Was was[4]; } SafeGame;
API SafeGame *safe_make(int n, float dt) {
    SafeGame *g = calloc(1, sizeof *g);
    g->n = n, g->dt = dt;
    g->mages = calloc((size_t)n, sizeof(Mage)), g->guards = calloc((size_t)n, sizeof(SafeGuard)), g->slots = calloc((size_t)n, sizeof(Slot));
    for (int i = 0; i < n; i++) g->mages[i].amount = 100, g->slots[i] = (Slot){ 1, (uint32_t)i };
    return g;
}
API void safe_set(SafeGame *g, int i, int target, float delay) {
    g->guards[i].target = (Link){ (uint32_t)target, 1 }, g->guards[i].delay = delay;
}
API float safe_get(const SafeGame *g, int i, int what) {
    return what == 0 ? g->mages[i].amount : what == 1 ? g->mages[i].walked : what == 2 ? g->guards[i].hits : g->guards[i].age;
}
static Mage *find(const SafeGame *g, Link l) { return g->slots[l.slot].generation == l.generation ? &g->mages[g->slots[l.slot].row] : NULL; }
static void keep(SafeGame *g, void *at, size_t size) {
    Was *w = &g->was[g->kept++];
    w->at = at, w->size = size;
    memcpy(w->was, at, size);
}
API void safe_undo(SafeGame *g) { while (g->kept) g->kept--, memcpy(g->was[g->kept].at, g->was[g->kept].was, g->was[g->kept].size); }
API void safe_tick(SafeGame *g) {
    g->tick++;
    for (int i = 0; i < g->n; i++) {
        Mage *m = &g->mages[i];
        g->kept = 0;
        keep(g, m, sizeof *m);
        if (!m->stunned) m->walked += 2 * g->dt;
        if (m->amount < 30) m->amount = 100;
    }
    for (int i = 0; i < g->n; i++) {
        SafeGuard *a = &g->guards[i];
        g->kept = 0;
        keep(g, a, sizeof *a);
        a->age += g->dt;
        Mage *m = find(g, a->target);
        if (m && a->age >= a->delay && g->tick >= a->ready) {
            keep(g, m, sizeof *m);
            a->ready = g->tick + 60;
            a->attacking = 1;
            a->lands = g->tick + 30;
            m->stunned++;
        }
    }
    for (int i = 0; i < g->n; i++) {
        SafeGuard *a = &g->guards[i];
        if (!a->attacking) continue;
        Mage *m = find(g, a->target);
        if (m && g->tick < a->lands) continue;
        g->kept = 0;
        keep(g, a, sizeof *a);
        a->attacking = 0;
        if (!m) continue;
        keep(g, m, sizeof *m);
        m->stunned--;
        m->amount -= 10;
        a->hits += 1;
    }
}
