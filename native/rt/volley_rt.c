/* The world that compiled Volley code runs in: objects, tasks, effects, errors, tuning and live edits.
 *
 * runtime/ is the reference for all of it. The one intended difference is what an error leaves behind: here a step
 * that fails has changed nothing. */
#include "volley_rt.h"
#include <setjmp.h>
#include <stdio.h>
#include <stdlib.h>

#ifdef __APPLE__ /* without a call into the system for every task */
#define setjmp _setjmp
#define longjmp _longjmp
#endif

enum { LAST_MESSAGES = 200, SLOT_BITS = 24, SLOTS = (1 << SLOT_BITS) - 1 };

typedef struct Col {
    VColumn c; /* first, so that compiled code can read it */
    char name[96], shown[64];
    int store, role, tuning;
    float first;
    int64_t tick;
    uint8_t *own; /* for tuning: the objects that have a value of their own */
} Col;
typedef struct Kind {
    char name[64];
    int live, room, count;
    Col **cols;
    int role[V_ROLES]; /* the first column with that role, or -1 */
} Kind;
typedef struct Version { struct Version *next; VBound b; int task_count; } Version;
typedef struct VMessage { uint32_t is_fault, was_undone; uint64_t tick; char text[256]; } VMessage;
typedef struct Ring { VMessage *at; int first, count; } Ring;
typedef struct VInput { VLink object; float x, y; uint32_t flags, reserved; } VInput;
typedef struct VMove { VLink object; uint64_t host_id; float dx, dy, dz; uint32_t reserved; } VMove;
typedef struct VRefusal { int32_t line; char message[512], field[192], task[96], owner[64]; } VRefusal;
typedef struct Later { void *if_kept, *if_undone; } Later;
typedef struct Fault { char text[256]; int64_t tick; } Fault;
typedef struct World {
    VWorld v;
    Kind *kinds;
    int place_room, first_free; /* no place before this one is free */
    Col **gone; /* columns that no code uses any more, but older code still points to */
    int gone_count;
    Version *versions; /* the newest first */
    int max_tasks, alive;
    int32_t *free_slots;
    int free_count;
    uint64_t next_id;
    /* Every task in the order in which it was started. Those that are gone are skipped, and cleared out now and then. */
    uint64_t *order;
    int order_count, order_room;
    char **texts;
    int text_count;
    Ring messages, endings, new_endings;
    int said; /* messages of the step that is running */
    Fault *faults;
    int fault_count;
    VMove *moves;
    int move_count, move_room;
    Later *later;
    int later_count, later_room;
    jmp_buf stop;
    int fault_line;
    const char *why;
    int undo;
} World;

static void *get(size_t n) {
    void *p = calloc(1, n ? n : 1);
    if (!p) { fputs("Volley: out of memory\n", stderr); abort(); }
    return p;
}
static void *more(void *old, size_t n) {
    void *p = realloc(old, n ? n : 1);
    if (!p) { fputs("Volley: out of memory\n", stderr); abort(); }
    return p;
}
static const size_t WIDTH[] = { sizeof(float), sizeof(_Bool), sizeof(VLink), sizeof(int64_t), sizeof(VList) };
#define NUM(col, row) (((float *)(col)->c.data)[row])
#define COPY(to, from) snprintf(to, sizeof to, "%s", from)

/* --- messages ------------------------------------------------------------------------------------------------- */
static VMessage *add_message(Ring *r) {
    if (!r->at) r->at = get(LAST_MESSAGES * sizeof *r->at);
    if (r->count == LAST_MESSAGES) r->first = (r->first + 1) % LAST_MESSAGES, r->count--;
    VMessage *m = &r->at[(r->first + r->count++) % LAST_MESSAGES];
    memset(m, 0, sizeof *m);
    return m;
}
static int take_message(Ring *r, VMessage *out) {
    if (!r->count) return 0;
    *out = r->at[r->first];
    r->first = (r->first + 1) % LAST_MESSAGES;
    r->count--;
    return 1;
}
/* A cut must not leave half a letter behind. */
static void whole_letters(char *text) {
    size_t n = strlen(text), i = n;
    while (i && ((unsigned char)text[i - 1] & 0xC0) == 0x80) i--;
    if (!i) return;
    unsigned char c = (unsigned char)text[i - 1];
    size_t want = c < 0x80 ? 1 : c < 0xE0 ? 2 : c < 0xF0 ? 3 : 4;
    if (n - (i - 1) < want) text[i - 1] = 0;
}
/* A fault in every tick is one message. It is told again if it comes back after a second without it. */
static int keeps_happening(World *w, const char *text) {
    int n = 0, found = 0;
    for (int i = 0; i < w->fault_count; i++)
        if (w->v.tick - w->faults[i].tick <= w->v.hz) w->faults[n++] = w->faults[i];
    w->fault_count = n;
    for (int i = 0; i < n && !found; i++)
        if (!strcmp(w->faults[i].text, text)) w->faults[i].tick = w->v.tick, found = 1;
    if (found) return 1;
    w->faults = more(w->faults, (size_t)(n + 1) * sizeof(Fault));
    COPY(w->faults[n].text, text);
    w->faults[n].tick = w->v.tick;
    w->fault_count++;
    return 0;
}
static void note(World *w, int fault, const char *text) {
    if (fault && keeps_happening(w, text)) return;
    VMessage *m = add_message(&w->messages);
    m->is_fault = (uint32_t)fault;
    m->tick = (uint64_t)w->v.tick;
    COPY(m->text, text);
    whole_letters(m->text);
}
static void explain(World *w, const VTask *t, int fault, const char *why) {
    /* while a step can still be undone, its endings wait */
    VMessage *m = add_message(w->v.careful ? &w->new_endings : &w->endings);
    w->v.unfinished = w->v.careful;
    VPlace *p = &w->v.places[t->owner >> 32];
    m->is_fault = (uint32_t)fault;
    m->tick = (uint64_t)w->v.tick;
    snprintf(m->text, sizeof m->text, "%s on %s stopped: %s", t->info->name, p->name ? p->name : "an object", why);
    whole_letters(m->text);
}

/* --- steps that can be undone --------------------------------------------------------------------------------- */
static void keep_more(VWorld *v) {
    v->log_room = v->log_room ? v->log_room * 2 : 4096;
    v->log = more(v->log, v->log_room);
}
#define KEEP(w, place) v_keep(&(w)->v, &(place), sizeof(place))
static void later(World *w, void *if_kept, void *if_undone) {
    /* a task that ends itself still looks at its locals until its turn is over */
    if (!w->v.careful && !w->v.running) { free(if_kept); return; }
    if (w->later_count == w->later_room) {
        w->later_room = w->later_room ? w->later_room * 2 : 64;
        w->later = more(w->later, (size_t)w->later_room * sizeof(Later));
    }
    w->later[w->later_count++] = (Later){ if_kept, if_undone };
    w->v.unfinished = 1;
}
static void finish_step(VWorld *v) {
    World *w = (World *)v;
    w->said = 0;
    for (int i = 0; i < w->later_count; i++) free(w->later[i].if_kept);
    w->later_count = 0;
    VMessage m;
    while (take_message(&w->new_endings, &m)) *add_message(&w->endings) = m;
    v->log_used = 0;
    v->unfinished = 0;
}
static void undo_step(World *w) {
    VWorld *v = &w->v;
    if (!v->careful) { finish_step(v); return; }
    while (v->log_used) {
        void *at;
        uint64_t size;
        memcpy(&at, v->log + v->log_used - 16, sizeof at);
        memcpy(&size, v->log + v->log_used - 8, 8);
        v->log_used -= ((size + 7) & ~(uint64_t)7) + 16;
        memcpy(at, v->log + v->log_used, size);
    }
    /* What was said helps to find the error, so it stays. It is marked, because what it tells about has not happened. */
    for (int i = 1; i <= w->said && i <= w->messages.count; i++)
        w->messages.at[(w->messages.first + w->messages.count - i) % LAST_MESSAGES].was_undone = 1;
    w->said = 0;
    for (int i = 0; i < w->later_count; i++) free(w->later[i].if_undone);
    w->later_count = w->new_endings.count = v->unfinished = 0;
}
static V_NEVER_BACK void fault(VWorld *v, int line, const char *why) {
    World *w = (World *)v;
    w->fault_line = line;
    w->why = why;
    longjmp(w->stop, 1);
}

/* --- tasks ---------------------------------------------------------------------------------------------------- */
static VTask *task(const World *w, uint64_t id) {
    VTask *t = &w->v.tasks[id & SLOTS];
    return id && t->id == id ? t : NULL;
}
static int holds(VWorld *v, uint64_t id) {
    VTask *t = &v->tasks[id & SLOTS];
    return t->phase && (t->id == id ? t->phase == 1 : t->stands_in_for == id);
}
/* Takes a task away. `why` is there if something ended it early. */
static void end(World *w, VTask *t, const char *why) {
    if (why) explain(w, t, 0, why);
    int32_t slot = (int32_t)(t - w->v.tasks);
    int32_t *at = &w->v.places[t->owner >> 32].first_task;
    while (*at != slot) at = &w->v.tasks[*at].next;
    KEEP(w, *at);
    *at = t->next;
    later(w, t->locals, NULL);
    KEEP(w, *t);
    memset(t, 0, sizeof *t);
    KEEP(w, w->alive);
    w->alive--;
    KEEP(w, w->free_count);
    KEEP(w, w->free_slots[w->free_count]);
    w->free_slots[w->free_count++] = slot;
}
/* If its own code ended it, the line that asked says enough. */
static const char *unless_itself(const World *w, const VTask *t, const char *why) {
    return t->phase == 2 || t->id == w->v.running ? NULL : why;
}
static VTask *find_task(World *w, VLink owner, const char *name) {
    for (int32_t i = w->v.places[owner >> 32].first_task; i >= 0; i = w->v.tasks[i].next)
        if (!strcmp(w->v.tasks[i].info->name, name)) return &w->v.tasks[i];
    return NULL;
}
static void *start(VWorld *v, const VBound *b, int which, VLink owner, int line) {
    World *w = (World *)v;
    const VTaskInfo *info = &b->game->tasks[which];
    VTask *t = find_task(w, owner, info->name);
    uint64_t before = 0;
    if (w->alive - (t != NULL) >= w->max_tasks) fault(v, line, "Too many tasks are running at once");
    if (t) {
        if (t->phase == 1) before = t->stands_in_for ? t->stands_in_for : t->id;
        end(w, t, unless_itself(w, t, "it was started again"));
    }
    /* the last slot that came free, so a task that takes another's place is kept where that one was */
    KEEP(w, w->free_count);
    int32_t slot = w->free_slots[--w->free_count];
    t = &v->tasks[slot];
    KEEP(w, *t);
    KEEP(w, w->alive);
    w->alive++;
    VPlace *p = &v->places[owner >> 32];
    KEEP(w, p->first_task);
    *t = (VTask){ .id = ++w->next_id << SLOT_BITS | (uint64_t)slot, .stands_in_for = before, .owner = owner, .info = info,
                  .bound = b, .locals = get((size_t)info->size), .wake = v->tick + v->in_tasks, .stepped = -1, .phase = 1,
                  .next = p->first_task };
    p->first_task = slot;
    if (v->careful) later(w, NULL, t->locals);
    if (w->order_count == w->order_room) {
        w->order_room = w->order_room ? w->order_room * 2 : 64;
        w->order = more(w->order, (size_t)w->order_room * sizeof *w->order);
    }
    w->order[w->order_count++] = t->id; /* if this is undone, nobody has that id, and it is skipped */
    return t->locals;
}
static void stop(VWorld *v, const VBound *b, int which, VLink owner) {
    World *w = (World *)v;
    VTask *t = find_task(w, owner, b->game->tasks[which].name);
    if (t) end(w, t, unless_itself(w, t, "it was told to"));
}
static void need(VWorld *v, VLink who, int line) {
    World *w = (World *)v;
    VTask *t = task(w, v->running);
    if (!v_exists(v, who)) { end(w, t, "what it needs is gone"); return; }
    KEEP(w, t->needs);
    for (int i = 0; i < V_NEEDS; i++) {
        if (t->needs[i] == who) return;
        if (!t->needs[i]) { t->needs[i] = who; return; }
    }
    fault(v, line, "A task can need four others at most");
}
static void say(VWorld *v, const char *text) {
    World *w = (World *)v;
    note(w, 0, text);
    if (v->careful) w->said++, v->unfinished = 1;
}

/* --- effects -------------------------------------------------------------------------------------------------- */
static int32_t in_order(float f) { /* every number has its place, even those that are not numbers */
    int32_t i;
    memcpy(&i, &f, 4);
    return i ^ (int32_t)((uint32_t)(i >> 31) >> 1);
}
/* How much it changes, up or down: half and double are equally strong. */
static int32_t strength(const VEffect *e) {
    float a = fabsf(e->amount);
    return in_order(a < 1.0f ? 1.0f / a : a);
}
static int is_active(VWorld *v, const VEffect *e) { return e->is_task ? holds(v, e->until) : (uint64_t)v->tick < e->until; }
static void add_effect(VWorld *v, VList *l, VEffect new) {
    World *w = (World *)v;
    VEffect *to = get((size_t)(l->count + 1) * sizeof *to);
    int64_t n = 0;
    for (int64_t i = 0; i < l->count; i++) {
        VEffect *e = &l->at[i];
        int same_end = e->is_task == new.is_task && e->until == new.until;
        int replaced = e->name == new.name && (e->is_task || new.is_task ? same_end : e->until <= new.until && strength(e) <= strength(&new));
        if (is_active(v, e) && !replaced) to[n++] = *e;
    }
    to[n++] = new;
    if (v->careful) later(w, l->at, to); else free(l->at);
    KEEP(w, *l);
    *l = (VList){ to, n };
}
/* Effects multiply. Of those with the same name only the strongest counts, for as long as it lasts. */
static float amount(VWorld *v, const VList *l) {
    float all = 1;
    for (int64_t i = 0; i < l->count; i++) {
        const VEffect *e = &l->at[i], *best = e;
        int first = is_active(v, e);
        for (int64_t j = 0; j < i && first; j++) first = l->at[j].name != e->name || !is_active(v, &l->at[j]);
        if (!first) continue;
        for (int64_t j = i + 1; j < l->count; j++)
            if (l->at[j].name == e->name && is_active(v, &l->at[j]) && strength(&l->at[j]) >= strength(best)) best = &l->at[j];
        all *= best->amount;
    }
    return all;
}

static const VRt RT = { fault, keep_more, finish_step, holds, add_effect, amount, start, stop, need, say };

/* --- objects -------------------------------------------------------------------------------------------------- */
static void set_first(const Col *c, int row) {
    void *at = (char *)c->c.data + (size_t)row * WIDTH[c->store];
    switch (c->store) {
    case V_NUM: *(float *)at = c->first; break;
    case V_BOOL: *(_Bool *)at = c->first != 0; break;
    case V_TICK: *(int64_t *)at = c->tick; break;
    default: memset(at, 0, WIDTH[c->store]);
    }
}
static void make_room(Kind *k, VKind *seen, int room) {
    for (int i = 0; i < k->count; i++) {
        k->cols[i]->c.data = more(k->cols[i]->c.data, (size_t)room * WIDTH[k->cols[i]->store]);
        if (k->cols[i]->tuning) k->cols[i]->own = more(k->cols[i]->own, (size_t)room);
    }
    seen->place = more(seen->place, (size_t)room * sizeof(int32_t));
    k->room = room;
}
/* Everyone after this one moves up, so the oldest stay first. */
static void take_row(Kind *k, VKind *seen, int row) {
    size_t n = (size_t)(--seen->rows - row);
    for (int i = 0; i < k->count; i++) {
        Col *c = k->cols[i];
        size_t wide = WIDTH[c->store];
        char *at = (char *)c->c.data + (size_t)row * wide;
        memmove(at, at + wide, n * wide);
        if (c->own) memmove(c->own + row, c->own + row + 1, n);
    }
    memmove(seen->place + row, seen->place + row + 1, n * sizeof(int32_t));
}
static int find_kind(const World *w, const char *name) {
    for (int i = 0; i < w->v.kind_count; i++) if (!strcmp(w->kinds[i].name, name)) return i;
    return -1;
}
static Col *find_col(const Kind *k, const char *name) {
    for (int i = 0; i < k->count; i++) if (!strcmp(k->cols[i]->name, name)) return k->cols[i];
    return NULL;
}
V_EXPORT VLink vr_spawn(World *w, const char *kind, const char *name, uint64_t host_id) {
    int k = find_kind(w, kind);
    if (k < 0 || !w->kinds[k].live) return 0;
    VWorld *v = &w->v;
    int p = w->first_free;
    /* a place is given up when its numbers are used up, so that no old link can ever lead to a newcomer */
    while (p < v->place_count && (v->places[p].kind >= 0 || v->places[p].generation == UINT32_MAX)) p++;
    if (p == v->place_count) {
        if (p == w->place_room) {
            w->place_room = p ? p * 2 : 64;
            v->places = more(v->places, (size_t)w->place_room * sizeof(VPlace));
        }
        memset(&v->places[p], 0, sizeof(VPlace));
        v->place_count++;
    }
    w->first_free = p + 1;
    VKind *seen = &v->kinds[k];
    int row = seen->rows++; /* newcomers go last, whichever place they get */
    if (row == w->kinds[k].room) make_room(&w->kinds[k], seen, row ? row * 2 : 16);
    for (int i = 0; i < w->kinds[k].count; i++) {
        set_first(w->kinds[k].cols[i], row);
        if (w->kinds[k].cols[i]->own) w->kinds[k].cols[i]->own[row] = 0;
    }
    seen->place[row] = p;
    size_t n = strlen(name) + 1;
    VPlace *at = &v->places[p];
    *at = (VPlace){ .generation = at->generation + 1, .kind = k, .row = row, .first_task = -1, .host_id = host_id, .name = get(n) };
    memcpy(at->name, name, n);
    return (VLink)p << 32 | at->generation;
}
V_EXPORT int vr_despawn(World *w, VLink who) {
    VWorld *v = &w->v;
    if (!v_exists(v, who)) return 0;
    VPlace *p = &v->places[who >> 32];
    char why[256];
    snprintf(why, sizeof why, "%s is gone", p->name);
    /* everyone who ends because of this is told in the order in which they were started */
    for (int i = 0; i < w->order_count; i++) {
        VTask *t = task(w, w->order[i]);
        if (!t) continue;
        int ends = t->owner == who;
        for (int j = 0; j < V_NEEDS; j++) ends |= t->needs[j] == who;
        if (ends) end(w, t, why);
    }
    Kind *k = &w->kinds[p->kind];
    VKind *seen = &v->kinds[p->kind];
    int row = p->row;
    for (int i = 0; i < k->count; i++) if (k->cols[i]->store == V_LIST) free(((VList *)k->cols[i]->c.data)[row].at);
    take_row(k, seen, row);
    for (int i = row; i < seen->rows; i++) v->places[seen->place[i]].row = i;
    free(p->name);
    if (w->first_free > (int)(who >> 32)) w->first_free = (int)(who >> 32);
    p->kind = -1;
    p->name = NULL;
    return 1;
}

/* --- time ----------------------------------------------------------------------------------------------------- */
static void clear_order(World *w) {
    int n = 0;
    for (int i = 0; i < w->order_count; i++) if (task(w, w->order[i])) w->order[n++] = w->order[i];
    w->order_count = n;
}
static void report(World *w, const char *name) {
    char text[256];
    snprintf(text, sizeof text, "%s stopped at line %d: %s", name, w->fault_line, w->why);
    whole_letters(text);
    note(w, 1, text);
}
static void step(World *w, int careful) {
    w->v.careful = careful && w->undo;
    w->v.log_used = 0;
    w->v.depth = 0;
    w->v.budget = V_BUDGET;
}
static void finish(World *w) {
    finish_step(&w->v);
    w->v.careful = 0;
}
static void update(World *w) {
    const VBound *b = &w->versions->b;
    for (int k = 0; k < b->game->kind_count; k++) {
        const VKindInfo *info = &b->game->kinds[k];
        if (!info->update) continue;
        volatile int from = 0;
        while (setjmp(w->stop)) {
            undo_step(w);
            char name[128];
            snprintf(name, sizeof name, "%s.update", info->name);
            report(w, name);
            from = w->v.row + 1;
        }
        step(w, info->update_fails);
        info->update(&w->v, b, from);
        finish(w);
    }
}
static void run_task(World *w, uint64_t id) {
    VTask *t = task(w, id);
    if (!t || t->phase != 1 || t->wake > w->v.tick) return;
    t->stands_in_for = 0;
    w->v.running = id;
    step(w, 1);
    if (setjmp(w->stop)) {
        undo_step(w);
        w->v.running = w->v.careful = 0;
        t = task(w, id);
        char why[256];
        snprintf(why, sizeof why, "an error at line %d: %s", w->fault_line, w->why);
        explain(w, t, 1, why);
        report(w, t->info->name);
        t->phase = 2;
        return;
    }
    int how = t->info->turn(&w->v, t->bound, t);
    finish(w);
    w->v.running = 0;
    if (how == V_DONE) t->phase = 2;
}
static Col *role(const World *w, int kind, int which, int i) {
    int at = w->kinds[kind].role[which];
    return at < 0 ? NULL : w->kinds[kind].cols[at + i];
}
/* Works out this tick's movement for every body that gameplay code moves. */
static void move_bodies(World *w) {
    VWorld *v = &w->v;
    float dt = v->dt;
    w->move_count = 0;
    if (w->move_room < v->place_count) {
        w->move_room = v->place_count;
        w->moves = more(w->moves, (size_t)w->move_room * sizeof(VMove));
    }
    for (int k = 0; k < v->kind_count; k++) {
        if (!role(w, k, V_MOVES, 0)) continue;
        float *velocity[3], *push[3], *gravity = role(w, k, V_GRAVITY, 0)->c.data;
        const _Bool *moves = role(w, k, V_MOVES, 0)->c.data, *ground = role(w, k, V_GROUND, 0)->c.data;
        for (int i = 0; i < 3; i++) {
            velocity[i] = role(w, k, V_VELOCITY, i)->c.data;
            push[i] = role(w, k, V_PUSH, i)->c.data;
        }
        for (int row = 0; row < v->kinds[k].rows; row++) {
            if (!moves[row]) continue;
            if (ground[row] && velocity[1][row] < 0) velocity[1][row] = 0;
            /* Move at the average of this tick's start and end speeds, so the tick rate cannot change a jump */
            float fall = gravity[row] * dt, d[3];
            velocity[1][row] -= fall;
            push[1][row] += fall * dt * 0.5f;
            for (int i = 0; i < 3; i++) {
                d[i] = velocity[i][row] * dt + push[i][row];
                push[i][row] = 0;
            }
            int32_t place = v->kinds[k].place[row];
            const VPlace *p = &v->places[place];
            if (isfinite(d[0]) && isfinite(d[1]) && isfinite(d[2])) {
                w->moves[w->move_count++] = (VMove){ (VLink)(uint32_t)place << 32 | p->generation, p->host_id, d[0], d[1], d[2], 0 };
                continue;
            }
            for (int i = 0; i < 3; i++) velocity[i][row] = 0;
            gravity[row] = 0;
            char text[256];
            snprintf(text, sizeof text, "%.150s cannot move, because its velocity or gravity is not a number", p->name);
            note(w, 1, text);
        }
    }
}
V_EXPORT int vr_tick(World *w, const VInput *in, size_t count) {
    VWorld *v = &w->v;
    for (size_t i = 0; i < count; i++) if (!v_exists(v, in[i].object)) return 0;
    for (int k = 0; k < v->kind_count; k++) {
        size_t rows = (size_t)v->kinds[k].rows;
        if (!w->kinds[k].live || w->kinds[k].role[V_JUMP] < 0) continue;
        for (int a = 0; a < 3; a++) if (rows) memset(role(w, k, V_DIRECTION, a)->c.data, 0, rows * sizeof(float));
        if (rows) memset(role(w, k, V_JUMP, 0)->c.data, 0, rows), memset(role(w, k, V_DASH, 0)->c.data, 0, rows);
    }
    for (size_t i = 0; i < count; i++) {
        int k = v->places[in[i].object >> 32].kind, row = v_row(v, in[i].object);
        Col *c = role(w, k, V_GROUND, 0);
        if (c) ((_Bool *)c->c.data)[row] = (in[i].flags & 1) != 0;
        if ((c = role(w, k, V_JUMP, 0))) {
            ((_Bool *)c->c.data)[row] = (in[i].flags & 2) != 0;
            ((_Bool *)role(w, k, V_DASH, 0)->c.data)[row] = (in[i].flags & 4) != 0;
            NUM(role(w, k, V_DIRECTION, 0), row) = in[i].x;
            NUM(role(w, k, V_DIRECTION, 2), row) = in[i].y;
        }
    }
    w->move_count = 0;
    v->tick++;
    update(w);
    v->in_tasks = 1;
    clear_order(w);
    int last = w->order_count;
    for (int i = 0; i < last; i++) run_task(w, w->order[i]);
    v->in_tasks = 0;
    for (int i = 0; i < w->order_count; i++) {
        VTask *t = task(w, w->order[i]);
        if (t && t->phase == 2) end(w, t, NULL);
    }
    clear_order(w);
    move_bodies(w);
    return 1;
}

/* --- live edits ----------------------------------------------------------------------------------------------- */
static int64_t text_id(World *w, const char *text) {
    for (int i = 0; i < w->text_count; i++) if (!strcmp(w->texts[i], text)) return i;
    w->texts = more(w->texts, (size_t)(w->text_count + 1) * sizeof(char *));
    size_t n = strlen(text) + 1;
    memcpy(w->texts[w->text_count] = get(n), text, n);
    return w->text_count++;
}
/* The first task that can still touch this column, or, without one, anything of this kind. */
static VTask *who_uses(const World *w, int kind, const Col *c) {
    for (int i = 0; i < w->order_count; i++) {
        VTask *t = task(w, w->order[i]);
        for (int u = 0; t && u < t->info->use_count; u++) {
            const int *use = &t->info->uses[u * 2];
            if (t->bound->rows[use[0]] == kind && (!c || (const Col *)t->bound->at[use[0]][use[1]] == c)) return t;
        }
    }
    return NULL;
}
static int refuse(World *w, VRefusal *why, const char *kind, const char *field, const VTask *t, int line) {
    why->line = line;
    snprintf(why->field, sizeof why->field, "%s%s%s", kind, field ? "." : "", field ? field : "");
    if (t) {
        COPY(why->task, t->info->name);
        COPY(why->owner, w->v.places[t->owner >> 32].name);
        size_t n = strlen(why->message);
        snprintf(why->message + n, sizeof why->message - n, " is still used by \"%s\", which is running on %s%s", why->task, why->owner,
                 field ? ". Save again when it finishes" : "");
    }
    return 0;
}
static Col *new_col(const VColumnInfo *x, int room) {
    Col *c = get(sizeof *c);
    COPY(c->name, x->name);
    COPY(c->shown, x->shown);
    c->store = x->store;
    c->role = x->role;
    c->tuning = x->tuning;
    c->c.data = get((size_t)room * WIDTH[c->store]);
    if (c->tuning) c->own = get((size_t)room);
    return c;
}
static void drop_col(const Col *c, int rows) {
    if (c->store == V_LIST) for (int i = 0; i < rows; i++) free(((VList *)c->c.data)[i].at);
    free(c->c.data);
    free(c->own);
}
static const VKindInfo *kind_info(const VGame *g, const char *name) {
    for (int i = 0; i < g->kind_count; i++) if (!strcmp(g->kinds[i].name, name)) return &g->kinds[i];
    return NULL;
}
static const VColumnInfo *column_info(const VKindInfo *k, const char *name) {
    for (int i = 0; i < k->column_count; i++) if (!strcmp(k->columns[i].name, name)) return &k->columns[i];
    return NULL;
}
/* Makes this version the one that runs from the next tick on, or changes nothing and says why. */
V_EXPORT int vr_adopt(World *w, const VGame *g, VRefusal *why) {
    VWorld *v = &w->v;
    memset(why, 0, sizeof *why);
    if (g->abi != VOLLEY_RT_ABI) {
        COPY(why->message, "This was compiled for another version of Volley");
        return 0;
    }
    /* everything is checked before anything changes */
    for (int k = 0; k < v->kind_count; k++) {
        Kind *old = &w->kinds[k];
        const VKindInfo *new = kind_info(g, old->name);
        if (!old->live) continue;
        if (!new) {
            snprintf(why->message, sizeof why->message, "%s", old->name);
            if (v->kinds[k].rows) {
                strcat(why->message, " is still used by objects in the level");
                return refuse(w, why, old->name, NULL, NULL, 0);
            }
            VTask *t = who_uses(w, k, NULL);
            if (t) return refuse(w, why, old->name, NULL, t, 0);
            continue;
        }
        for (int i = 0; i < old->count; i++) {
            const Col *c = old->cols[i];
            const VColumnInfo *n = column_info(new, c->name);
            if (!n) {
                VTask *t = who_uses(w, k, c);
                snprintf(why->message, sizeof why->message, "%s.%s", old->name, c->name);
                if (t) return refuse(w, why, old->name, c->name, t, 0);
                continue;
            }
            if (strcmp(n->shown, c->shown) || n->store != c->store) {
                snprintf(why->message, sizeof why->message, "%s.%s changed from %s to %s, which needs a migration", old->name, c->name, c->shown, n->shown);
                return refuse(w, why, old->name, c->name, NULL, n->line);
            }
            if (n->tuning != c->tuning) {
                snprintf(why->message, sizeof why->message, "%s.%s cannot switch between tuning and state while the game runs", old->name, c->name);
                return refuse(w, why, old->name, c->name, NULL, n->line);
            }
        }
    }
    memset(why, 0, sizeof *why);
    for (int i = 0; i < g->kind_count; i++) {
        if (find_kind(w, g->kinds[i].name) >= 0) continue;
        int k = v->kind_count++;
        w->kinds = more(w->kinds, (size_t)v->kind_count * sizeof(Kind));
        v->kinds = more(v->kinds, (size_t)v->kind_count * sizeof(VKind));
        memset(&w->kinds[k], 0, sizeof(Kind));
        memset(&v->kinds[k], 0, sizeof(VKind));
        COPY(w->kinds[k].name, g->kinds[i].name);
    }
    Version *new = get(sizeof *new);
    int *kind_of = get((size_t)v->kind_count * sizeof(int)), *rows = get((size_t)g->kind_count * sizeof(int));
    VColumn *const **at = get((size_t)g->kind_count * sizeof *at);
    for (int k = 0; k < v->kind_count; k++) {
        Kind *old = &w->kinds[k];
        const VKindInfo *info = kind_info(g, old->name);
        kind_of[k] = info ? (int)(info - g->kinds) : -1;
        old->live = info != NULL;
        int n = info ? info->column_count : 0;
        Col **cols = get((size_t)n * sizeof *cols);
        for (int i = 0; i < old->count; i++) {
            const VColumnInfo *x = info ? column_info(info, old->cols[i]->name) : NULL;
            if (x) { cols[x - info->columns] = old->cols[i]; continue; }
            /* No code that can still run looks at this column. What compiled code points to stays, and is empty. */
            Col *c = old->cols[i];
            drop_col(c, v->kinds[k].rows);
            c->c.data = NULL;
            c->own = NULL;
            w->gone = more(w->gone, (size_t)(w->gone_count + 1) * sizeof(Col *));
            w->gone[w->gone_count++] = c;
        }
        for (int r = 0; r < V_ROLES; r++) old->role[r] = -1;
        for (int i = 0; i < n; i++) {
            const VColumnInfo *x = &info->columns[i];
            int is_new = !cols[i];
            if (is_new) cols[i] = new_col(x, old->room);
            Col *c = cols[i];
            c->first = x->first;
            c->tick = x->tick;
            if (old->role[x->role] < 0) old->role[x->role] = i;
            for (int row = 0; row < v->kinds[k].rows; row++)
                if (is_new || (c->tuning && !c->own[row])) set_first(c, row);
        }
        VColumn **seen = get((size_t)n * sizeof *seen);
        for (int i = 0; i < n; i++) seen[i] = &cols[i]->c;
        free(old->cols);
        old->cols = cols;
        old->count = n;
        if (info) at[info - g->kinds] = seen, rows[info - g->kinds] = k; else free(seen);
    }
    int64_t *texts = get((size_t)g->text_count * sizeof *texts);
    for (int i = 0; i < g->text_count; i++) texts[i] = text_id(w, g->texts[i]);
    /* older versions have to tell the new kinds from their own */
    for (Version *o = w->versions; o; o = o->next) {
        int *longer = get((size_t)v->kind_count * sizeof(int));
        for (int k = 0; k < v->kind_count; k++) {
            longer[k] = -1;
            for (int i = 0; i < o->b.game->kind_count; i++) if (o->b.rows[i] == k) longer[k] = i;
        }
        free((void *)o->b.kind_of);
        o->b.kind_of = longer;
    }
    new->b = (VBound){ g, (VColumn *const *const *)at, kind_of, rows, texts };
    new->next = w->versions;
    w->versions = new;
    w->fault_count = 0; /* what goes wrong after an edit is news */
    return 1;
}

/* --- everything else ------------------------------------------------------------------------------------------ */
V_EXPORT World *vr_new(int hz, int max_tasks, int undo) {
    World *w = get(sizeof *w);
    w->v.rt = &RT;
    w->v.hz = hz;
    w->v.dt = (float)(1.0 / (double)hz);
    w->max_tasks = max_tasks;
    w->undo = undo;
    w->v.tasks = get((size_t)(max_tasks + 1) * sizeof(VTask));
    w->free_slots = get((size_t)(max_tasks + 1) * sizeof(int32_t));
    for (int i = 0; i <= max_tasks; i++) w->free_slots[w->free_count++] = max_tasks - i;
    return w;
}
V_EXPORT void vr_free(World *w) {
    VWorld *v = &w->v;
    for (int k = 0; k < v->kind_count; k++) {
        for (int i = 0; i < w->kinds[k].count; i++) drop_col(w->kinds[k].cols[i], v->kinds[k].rows), free(w->kinds[k].cols[i]);
        free(w->kinds[k].cols);
        free(v->kinds[k].place);
    }
    for (int i = 0; i < w->gone_count; i++) free(w->gone[i]);
    for (int i = 0; i <= w->max_tasks; i++) free(v->tasks[i].locals);
    for (int i = 0; i < v->place_count; i++) free(v->places[i].name);
    for (int i = 0; i < w->text_count; i++) free(w->texts[i]);
    for (Version *o = w->versions, *next; o; o = next) {
        next = o->next;
        for (int i = 0; i < o->b.game->kind_count; i++) free((void *)o->b.at[i]);
        free((void *)o->b.at), free((void *)o->b.kind_of), free((void *)o->b.rows), free((void *)o->b.texts), free(o);
    }
    free(w->kinds), free(v->kinds), free(v->tasks), free(v->places), free(v->log), free(w->free_slots), free(w->order), free(w->texts);
    free(w->messages.at), free(w->endings.at), free(w->new_endings.at), free(w->faults), free(w->moves), free(w->later), free(w->gone), free(w);
}
V_EXPORT const VMove *vr_moves(const World *w, size_t *count) { *count = (size_t)w->move_count; return w->moves; }
V_EXPORT int vr_message(World *w, int endings, VMessage *out) { return take_message(endings ? &w->endings : &w->messages, out); }
V_EXPORT int vr_live_tasks(const World *w) { return w->alive; }
V_EXPORT int vr_exists(const World *w, VLink who) { return v_exists(&w->v, who); }
V_EXPORT int64_t vr_now(const World *w) { return w->v.tick; }
static Col *col_of(const World *w, VLink who, const char *name, int *row) {
    if (!v_exists(&w->v, who)) return NULL;
    *row = v_row(&w->v, who);
    return find_col(&w->kinds[w->v.places[who >> 32].kind], name);
}
/* Where a value of an object is kept, until the next object comes or goes, and what kind of value it is. */
V_EXPORT void *vr_field(const World *w, VLink who, const char *name, int *store) {
    int row;
    Col *c = col_of(w, who, name, &row);
    if (!c || c->store > V_LINK) return NULL;
    *store = c->store;
    return (char *)c->c.data + (size_t)row * WIDTH[c->store];
}
V_EXPORT int vr_get_tuning(const World *w, VLink who, const char *name, float *value, int *is_own) {
    int row;
    Col *c = col_of(w, who, name, &row);
    if (!c || !c->tuning) return 0;
    *value = NUM(c, row);
    *is_own = c->own[row];
    return 1;
}
V_EXPORT int vr_set_tuning(World *w, VLink who, const char *name, const float *value) {
    int row;
    Col *c = col_of(w, who, name, &row);
    if (!c || !c->tuning) return 0;
    c->own[row] = value != NULL;
    NUM(c, row) = value ? *value : c->first;
    return 1;
}
/* --- the state in one number ---------------------------------------------------------------------------------- */
/* Two worlds with the same hash go on in the same way, given the same inputs and edits. So everything that can make a
 * difference later is in here: besides the values, which of them are an object's own, which code is running, and what
 * every waiting task is in the middle of. Left out is what makes no difference: where something is kept in memory,
 * effects that are over, this tick's input, names, and messages. */
static uint64_t mix(uint64_t h, const void *at, size_t n) {
    for (size_t i = 0; i < n; i++) h = (h ^ ((const unsigned char *)at)[i]) * 0x100000001b3u;
    return h;
}
static uint64_t mix_whole(uint64_t h, int64_t n) { return mix(h, &n, 8); }
static uint64_t mix_text(uint64_t h, const char *text) { return mix(h, text, strlen(text) + 1); }
static uint64_t mix_float(uint64_t h, float f) {
    uint32_t bits;
    memcpy(&bits, &f, 4);
    if (f != f) bits = 0x7fc00000; /* there are many ways to say "not a number", and they all mean the same */
    return mix(h, &bits, 4);
}
/* Somebody is known by kind and age. All who are gone are the same nobody. */
static uint64_t mix_link(uint64_t h, const World *w, VLink who) {
    if (!v_exists(&w->v, who)) return mix_whole(h, -1);
    const VPlace *p = &w->v.places[who >> 32];
    return mix_whole(mix_text(h, w->kinds[p->kind].name), p->row);
}
/* Which of the tasks this is, counted in the order in which they were started. */
static int64_t nth_task(const World *w, uint64_t id) {
    int64_t n = 0;
    for (int i = 0; i < w->order_count; i++) {
        const VTask *t = task(w, w->order[i]);
        if (t && (t->id == id || t->stands_in_for == id)) return n;
        n += t != NULL;
    }
    return -1;
}
static uint64_t mix_effects(uint64_t h, World *w, const VList *l) {
    for (int64_t i = 0; i < l->count; i++) {
        const VEffect *e = &l->at[i];
        if (!is_active(&w->v, e)) continue;
        if (e->name >= 0) h = mix_text(h, w->texts[e->name]);
        h = mix_whole(mix_float(h, e->amount), e->is_task ? -2 - nth_task(w, e->until) : (int64_t)e->until);
    }
    return mix_whole(h, -1);
}
static uint64_t mix_task(uint64_t h, const World *w, const VTask *t) {
    h = mix_link(mix_text(mix_whole(h, (int64_t)t->bound->game->code), t->info->name), w, t->owner);
    h = mix_whole(mix_whole(mix_whole(h, t->wake), t->stepped), t->state);
    for (int i = 0; i < V_NEEDS; i++) if (t->needs[i]) h = mix_link(h, w, t->needs[i]);
    for (int i = 0; i < t->info->local_count; i++) {
        const VLocalInfo *l = &t->info->locals[i];
        const char *at = (const char *)t->locals + l->offset;
        const VVec *v = (const void *)at;
        switch (l->type) {
        case V_L_NUM: h = mix_float(h, *(const float *)(const void *)at); break;
        case V_L_VEC: h = mix_float(mix_float(mix_float(h, v->x), v->y), v->z); break;
        case V_L_BOOL: h = mix_whole(h, *(const _Bool *)at); break;
        case V_L_TEXT: h = mix_text(h, *(const char *const *)(const void *)at ? *(const char *const *)(const void *)at : ""); break;
        case V_L_LINK: h = mix_link(h, w, *(const VLink *)(const void *)at); break;
        default: h = mix_whole(h, *(const int64_t *)(const void *)at);
        }
    }
    return h;
}
V_EXPORT uint64_t vr_hash(World *w) {
    const VWorld *v = &w->v;
    const VGame *g = w->versions->b.game;
    uint64_t h = mix_whole(mix_whole(0xcbf29ce484222325u, v->tick), (int64_t)g->code);
    h = mix_whole(mix_whole(mix_whole(h, v->hz), w->max_tasks), w->undo);
    for (int i = 0; i < g->kind_count; i++) {
        const int at = w->versions->b.rows[i];
        const Kind *k = &w->kinds[at];
        const VKind *seen = &v->kinds[at];
        h = mix_whole(mix_text(h, k->name), seen->rows);
        for (int row = 0; row < seen->rows; row++) {
            h = mix_whole(h, (int64_t)v->places[seen->place[row]].host_id);
            for (int j = 0; j < k->count; j++) {
                const Col *c = k->cols[j];
                const char *data = (const char *)c->c.data + (size_t)row * WIDTH[c->store];
                if (c->role == V_DIRECTION || c->role == V_JUMP || c->role == V_DASH) continue;
                switch (c->store) {
                case V_NUM: h = mix_float(h, *(const float *)(const void *)data); break;
                case V_BOOL: h = mix_whole(h, *(const _Bool *)data); break;
                case V_LINK: h = mix_link(h, w, *(const VLink *)(const void *)data); break;
                case V_TICK: h = mix_whole(h, *(const int64_t *)(const void *)data); break;
                default: h = mix_effects(h, w, (const void *)data);
                }
                /* a value of its own stays when the default changes */
                if (c->own) h = mix_whole(h, c->own[row]);
            }
        }
    }
    for (int i = 0; i < w->order_count; i++) {
        const VTask *t = task(w, w->order[i]);
        if (t) h = mix_task(h, w, t);
    }
    return h;
}
