/* The world that compiled Juke code runs in: objects, tasks, effects, errors, tuning and live edits.
 *
 * docs/specification.md says what it has to do. The runtime from before Juke, history/runtime, is what it is held
 * against, except for what an error leaves behind: here a step that fails has changed nothing. */
#include "juke_rt.h"
#include <fenv.h>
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
    VRows rows; /* for a list of parts, with names of its own */
} Col;
typedef struct Kind {
    char name[64];
    int live, room, count, made;
    Col **cols;
    int role[V_ROLES]; /* the first column with that role, or -1 */
} Kind;
typedef struct Version { struct Version *next; VBound b; } Version;
typedef struct VMessage { uint32_t is_fault, was_undone; uint64_t tick; char text[256]; } VMessage;
typedef struct Ring { VMessage *at; int first, count; } Ring;
typedef struct VInput { VLink object; float x, y; uint32_t flags, reserved; } VInput;
typedef struct VMove { VLink object; uint64_t host_id; float dx, dy, dz; uint32_t reserved; } VMove;
/* What the world outside has to know, in the order in which it happened. */
enum { V_MADE, V_GONE_NOW, V_CUE };
typedef struct VEvent { uint32_t what, reserved; VLink object; uint64_t host_id; const char *text; } VEvent;
/* Who touches whom, for those who want to know. */
typedef struct Touch { VLink a, b; int kind, which; } Touch;
typedef struct VRefusal { int32_t line; char message[512], field[192], task[96], owner[64]; } VRefusal;
typedef struct Later { void *if_kept, *if_undone; int is_list; } Later;
/* The memory of a list, and a copy of it as it was when the step began. */
typedef struct Whole { VBlock *of; void *was; } Whole;
/* Memory of a list that nobody needs at the moment. The next list that needs some gets it. */
typedef struct Spare { VBlock *block; int64_t since; } Spare;
enum { MOST_SPARE = 64, SPARE_BYTES = 256 };
typedef struct Fault { char text[256]; int64_t tick; } Fault;
typedef struct World {
    VWorld v;
    Kind *kinds;
    int place_room, first_free; /* no place before this one is free */
    Version *versions; /* the newest first */
    int max_tasks, alive;
    int max_objects, objects;
    /* What this step wants to destroy, and whom it has made. The step can still fail. */
    VLink *doomed, *made;
    int doomed_count, doomed_room, made_count, made_room;
    VEvent *events; /* the last ones belong to a step that can still fail */
    int event_count, event_room, sure_events;
    Touch *touching, *before; /* now, by who goes first, and in the last tick, sorted by link */
    int touch_count, touch_room, before_count, before_room;
    int in_step;
    int32_t *free_slots;
    int free_count;
    uint64_t next_id;
    /* Every task in the order in which it was started. Those that are gone are skipped, and cleared out now and then. */
    uint64_t *order;
    int order_count, order_room;
    char **texts; /* some are free, and NULL */
    int text_count;
    Ring messages, endings, new_endings;
    int said; /* messages of the step that is running */
    Fault *faults;
    int fault_count;
    VMove *moves;
    int move_count, move_room;
    Later *later;
    int later_count, later_room;
    Whole *whole;
    int whole_count, whole_room;
    Spare spare[MOST_SPARE];
    int spare_count;
    jmp_buf stop;
    int fault_line;
    const char *why;
    char why_text[96];
    int undo;
} World;

static void *get(size_t n) {
    void *p = calloc(1, n ? n : 1);
    if (!p) { fputs("Juke: out of memory\n", stderr); abort(); }
    return p;
}
static void *more(void *old, size_t n) {
    void *p = realloc(old, n ? n : 1);
    if (!p) { fputs("Juke: out of memory\n", stderr); abort(); }
    return p;
}
static const size_t WIDTH[] = { sizeof(float), sizeof(_Bool), sizeof(VLink), sizeof(int64_t), sizeof(VList), sizeof(VItems), sizeof(VItems), sizeof(VItems), sizeof(VItems) };
/* Room for one more at the end of an array. */
#define ROOM(at, count, room) do { if ((count) == (room)) { (room) = (room) ? (room) * 2 : 16; (at) = more((at), (size_t)(room) * sizeof *(at)); } } while (0)
#define NUM(col, row) (((float *)(col)->c.data)[row])
#define COPY(to, from) snprintf(to, sizeof to, "%s", from)

static const char *name_of(const World *w, VLink who, char *to, size_t room) {
    const VPlace *p = &w->v.places[who >> 32];
    if (p->name) return p->name;
    snprintf(to, room, "%s %d", w->kinds[p->kind].name, p->number);
    return to;
}
#define NAME(w, who) name_of(w, who, (char[96]){ 0 }, 96)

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
    m->is_fault = (uint32_t)fault;
    m->tick = (uint64_t)w->v.tick;
    snprintf(m->text, sizeof m->text, "%s on %s stopped: %s", t->info->name, NAME(w, t->owner), why);
    whole_letters(m->text);
}

/* --- steps that can be undone --------------------------------------------------------------------------------- */
static V_NEVER_BACK void fault(VWorld *v, int line, const char *why) {
    World *w = (World *)v;
    w->fault_line = line;
    w->why = why;
    longjmp(w->stop, 1);
}
/* So much can be written down about the fields of objects in one step. What is about the memory of lists comes on top,
 * because another world with the same state can have it somewhere else. */
static const size_t MOST_KEPT = (size_t)256 << 20;
static void keep_more(VWorld *v) {
    const size_t most = MOST_KEPT + v->log_apart, room = v->log_room ? v->log_room * 2 : 4096;
    if (v->log_room >= most) fault(v, v->line, "This changed too much at once and was stopped");
    v->log_room = room < most ? room : most;
    if (room > MOST_KEPT) v->unfinished = 1; /* it must not have more room in the next step */
    v->log = more(v->log, v->log_room);
}
/* An array has got a new place in memory. What was written down about it belongs there now. */
static void moved(World *w, uintptr_t old, size_t size, void *new) {
    VWorld *v = &w->v;
    if (!v->careful) return;
    for (size_t at = v->log_used; at;) {
        uintptr_t where;
        uint64_t n;
        memcpy(&where, v->log + at - 16, sizeof where);
        memcpy(&n, v->log + at - 8, 8);
        if (where - old < size) {
            where = where - old + (uintptr_t)new;
            memcpy(v->log + at - 16, &where, sizeof where);
        }
        at -= ((n + 7) & ~(uint64_t)7) + 16;
    }
}
#define KEEP(w, place) v_keep(&(w)->v, &(place), sizeof(place))
#define KEEP_APART(w, place) do { if ((w)->v.careful) (w)->v.log_apart += ((sizeof(place) + 7) & ~(size_t)7) + 16; KEEP(w, place); } while (0)
/* Memory for a list. What was in it before is still in there. */
static void *list_memory(World *w, size_t bytes) {
    int best = -1;
    for (int i = 0; i < w->spare_count; i++) {
        const size_t has = w->spare[i].block->bytes;
        if (has >= bytes && has / 4 <= bytes && (best < 0 || has < w->spare[best].block->bytes)) best = i;
    }
    VBlock *b;
    if (best >= 0) b = w->spare[best].block, w->spare[best] = w->spare[--w->spare_count];
    else b = more(NULL, sizeof *b + bytes), b->bytes = bytes;
    b->new_in = w->v.step, b->count_kept_in = b->whole_in = 0, b->all_here = w->v.departures, b->later = -1;
    return b + 1;
}
static void drop_list(World *w, void *at) {
    if (!at) return;
    VBlock *b = (VBlock *)at - 1;
    if (b->bytes < SPARE_BYTES || w->spare_count == MOST_SPARE) { free(b); return; }
    w->spare[w->spare_count++] = (Spare){ b, w->v.tick };
}
/* Nothing is kept that nobody has needed for two seconds. */
static void drop_spare(World *w, int64_t before) {
    int n = 0;
    for (int i = 0; i < w->spare_count; i++)
        if (w->spare[i].since < before) free(w->spare[i].block); else w->spare[n++] = w->spare[i];
    w->spare_count = n;
}
static void later(World *w, void *if_kept, void *if_undone) {
    /* until the step is over, its code can still look at it */
    if (!w->in_step) { free(if_kept); return; }
    if (w->later_count == w->later_room) {
        w->later_room = w->later_room ? w->later_room * 2 : 64;
        w->later = more(w->later, (size_t)w->later_room * sizeof(Later));
    }
    w->later[w->later_count++] = (Later){ if_kept, if_undone, 0 };
    w->v.unfinished = 1;
}
/* A list gets other memory. The old one is needed until it is certain that this step stays. */
static void other_memory(World *w, VItems *l, VItems new) {
    const int careful = w->v.careful;
    if (careful && l->at && V_BLOCK(l)->new_in == w->v.step) {
        /* this step has got the old one as well, so it is only in between */
        const int64_t i = V_BLOCK(l)->later;
        w->later[i].if_undone = new.at;
        V_BLOCK(&new)->later = i;
        drop_list(w, l->at);
    } else if (careful) {
        V_BLOCK(&new)->later = w->later_count;
        later(w, l->at, new.at);
        w->later[w->later_count - 1].is_list = 1;
        KEEP_APART(w, *l);
    } else drop_list(w, l->at);
    *l = new;
}
/* Only for a list with the memory that it had when the step began. */
static void keep_count(World *w, VItems *l) {
    if (V_BLOCK(l)->count_kept_in == w->v.step) return;
    KEEP_APART(w, l->count);
    V_BLOCK(l)->count_kept_in = w->v.step;
}
static void put_back(const VWas *k, VBlock *to) { memcpy((char *)to + (k->where >> 4), &k->was, k->where & 15); }
/* There is no room for another value. When very many have been written down, whole lists take their place, as they were
 * when the step began. So what is kept is never much more than the lists themselves, and nothing has to be refused. */
static void keep_lists(VWorld *v) {
    enum { MOST = 1 << 16 };
    World *w = (World *)v;
    if (v->items_room < MOST) {
        v->items_room = v->items_room ? v->items_room * 4 : 256;
        v->items = more(v->items, v->items_room * sizeof *v->items);
        return;
    }
    const int known = w->whole_count;
    for (size_t i = v->items_used; i--;) {
        const VWas *k = &v->items[i];
        VBlock *of = k->of;
        if (of->whole_in != v->step) {
            void *was = list_memory(w, of->bytes);
            memcpy(was, of + 1, of->bytes);
            of->whole_in = v->step, of->later = w->whole_count;
            if (w->whole_count == w->whole_room) {
                w->whole_room = w->whole_room ? w->whole_room * 2 : 16;
                w->whole = more(w->whole, (size_t)w->whole_room * sizeof *w->whole);
            }
            w->whole[w->whole_count++] = (Whole){ of, was };
            v->unfinished = 1;
        }
        if (of->later >= known) put_back(k, (VBlock *)w->whole[of->later].was - 1);
    }
    v->items_used = 0;
}
/* The step is over, one way or the other. */
static void drop_kept(World *w) {
    while (w->whole_count) drop_list(w, w->whole[--w->whole_count].was);
    if (w->v.log_room > MOST_KEPT) w->v.log_room = MOST_KEPT;
    v_nothing_kept(&w->v);
}
static void leave(World *, VLink, int tell);
static void unmake(World *, VLink);
static void finish_step(VWorld *v) {
    World *w = (World *)v;
    w->said = 0;
    w->sure_events = w->event_count;
    w->made_count = 0;
    for (int i = 0; i < w->later_count; i++) if (w->later[i].is_list) drop_list(w, w->later[i].if_kept); else free(w->later[i].if_kept);
    w->later_count = 0;
    VMessage m;
    while (take_message(&w->new_endings, &m)) *add_message(&w->endings) = m;
    /* now it is certain, so whoever was destroyed is gone from here on */
    int careful = v->careful, in_step = w->in_step;
    v->careful = w->in_step = 0;
    for (int i = 0; i < w->doomed_count; i++) leave(w, w->doomed[i], 1);
    w->doomed_count = 0;
    v->careful = careful, w->in_step = in_step;
    drop_kept(w);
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
    while (v->items_used) v->items_used--, put_back(&v->items[v->items_used], v->items[v->items_used].of);
    for (int i = 0; i < w->whole_count; i++) memcpy(w->whole[i].of + 1, w->whole[i].was, w->whole[i].of->bytes);
    drop_kept(w);
    /* What was said helps to find the error, so it stays. It is marked, because what it tells about has not happened. */
    for (int i = 1; i <= w->said && i <= w->messages.count; i++)
        w->messages.at[(w->messages.first + w->messages.count - i) % LAST_MESSAGES].was_undone = 1;
    w->said = 0;
    for (int i = 0; i < w->later_count; i++) if (w->later[i].is_list) drop_list(w, w->later[i].if_undone); else free(w->later[i].if_undone);
    while (w->made_count) unmake(w, w->made[--w->made_count]);
    w->event_count = w->sure_events;
    w->later_count = w->new_endings.count = w->doomed_count = v->unfinished = 0;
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
    int soon = v->in_tasks || p->since == v->tick; /* somebody new acts from the next tick on */
    KEEP(w, p->first_task);
    *t = (VTask){ .id = ++w->next_id << SLOT_BITS | (uint64_t)slot, .stands_in_for = before, .owner = owner, .info = info,
                  .bound = b, .locals = get((size_t)info->size), .wake = v->tick + soon, .stepped = -1, .phase = 1,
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
/* Takes out those that are over. Nobody can see that. But this step may have ended a task, and that can still be undone. */
static void still_active(World *w, VList *l) {
    int64_t n = 0;
    for (int64_t i = 0; i < l->count; i++) n += is_active(&w->v, &l->at[i]);
    if (n == l->count) return;
    VEffect *to = get((size_t)n * sizeof *to);
    n = 0;
    for (int64_t i = 0; i < l->count; i++) if (is_active(&w->v, &l->at[i])) to[n++] = l->at[i];
    if (w->v.careful) later(w, l->at, to); else free(l->at);
    KEEP_APART(w, *l);
    *l = (VList){ to, n };
}
static int still_on(VWorld *v, VList *l) {
    still_active((World *)v, l);
    return l->count > 0;
}
static void add_effect(VWorld *v, VList *l, VEffect new) {
    World *w = (World *)v;
    VEffect *to = get((size_t)(l->count + 1) * sizeof *to);
    int64_t n = 0;
    for (int64_t i = 0; i < l->count; i++) {
        VEffect *e = &l->at[i];
        if (!is_active(v, e)) continue;
        v->budget--;
        int same_end = e->is_task == new.is_task && e->until == new.until;
        int replaced = e->name == new.name && (e->is_task || new.is_task ? same_end : e->until <= new.until && strength(e) <= strength(&new));
        if (!replaced) to[n++] = *e;
    }
    to[n++] = new;
    if (v->careful) later(w, l->at, to); else free(l->at);
    KEEP(w, *l);
    *l = (VList){ to, n };
}
/* Effects multiply. Of those with the same name only the strongest counts, for as long as it lasts. */
static float amount(VWorld *v, VList *l) {
    float all = 1;
    still_active((World *)v, l);
    v->budget -= (int32_t)l->count;
    for (int64_t i = 0; i < l->count; i++) {
        const VEffect *e = &l->at[i], *best = e;
        int first = 1;
        for (int64_t j = 0; j < i && first; j++) first = l->at[j].name != e->name;
        if (!first) continue;
        for (int64_t j = i + 1; j < l->count; j++)
            if (l->at[j].name == e->name && strength(&l->at[j]) >= strength(best)) best = &l->at[j];
        all *= best->amount;
    }
    return all;
}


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
static void make_room(World *w, Kind *k, VKind *seen, int room) {
    for (int i = 0; i < k->count; i++) {
        VColumn *c = &k->cols[i]->c;
        size_t wide = WIDTH[k->cols[i]->store], was = (size_t)k->room * wide;
        uintptr_t old = (uintptr_t)c->data;
        c->data = more(c->data, (size_t)room * wide);
        /* a loop that asks many at once also looks at rows that nobody has yet, see v_room */
        memset((char *)c->data + was, 0, (size_t)room * wide - was);
        moved(w, old, was, c->data);
        if (k->cols[i]->tuning) c->own = more(c->own, (size_t)room);
    }
    seen->place = more(seen->place, (size_t)room * sizeof(int32_t));
    k->room = room;
}
static int find_kind(const World *w, const char *name) {
    for (int i = 0; i < w->v.kind_count; i++) if (!strcmp(w->kinds[i].name, name)) return i;
    return -1;
}
static Col *find_col(const Kind *k, const char *name) {
    for (int i = 0; i < k->count; i++) if (!strcmp(k->cols[i]->name, name)) return k->cols[i];
    return NULL;
}
/* Somebody new, with the first values of its kind, as the youngest. */
static VLink new_object(World *w, int k, char *name, uint64_t host_id) {
    VWorld *v = &w->v;
    int p = w->first_free;
    /* a place is given up when its numbers are used up, so that no old link can ever lead to a newcomer */
    while (p < v->place_count && (v->places[p].kind != V_FREE || v->places[p].generation == UINT32_MAX)) p++;
    if (p == v->place_count) {
        if (p == w->place_room) {
            uintptr_t old = (uintptr_t)v->places;
            size_t size = (size_t)w->place_room * sizeof(VPlace);
            w->place_room = p ? p * 2 : 64;
            v->places = more(v->places, (size_t)w->place_room * sizeof(VPlace));
            moved(w, old, size, v->places);
        }
        memset(&v->places[p], 0, sizeof(VPlace));
        v->place_count++;
    }
    w->first_free = p + 1;
    Kind *kind = &w->kinds[k];
    VKind *seen = &v->kinds[k];
    int row = seen->rows; /* newcomers go last, whichever place they get */
    if (row == kind->room) make_room(w, kind, seen, row ? row * 2 : V_ROOM);
    seen->rows++, seen->alive++, w->objects++;
    for (int i = 0; i < kind->count; i++) {
        set_first(kind->cols[i], row);
        if (kind->cols[i]->c.own) kind->cols[i]->c.own[row] = 0;
    }
    seen->place[row] = p;
    VPlace *at = &v->places[p];
    *at = (VPlace){ .generation = at->generation + 1, .kind = k, .row = row, .first_task = -1, .host_id = host_id,
                    .born = ++v->born, .since = v->tick, .name = name, .number = ++kind->made };
    return (VLink)(uint32_t)p << 32 | at->generation;
}
static void event(World *w, uint32_t what, VLink who, const char *text) {
    ROOM(w->events, w->event_count, w->event_room);
    w->events[w->event_count++] = (VEvent){ what, 0, who, w->v.places[who >> 32].host_id, text };
    w->v.unfinished = 1;
}
static void cue(VWorld *v, VLink who, const char *text) { event((World *)v, V_CUE, who, text); }
static VLink make(VWorld *v, const VBound *b, int kind, int line) {
    World *w = (World *)v;
    if (w->objects >= w->max_objects) fault(v, line, "Too many objects are in the level");
    VLink who = new_object(w, b->rows[kind], NULL, 0);
    ROOM(w->made, w->made_count, w->made_room);
    w->made[w->made_count++] = who;
    event(w, V_MADE, who, w->kinds[b->rows[kind]].name);
    return who;
}
/* The step that made it has failed, so it never was. Nobody has been made after it, so it is the last of its kind. */
static void unmake(World *w, VLink who) {
    VPlace *p = &w->v.places[who >> 32];
    VKind *seen = &w->v.kinds[p->kind];
    seen->rows--, seen->alive--, w->objects--;
    w->kinds[p->kind].made--;
    p->kind = V_FREE;
    if (w->first_free > (int)(who >> 32)) w->first_free = (int)(who >> 32);
}
static void destroy(VWorld *v, VLink who) {
    World *w = (World *)v;
    ROOM(w->doomed, w->doomed_count, w->doomed_room);
    w->doomed[w->doomed_count++] = who;
    v->unfinished = 1;
}
/* From here on, somebody is gone for everyone. The memory is cleared up at the end of the tick. */
static void leave(World *w, VLink who, int tell) {
    VWorld *v = &w->v;
    if (!v_exists(v, who)) return;
    char why[256];
    snprintf(why, sizeof why, "%s is gone", NAME(w, who));
    /* everyone who ends because of this is told in the order in which they were started */
    for (int i = 0; i < w->order_count; i++) {
        VTask *t = task(w, w->order[i]);
        if (!t) continue;
        int ends = t->owner == who;
        for (int j = 0; j < V_NEEDS; j++) ends |= t->needs[j] == who;
        if (ends) end(w, t, unless_itself(w, t, why));
    }
    if (tell) event(w, V_GONE_NOW, who, "");
    w->sure_events = w->event_count;
    VPlace *p = &v->places[who >> 32];
    v->kinds[p->kind].alive--, w->objects--;
    p->kind = V_LEFT;
    v->departures++;
}
static void drop_cell(World *w, const Col *c, int row) {
    void *at = c->store >= V_LIST ? *(void **)(void *)((char *)c->c.data + (size_t)row * WIDTH[c->store]) : NULL;
    if (c->store >= V_NUMS) drop_list(w, at); else free(at);
}
/* Clears up after everyone who has left. Those who stay keep their order. */
static void sweep(World *w) {
    VWorld *v = &w->v;
    for (int k = 0; k < v->kind_count; k++) {
        VKind *seen = &v->kinds[k];
        Kind *kind = &w->kinds[k];
        if (seen->rows == seen->alive) continue;
        int to = 0;
        for (int row = 0; row < seen->rows; row++) {
            int at = seen->place[row];
            VPlace *p = &v->places[at];
            if (p->kind == V_LEFT) {
                for (int i = 0; i < kind->count; i++) drop_cell(w, kind->cols[i], row);
                free(p->name);
                p->name = NULL;
                p->kind = V_FREE;
                if (w->first_free > at) w->first_free = at;
                continue;
            }
            if (to != row) {
                for (int i = 0; i < kind->count; i++) {
                    Col *c = kind->cols[i];
                    size_t wide = WIDTH[c->store];
                    memcpy((char *)c->c.data + (size_t)to * wide, (char *)c->c.data + (size_t)row * wide, wide);
                    if (c->c.own) c->c.own[to] = c->c.own[row];
                }
                seen->place[to] = at;
                p->row = to;
            }
            to++;
        }
        seen->rows = to;
    }
}
V_EXPORT VLink vr_spawn(World *w, const char *kind, const char *name, uint64_t host_id) {
    int k = find_kind(w, kind);
    if (k < 0 || !w->kinds[k].live || w->objects >= w->max_objects) return 0;
    size_t n = strlen(name) + 1;
    char *own = get(n);
    memcpy(own, name, n);
    return new_object(w, k, own, host_id);
}
V_EXPORT int vr_despawn(World *w, VLink who) {
    if (!v_exists(&w->v, who)) return 0;
    leave(w, who, 0);
    sweep(w);
    return 1;
}

/* --- lists ---------------------------------------------------------------------------------------------------- */
static size_t item_size(int what) { return what == V_NUMS ? sizeof(float) : what == V_VECS ? sizeof(VVec) : sizeof(VLink); }
#define LINK(l, i) (((const VLink *)(l)->at)[i])
static int same_item(const void *a, const void *b, int what) {
    if (what == V_LINKS) return *(const VLink *)a == *(const VLink *)b;
    const float *x = a, *y = b;
    for (size_t i = 0; i < item_size(what) / sizeof(float); i++) if (!(x[i] == y[i])) return 0;
    return 1;
}
/* These take longer the longer the list is, so they count as more than nothing. Links have to be tidy before. */
static void spend(VWorld *v, const VItems *l) { v->budget -= l->count >> 3; }
static size_t wide(int store) { return store == V_VECS ? sizeof(VVec) : WIDTH[store]; }
static char *array_of(const VItems *l, const VFieldInfo *f) { return (char *)l->at + (size_t)l->room * f->offset; }
/* Other memory for a list, with the first `count` items that were in it. Links to those who are gone are left behind.
 * This does not count as work, because another world with the same state can do without it. It comes at most once in a
 * step for each list, or after the list has got twice as long. */
static void move_list(World *w, VItems *l, const VRows *r, int room, int count) {
    VItems new = { list_memory(w, (size_t)room * r->size), count, room };
    const size_t fits = V_BLOCK(&new)->bytes / r->size;
    new.room = fits > (size_t)V_MOST_ITEMS ? (int)V_MOST_ITEMS : (int)fits;
    if (r->fields->store == V_LINKS) {
        new.count = 0;
        for (int i = 0; i < count; i++) if (v_exists(&w->v, LINK(l, i))) ((VLink *)new.at)[new.count++] = LINK(l, i);
    } else for (int i = 0; count && i < r->count; i++)
        memcpy(array_of(&new, &r->fields[i]), array_of(l, &r->fields[i]), (size_t)count * wide(r->fields[i].store));
    other_memory(w, l, new);
}
/* Whoever is gone is not in a list any more, even while the link is still kept there. This makes it true for the memory
 * as well, once after somebody has left. So nobody has to go past the same dead links again and again. */
static void tidy(VWorld *v, VItems *l) {
    int here = 0;
    for (int i = 0; i < l->count; i++) here += v_exists(v, LINK(l, i));
    if (here < l->count) move_list((World *)v, l, &V_ROWS_OF_LINKS, l->room, l->count);
    V_BLOCK(l)->all_here = v->departures;
}
/* The list as it is now, for a loop. What happens in the loop does not change what it goes through. */
static void *copy(VWorld *v, const VItems *l, size_t item) {
    if (!l->count) return NULL;
    World *w = (World *)v;
    void *to = list_memory(w, (size_t)l->count * item);
    memcpy(to, l->at, (size_t)l->count * item);
    spend(v, l);
    later(w, to, to);
    w->later[w->later_count - 1].is_list = 1;
    return to;
}
static int find_item(const VItems *l, const void *item, int what) {
    for (int i = 0; i < l->count; i++)
        if (same_item((char *)l->at + (size_t)i * item_size(what), item, what)) return i;
    return -1;
}
static void remove_item(VWorld *v, VItems *l, const void *item, int what) {
    if (what == V_LINKS) v_tidy(v, l);
    spend(v, l);
    const int i = find_item(l, item, what);
    if (i < 0) return;
    if (v_is_old(v, l)) move_list((World *)v, l, what == V_NUMS ? &V_ROWS_OF_NUMBERS : what == V_VECS ? &V_ROWS_OF_VECTORS : &V_ROWS_OF_LINKS, l->room, l->count);
    const size_t size = item_size(what);
    char *at = (char *)l->at + (size_t)i * size;
    memmove(at, at + size, (size_t)(l->count - i - 1) * size);
    l->count--;
}
/* A list that was full once will be again, so it keeps its room. */
static void empty(VWorld *v, VItems *l) {
    if (!l->at) return;
    if (v_is_old(v, l)) other_memory((World *)v, l, (VItems){ list_memory((World *)v, V_BLOCK(l)->bytes), 0, l->room });
    l->count = 0;
}
static int has(VWorld *v, VItems *l, const void *item, int what) {
    if (what == V_LINKS) v_tidy(v, l);
    spend(v, l);
    return find_item(l, item, what) >= 0;
}
static float length(VWorld *v, VItems *l) {
    v_tidy(v, l);
    spend(v, l);
    return (float)l->count;
}

/* --- parts in lists ------------------------------------------------------------------------------------------------ */
static V_NEVER_BACK void no_item(VWorld *v, int line, int64_t at, int count) {
    World *w = (World *)v;
    if (at < 0) fault(v, line, V_NO_NUMBER);
    if (count) snprintf(w->why_text, sizeof w->why_text, "There is no item %d in this list. It has %d, and the first one is 0", (int)at, count);
    else snprintf(w->why_text, sizeof w->why_text, "There is no item %d in this list. It is empty", (int)at);
    fault(v, line, w->why_text);
}
/* Outside a tick, a host may treat a subnormal number as zero, or trap on comparing a signalling NaN.
 * Read the representation when copying defaults and when recording a world. */
static uint32_t number_bits(float f) {
    uint32_t bits;
    memcpy(&bits, &f, sizeof bits);
    return bits;
}
/* What these items begin with. */
static void begin_with(const VItems *l, const VFieldInfo *f, int from, int to) {
    char *at = array_of(l, f);
    /* LLVM 19 can turn the bit test back into a float comparison. With the host's settings that can
     * raise the denormal flag or turn a tiny default into zero. Materialize the magnitude once per field. */
    volatile uint32_t magnitude = number_bits(f->first) & 0x7fffffffU;
    int nonzero = magnitude != 0;
    if (f->store == V_NUM && nonzero) for (int i = from; i < to; i++) ((float *)(void *)at)[i] = f->first;
    else if (f->store == V_BOOL) memset(at + from, nonzero, (size_t)(to - from));
    else memset(at + (size_t)from * wide(f->store), 0, (size_t)(to - from) * wide(f->store));
}
static int one_more(VWorld *v, VItems *l, const VRows *r, int line) {
    World *w = (World *)v;
    if (l->count == l->room) {
        if (r->fields->store == V_LINKS) v_tidy(v, l);
        if (l->count == (int)V_MOST_ITEMS) fault(v, line, "A list cannot be this long");
        /* if half of them are gone, there is room enough */
        if (l->count >= l->room / 2) move_list(w, l, r, l->room > (int)V_MOST_ITEMS / 2 ? (int)V_MOST_ITEMS : l->room ? l->room * 2 : 4, l->count);
    }
    if (v_is_old(v, l)) keep_count(w, l);
    return l->count++;
}
/* The host already has a checked integer length. A round trip through float can change its exception
 * flags when the compiler converts several lanes at once. Only game code needs the numeric check. */
static void resize_to(VWorld *v, VItems *l, int count, const VRows *r) {
    World *w = (World *)v;
    const int before = l->count;
    v->budget -= count >> 3;
    if (count > l->room) {
        const int half_more = l->room / 2 < (int)V_MOST_ITEMS - l->room ? l->room + l->room / 2 : (int)V_MOST_ITEMS;
        move_list(w, l, r, count > half_more ? count : half_more, before);
    } else if (l->at && v_is_old(v, l)) {
        /* what is behind the end can be written over later in this step */
        if (count < before) move_list(w, l, r, l->room, count); else keep_count(w, l);
    }
    l->count = count;
    for (int i = 0; i < r->count && count > before; i++) begin_with(l, &r->fields[i], before, count);
}
static void resize(VWorld *v, VItems *l, float want, const VRows *r, int line) {
    if (!(want >= 0 && want <= V_MOST_ITEMS) || (float)(int32_t)want != want) fault(v, line, "A list cannot be this long");
    resize_to(v, l, (int32_t)want, r);
}

static const VRt RT = { fault, keep_more, finish_step, holds, add_effect, amount, start, stop, need, say,
                        cue, make, destroy, copy, remove_item, empty, has, length, one_more, resize, no_item, tidy, keep_lists, still_on };

/* --- time ----------------------------------------------------------------------------------------------------- */
static void clear_order(World *w) {
    int n = 0;
    for (int i = 0; i < w->order_count; i++) if (task(w, w->order[i])) w->order[n++] = w->order[i];
    w->order_count = n;
}
/* "line 9", or "line 9 of enemies.jk" if the game is in several files. */
typedef struct Where { char text[160]; } Where;
static Where where(const VGame *g, int line) {
    Where to;
    int i = g->file_count - 1;
    while (i > 0 && g->files[i].before >= line) i--;
    if (i < 0) snprintf(to.text, sizeof to.text, "line %d", line);
    else snprintf(to.text, sizeof to.text, "line %d of %s", line - g->files[i].before, g->files[i].name);
    whole_letters(to.text);
    return to;
}
static void report(World *w, const VGame *g, const char *name) {
    char text[256];
    snprintf(text, sizeof text, "%s stopped at %s: %s", name, where(g, w->fault_line).text, w->why);
    whole_letters(text);
    note(w, 1, text);
}
static void step(World *w, int careful) {
    w->v.careful = careful && w->undo;
    v_nothing_kept(&w->v);
    w->v.depth = 0;
    w->v.step++;
    w->in_step = 1;
    v_new_budget(&w->v);
}
static void finish(World *w) {
    w->in_step = 0;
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
            report(w, b->game, name);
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
        w->v.running = w->v.careful = w->in_step = 0;
        t = task(w, id);
        char why[256];
        snprintf(why, sizeof why, "an error at %s: %s", where(t->bound->game, w->fault_line).text, w->why);
        explain(w, t, 1, why);
        report(w, t->bound->game, t->info->name);
        t->phase = 2;
        return;
    }
    int how = t->info->turn(&w->v, t->bound, t);
    finish(w);
    w->v.running = 0;
    /* it can be gone, if it has destroyed its own object */
    if (how == V_DONE && (t = task(w, id))) t->phase = 2;
}
static Col *role(const World *w, int kind, int which, int i) {
    int at = w->kinds[kind].role[which];
    return at < 0 ? NULL : w->kinds[kind].cols[at + i];
}
/* Works out this tick's movement for every body that gameplay code moves. */
static void move_bodies(World *w) {
    VWorld *v = &w->v;
    float dt = v->dt;
    const VBound *b = &w->versions->b;
    w->move_count = 0;
    if (w->move_room < v->place_count) {
        w->move_room = v->place_count;
        w->moves = more(w->moves, (size_t)w->move_room * sizeof(VMove));
    }
    for (int n = 0; n < b->game->kind_count; n++) { /* in the order of the file, whatever was there before an edit */
        const int k = b->rows[n];
        if (!role(w, k, V_MOVES, 0)) continue;
        float *velocity[3], *push[3], *at[3], *gravity = role(w, k, V_GRAVITY, 0)->c.data;
        const _Bool *moves = role(w, k, V_MOVES, 0)->c.data, *ground = role(w, k, V_GROUND, 0)->c.data;
        for (int i = 0; i < 3; i++) {
            velocity[i] = role(w, k, V_VELOCITY, i)->c.data;
            push[i] = role(w, k, V_PUSH, i)->c.data;
            at[i] = role(w, k, V_PLACE, i)->c.data;
        }
        for (int row = 0; row < v->kinds[k].acting; row++) {
            if (!moves[row] || v->places[v->kinds[k].place[row]].kind < 0) continue;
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
                for (int i = 0; i < 3; i++) at[i][row] += d[i];
                w->moves[w->move_count++] = (VMove){ (VLink)(uint32_t)place << 32 | p->generation, p->host_id, d[0], d[1], d[2], 0 };
                continue;
            }
            for (int i = 0; i < 3; i++) velocity[i][row] = 0;
            gravity[row] = 0;
            char text[256];
            VLink who = (VLink)(uint32_t)place << 32 | p->generation;
            snprintf(text, sizeof text, "%.150s cannot move, because its velocity or gravity is not a number", NAME(w, who));
            note(w, 1, text);
        }
    }
}
/* --- touching ------------------------------------------------------------------------------------------------- */
static int by_link(const void *a, const void *b) {
    const Touch *x = a, *y = b;
    if (x->a != y->a) return x->a < y->a ? -1 : 1;
    return x->b < y->b ? -1 : x->b > y->b;
}
static void run_touch(World *w, const Touch *t) {
    const VBound *b = &w->versions->b;
    const VKindInfo *info = &b->game->kinds[t->kind];
    if (setjmp(w->stop)) {
        undo_step(w);
        w->v.careful = w->in_step = 0;
        char name[128];
        snprintf(name, sizeof name, "%s.touch", info->name);
        report(w, b->game, name);
        return;
    }
    step(w, info->touches[t->which].fails);
    info->touches[t->which].run(&w->v, b, v_row(&w->v, t->a), t->b);
    finish(w);
}
/* A body is a ball, and its radius goes from the middle to the edge. Two of them touch when their middles are not further
 * apart than both radii together. All who begin to touch in this tick are found first, and then they have their turns: by who is told, kind by kind and the oldest first, and then by whom it
 * touches, in the same order. If one of the two is gone by then, there is nobody left to touch. */
static void touch(World *w) {
    VWorld *v = &w->v;
    const VBound *b = &w->versions->b;
    Touch *last = w->touching;
    int n = w->touch_count, room = w->touch_room;
    w->touching = w->before, w->touch_room = w->before_room;
    w->before = last, w->before_count = n, w->before_room = room;
    w->touch_count = 0;
    if (n) qsort(w->before, (size_t)n, sizeof(Touch), by_link);
    for (int k = 0; k < b->game->kind_count; k++) {
        const VKindInfo *info = &b->game->kinds[k];
        const int mine = b->rows[k];
        if (!info->touch_count) continue;
        for (int row = 0; row < v->kinds[mine].acting; row++) {
            const int place = v->kinds[mine].place[row];
            const float radius = NUM(role(w, mine, V_RADIUS, 0), row);
            if (v->places[place].kind < 0 || !(radius > 0)) continue;
            const float x = NUM(role(w, mine, V_PLACE, 0), row), y = NUM(role(w, mine, V_PLACE, 1), row), z = NUM(role(w, mine, V_PLACE, 2), row);
            for (int t = 0; t < info->touch_count; t++) for (const int *o = info->touches[t].kinds; *o >= 0; o++) {
                const int other = b->rows[*o];
                if (!role(w, other, V_RADIUS, 0)) continue;
                const float *radii = role(w, other, V_RADIUS, 0)->c.data, *xs = role(w, other, V_PLACE, 0)->c.data;
                const float *ys = role(w, other, V_PLACE, 1)->c.data, *zs = role(w, other, V_PLACE, 2)->c.data;
                for (int i = 0; i < v->kinds[other].acting; i++) {
                    const float dx = xs[i] - x, dy = ys[i] - y, dz = zs[i] - z, far = radii[i] + radius;
                    if (!(dx * dx + dy * dy + dz * dz <= far * far) || !(radii[i] > 0) || (other == mine && i == row)) continue;
                    const int at = v->kinds[other].place[i];
                    if (v->places[at].kind < 0) continue;
                    ROOM(w->touching, w->touch_count, w->touch_room);
                    w->touching[w->touch_count++] = (Touch){ (VLink)(uint32_t)place << 32 | v->places[place].generation,
                                                             (VLink)(uint32_t)at << 32 | v->places[at].generation, k, t };
                }
            }
        }
    }
    for (int i = 0; i < w->touch_count; i++) {
        const Touch *t = &w->touching[i];
        if (w->before_count && bsearch(t, w->before, (size_t)w->before_count, sizeof(Touch), by_link)) continue;
        if (v_exists(v, t->a) && v_exists(v, t->b)) run_touch(w, t);
    }
}
static void own_events(World *w);
static void let_go(World *w);
static int tick(World *w, const VInput *in, size_t count) {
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
    w->move_count = w->event_count = w->sure_events = 0;
    v->tick++;
    v->left = V_TICK_BUDGET;
    v->budget = v->given = 0;
    for (int k = 0; k < v->kind_count; k++) v->kinds[k].acting = v->kinds[k].rows;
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
    move_bodies(w);
    touch(w);
    sweep(w);
    clear_order(w);
    if (w->spare_count) drop_spare(w, v->tick - 2 * v->hz);
    if (w->versions->next) own_events(w), let_go(w);
    return 1;
}

/* The engine can round down, turn small numbers into zero or stop on a division by zero.
 * Keep its settings and flags on this thread, outside everything that a fault can jump over. */
#if defined(__x86_64__) && (defined(__GNUC__) || defined(__clang__)) && !defined(V_PORTABLE_FENV)
typedef struct {
    uint16_t control, status;
    uint32_t mxcsr;
    unsigned char x87[28]; /* 28-byte FNSTENV image, only needed for existing x87 exceptions */
} HostFP;

/* MXCSR holds both SSE controls and flags. For x87 we can cheaply save just its controls if the
 * low byte of the status word is clear. The flags can be cleared together but not restored one by one.
 * Use the non-waiting stores before installing nearest rounding, masked traps and gradual underflow. */
static int game_settings(HostFP *host) {
    static const uint16_t x87 = 0x037f;
    static const uint32_t sse = 0x1f80;
    __asm__ volatile("fnstcw %0\n\tfnstsw %1\n\tstmxcsr %2"
                     : "=m"(host->control), "=m"(host->status), "=m"(host->mxcsr) :: "memory");
    if (host->status & 0xff)
        __asm__ volatile("fnstenv %0\n\tfnclex" : "=m"(host->x87) :: "memory");
    __asm__ volatile("fldcw %0\n\tldmxcsr %1" :: "m"(x87), "m"(sse) : "memory");
    return 1;
}
static int host_settings(const HostFP *host) {
    if (host->status & 0xff) {
        __asm__ volatile("fldenv %0\n\tldmxcsr %1" :: "m"(host->x87), "m"(host->mxcsr) : "memory");
    } else {
        /* Clear any x87 exception raised in this tick before putting the host's masks back. */
        uint16_t status;
        __asm__ volatile("fnstsw %0" : "=m"(status) :: "memory");
        if (status & 0xff) __asm__ volatile("fnclex" ::: "memory");
        __asm__ volatile("fldcw %0\n\tldmxcsr %1" :: "m"(host->control), "m"(host->mxcsr) : "memory");
    }
    return 1;
}
#else
typedef fenv_t HostFP;
static int game_settings(HostFP *host) {
    if (fegetenv(host)) return 0;
    if (!fesetenv(FE_DFL_ENV)) return 1;
    fesetenv(host);
    return 0;
}
static int host_settings(const HostFP *host) { return !fesetenv(host); }
#endif
V_EXPORT int vr_tick_noting(World *w, const VInput *in, size_t count, int *notes) {
    HostFP host;
    if (!game_settings(&host)) {
        note(w, 1, "Cannot prepare the floating-point environment for a tick");
        return 0;
    }
    int done = tick(w, in, count);
    /* The GCC tests compare single and grouped updates. Only they ask for these flags. */
    if (notes) *notes = fetestexcept(FE_INVALID | FE_DIVBYZERO | FE_OVERFLOW);
    /* If the system refuses the saved settings, the host must hear of it. A finished tick must not be retried. */
    if (!host_settings(&host)) note(w, 1, "Cannot restore the host's floating-point settings after a tick");
    return done;
}
V_EXPORT int vr_tick(World *w, const VInput *in, size_t count) {
    return vr_tick_noting(w, in, count, NULL);
}

/* --- live edits ----------------------------------------------------------------------------------------------- */
static int64_t text_id(World *w, const char *text) {
    int at = w->text_count;
    for (int i = w->text_count - 1; i >= 0; i--) {
        if (!w->texts[i]) at = i;
        else if (!strcmp(w->texts[i], text)) return i;
    }
    if (at == w->text_count) w->texts = more(w->texts, (size_t)++w->text_count * sizeof(char *));
    size_t n = strlen(text) + 1;
    memcpy(w->texts[at] = get(n), text, n);
    return at;
}
/* What the world outside has not asked for yet must not lead into code or names that go away. */
static void own_events(World *w) {
    for (int i = 0; i < w->event_count; i++) {
        const int64_t t = text_id(w, w->events[i].text); /* this can move the list of texts */
        w->events[i].text = w->texts[t];
    }
}
static int runs(const World *w, const VBound *b) {
    for (int i = 0; i < w->order_count; i++) {
        const VTask *t = task(w, w->order[i]);
        if (t && t->bound == b) return 1;
    }
    return 0;
}
static void free_version(Version *o) {
    for (int i = 0; i < o->b.game->kind_count; i++) free((void *)o->b.at[i]);
    free((void *)o->b.at), free((void *)o->b.kind_of), free((void *)o->b.rows), free((void *)o->b.texts), free(o);
}
/* An older version of the code stays for as long as a task runs in it. After that it goes, and so do the texts that only
 * it knew. Without this, every save would leave something behind. Events have to be owned before. */
static void let_go(World *w) {
    for (Version **at = &w->versions->next; *at;) {
        Version *o = *at;
        if (runs(w, &o->b)) { at = &o->next; continue; }
        *at = o->next;
        free_version(o);
    }
    char *used = get((size_t)w->text_count);
    for (int i = 0; i < w->event_count; i++) used[text_id(w, w->events[i].text)] = 1;
    for (const Version *o = w->versions; o; o = o->next) for (int i = 0; i < o->b.game->text_count; i++) used[o->b.texts[i]] = 1;
    int spare = 0;
    for (int i = 0; i < w->text_count; i++) spare += w->texts[i] && !used[i];
    /* only effects can still need one of these, and most edits do not leave any */
    for (int k = 0; spare && k < w->v.kind_count; k++) for (int i = 0; i < w->kinds[k].count; i++) {
        const Col *c = w->kinds[k].cols[i];
        for (int row = 0; c->store == V_LIST && row < w->v.kinds[k].rows; row++) {
            const VList *l = &((const VList *)c->c.data)[row];
            for (int64_t e = 0; e < l->count; e++) if (l->at[e].name >= 0) used[l->at[e].name] = 1;
        }
    }
    for (int i = 0; i < w->text_count; i++) if (!used[i]) free(w->texts[i]), w->texts[i] = NULL;
    free(used);
}
/* Where a kind can go that is new in this version: where one was that no code knows any more, or at the end. */
static int place_for_kind(World *w) {
    VWorld *v = &w->v;
    for (int k = 0; k < v->kind_count; k++) {
        int known = w->kinds[k].live || v->kinds[k].rows;
        for (const Version *o = w->versions; o && !known; o = o->next)
            for (int i = 0; i < o->b.game->kind_count; i++) known |= o->b.rows[i] == k;
        if (!known) return k;
    }
    w->kinds = more(w->kinds, (size_t)(v->kind_count + 1) * sizeof(Kind));
    v->kinds = more(v->kinds, (size_t)(v->kind_count + 1) * sizeof(VKind));
    memset(&w->kinds[v->kind_count], 0, sizeof(Kind));
    memset(&v->kinds[v->kind_count], 0, sizeof(VKind));
    return v->kind_count++;
}
/* The first task that can still touch this column, or, without one, anything of this kind. */
static VTask *who_uses(const World *w, int kind, const Col *c) {
    for (int i = 0; i < w->order_count; i++) {
        VTask *t = task(w, w->order[i]);
        for (int u = 0; t && u < t->info->use_count; u++) {
            const int *use = &t->info->uses[u * 2];
            if (t->bound->rows[use[0]] != kind) continue;
            if (!c || (use[1] >= 0 && (const Col *)t->bound->at[use[0]][use[1]] == c)) return t;
        }
    }
    return NULL;
}
static int refuse(World *w, VRefusal *why, const char *kind, const char *field, const VTask *t, int line) {
    why->line = line;
    snprintf(why->field, sizeof why->field, "%s%s%s", kind, field ? "." : "", field ? field : "");
    if (t) {
        COPY(why->task, t->info->name);
        COPY(why->owner, NAME(w, t->owner));
        size_t n = strlen(why->message);
        snprintf(why->message + n, sizeof why->message - n, " is still used by \"%s\", which is running on %s%s", why->task, why->owner,
                 field ? ". Save again when it finishes" : "");
    }
    return 0;
}
static char *own_text(const char *from) { size_t n = strlen(from) + 1; return memcpy(get(n), from, n); }
static void free_rows(const VRows *r) {
    for (int i = 0; i < r->count; i++) free((void *)r->fields[i].name), free((void *)r->fields[i].shown);
    free((void *)r->fields);
}
static VRows own_rows(const VRows *from) {
    VFieldInfo *fields = get((size_t)from->count * sizeof *fields);
    for (int i = 0; i < from->count; i++) {
        fields[i] = from->fields[i];
        fields[i].name = own_text(from->fields[i].name), fields[i].shown = own_text(from->fields[i].shown);
    }
    return (VRows){ from->count, from->size, fields };
}
static const VFieldInfo *field_info(const VRows *r, const char *name) {
    for (int i = 0; i < r->count; i++) if (!strcmp(r->fields[i].name, name)) return &r->fields[i];
    return NULL;
}
static int same_rows(const VRows *a, const VRows *b) {
    int same = a->count == b->count;
    for (int i = 0; same && i < a->count; i++) same = !strcmp(a->fields[i].name, b->fields[i].name) && a->fields[i].store == b->fields[i].store;
    return same;
}
/* An edit has changed what a part in a list holds. Fields that are still there keep their values, and new ones begin. */
static void change_rows(World *w, Col *c, const VRows *new, int lists) {
    if (same_rows(&c->rows, new)) lists = 0;
    /* what each field was before is the same for all lists, and looking for a name takes longer than copying a few items */
    const VFieldInfo **was = get((size_t)new->count * sizeof *was);
    for (int i = 0; i < new->count; i++) {
        const VFieldInfo *old = field_info(&c->rows, new->fields[i].name);
        was[i] = old && old->store == new->fields[i].store ? old : NULL;
    }
    for (int row = 0; row < lists; row++) {
        VItems *l = &((VItems *)c->c.data)[row], to = { NULL, l->count, l->count };
        if (!l->at) continue;
        to.at = list_memory(w, (size_t)to.room * new->size);
        for (int i = 0; i < new->count; i++) {
            const VFieldInfo *f = &new->fields[i];
            if (was[i]) memcpy(array_of(&to, f), array_of(l, was[i]), (size_t)l->count * wide(f->store));
            else begin_with(&to, f, 0, l->count);
        }
        drop_list(w, l->at);
        *l = to;
    }
    free(was);
    free_rows(&c->rows);
    c->rows = own_rows(new);
}
static Col *new_col(const VColumnInfo *x, int room) {
    Col *c = get(sizeof *c);
    COPY(c->name, x->name);
    COPY(c->shown, x->shown);
    c->store = x->store;
    c->role = x->role;
    c->tuning = x->tuning;
    c->c.data = get((size_t)room * WIDTH[c->store]);
    if (c->tuning) c->c.own = get((size_t)room);
    if (x->rows) c->rows = own_rows(x->rows);
    return c;
}
static void drop_col(World *w, const Col *c, int rows) {
    for (int i = 0; i < rows; i++) drop_cell(w, c, i);
    free(c->c.data);
    free(c->c.own);
    free_rows(&c->rows);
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
    if (g->abi != JUKE_RT_ABI) {
        COPY(why->message, "This was compiled for another version of Juke");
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
            for (int f = 0; f < c->rows.count; f++) {
                const VFieldInfo *was = &c->rows.fields[f], *is = field_info(n->rows, was->name);
                if (!is || !strcmp(is->shown, was->shown)) continue;
                snprintf(why->message, sizeof why->message, "%s.%s: %s changed from %s to %s, which needs a migration", old->name, c->name, was->name, was->shown, is->shown);
                return refuse(w, why, old->name, c->name, NULL, n->line);
            }
            VTask *t = c->rows.count && !same_rows(&c->rows, n->rows) ? who_uses(w, k, c) : NULL;
            if (t) {
                snprintf(why->message, sizeof why->message, "%s.%s", old->name, c->name);
                return refuse(w, why, old->name, c->name, t, n->line);
            }
            if (n->tuning != c->tuning) {
                snprintf(why->message, sizeof why->message, "%s.%s cannot switch between tuning and state while the game runs", old->name, c->name);
                return refuse(w, why, old->name, c->name, NULL, n->line);
            }
        }
    }
    memset(why, 0, sizeof *why);
    own_events(w);
    /* Whoever was here before keeps its place, or gets it back. Only then do new kinds look for one, because they take the
     * places that nobody claims. */
    for (int i = 0; i < g->kind_count; i++) {
        const int k = find_kind(w, g->kinds[i].name);
        if (k < 0 || w->kinds[k].live) continue;
        w->kinds[k].live = 1;
        w->kinds[k].made = 0;
    }
    for (int i = 0; i < g->kind_count; i++) {
        if (find_kind(w, g->kinds[i].name) >= 0) continue;
        const int k = place_for_kind(w); /* this can move them all */
        Kind *kind = &w->kinds[k];
        COPY(kind->name, g->kinds[i].name);
        kind->made = 0;
        kind->live = 1;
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
            /* older versions still point to it, but no code that can still run looks there */
            drop_col(w, old->cols[i], v->kinds[k].rows);
            free(old->cols[i]);
        }
        for (int r = 0; r < V_ROLES; r++) old->role[r] = -1;
        for (int i = 0; i < n; i++) {
            const VColumnInfo *x = &info->columns[i];
            int is_new = !cols[i];
            if (is_new) cols[i] = new_col(x, old->room);
            Col *c = cols[i];
            if (x->rows && !is_new) change_rows(w, c, x->rows, v->kinds[k].rows);
            c->first = x->first;
            c->tick = x->tick;
            if (old->role[x->role] < 0) old->role[x->role] = i;
            /* state that was there before stays as it is, so nobody has to look at it */
            if (is_new) for (int row = 0; row < v->kinds[k].rows; row++) set_first(c, row);
            else if (c->tuning) for (int row = 0; row < v->kinds[k].rows; row++) if (!c->c.own[row]) set_first(c, row);
        }
        VColumn **seen = get((size_t)n * sizeof *seen);
        for (int i = 0; i < n; i++) seen[i] = &cols[i]->c;
        free(old->cols);
        old->cols = cols;
        old->count = n;
        if (info) at[info - g->kinds] = seen, rows[info - g->kinds] = k; else free(seen);
    }
    int64_t *texts = get((size_t)g->text_count * sizeof *texts);
    /* nearly all of them were there before, in the same order, so after one of them the next is usually next here as well */
    for (int64_t i = 0, t = 0; i < g->text_count; i++, t++) {
        if (t >= w->text_count || !w->texts[t] || strcmp(w->texts[t], g->texts[i])) t = text_id(w, g->texts[i]);
        texts[i] = t;
    }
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
    let_go(w);
    return 1;
}
/* Between that code and the newest, only comments or spaces have changed, or what stands in which line. Then the tasks that run
 * in it go on in the newest, and messages about them name the lines as they are now. The same program is compiled in the same
 * way, so a task waits at the same point, and finds everything that it remembers in the same place. */
V_EXPORT void vr_move_over(World *w, const VGame *from) {
    const VBound *to = &w->versions->b;
    int moved = 0;
    for (int i = 0; i < w->order_count; i++) {
        VTask *t = task(w, w->order[i]);
        if (!t || t->bound->game != from) continue;
        moved = 1;
        t->info = &to->game->tasks[t->info - from->tasks];
        t->bound = to;
        /* of all that it remembers, only a text leads into the code */
        for (int l = 0; l < t->info->local_count; l++) {
            const char **at = (const char **)(void *)((char *)t->locals + t->info->locals[l].offset);
            if (t->info->locals[l].type != V_L_TEXT || !*at) continue;
            for (int k = 0; k < to->game->text_count; k++) if (!strcmp(*at, to->game->texts[k])) { *at = to->game->texts[k]; break; }
        }
    }
    if (moved) let_go(w);
}
/* Whether this code is still needed: it is the newest, or a task runs in it. */
V_EXPORT int vr_needs(const World *w, const VGame *g) {
    for (const Version *o = w->versions; o; o = o->next) if (o->b.game == g) return 1;
    return 0;
}
/* How much is kept of all code that this world has had: versions, kinds and texts. */
V_EXPORT void vr_kept(const World *w, int out[3]) {
    out[0] = out[2] = 0;
    for (const Version *o = w->versions; o; o = o->next) out[0]++;
    out[1] = w->v.kind_count;
    for (int i = 0; i < w->text_count; i++) out[2] += w->texts[i] != NULL;
}

/* --- everything else ------------------------------------------------------------------------------------------ */
V_EXPORT World *vr_new(int hz, int max_tasks, int max_objects, int undo) {
    /* Even the length of a tick has to be rounded here. Keep both ends of the calculation inside. */
    HostFP host;
    if (!game_settings(&host)) return NULL;
    volatile int rate = hz;
    volatile float dt = (float)(1.0 / (double)rate);
    if (!host_settings(&host)) return NULL;
    World *w = get(sizeof *w);
    w->v.rt = &RT;
    w->v.hz = hz;
    w->v.dt = dt;
    w->max_tasks = max_tasks;
    w->max_objects = max_objects;
    w->undo = undo;
    w->v.tasks = get((size_t)(max_tasks + 1) * sizeof(VTask));
    w->free_slots = get((size_t)(max_tasks + 1) * sizeof(int32_t));
    for (int i = 0; i <= max_tasks; i++) w->free_slots[w->free_count++] = max_tasks - i;
    return w;
}
V_EXPORT void vr_free(World *w) {
    VWorld *v = &w->v;
    for (int k = 0; k < v->kind_count; k++) {
        for (int i = 0; i < w->kinds[k].count; i++) drop_col(w, w->kinds[k].cols[i], v->kinds[k].rows), free(w->kinds[k].cols[i]);
        free(w->kinds[k].cols);
        free(v->kinds[k].place);
    }
    drop_spare(w, INT64_MAX);
    for (int i = 0; i <= w->max_tasks; i++) free(v->tasks[i].locals);
    for (int i = 0; i < v->place_count; i++) free(v->places[i].name);
    for (int i = 0; i < w->text_count; i++) free(w->texts[i]);
    for (Version *o = w->versions, *next; o; o = next) {
        next = o->next;
        free_version(o);
    }
    free(w->kinds), free(v->kinds), free(v->tasks), free(v->places), free(v->log), free(w->free_slots), free(w->order), free(w->texts);
    free(w->messages.at), free(w->endings.at), free(w->new_endings.at), free(w->faults), free(w->moves), free(w->later), free(w->whole), free(v->items), free(w->doomed), free(w->made), free(w->events), free(w->touching), free(w->before), free(w);
}
V_EXPORT const VMove *vr_moves(const World *w, size_t *count) { *count = (size_t)w->move_count; return w->moves; }
/* What the world outside has to know about the last tick: who was made, who is gone, and cues. */
V_EXPORT const VEvent *vr_events(const World *w, size_t *count) { *count = (size_t)w->sure_events; return w->events; }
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
/* For `sprites.place.x`: the list `sprites`, its column, and the field `place.x`. */
static VItems *field_of(const World *w, VLink who, const char *name, Col **c, const VFieldInfo **f) {
    char list[96];
    int row;
    COPY(list, name);
    for (char *dot; (dot = strrchr(list, '.'));) {
        *dot = 0;
        if (!(*c = col_of(w, who, list, &row)) || (*c)->store != V_PARTS) continue;
        *f = field_info(&(*c)->rows, name + (dot - list) + 1);
        return *f ? &((VItems *)(*c)->c.data)[row] : NULL;
    }
    return NULL;
}
/* The same for a list, or for one field of a list of parts. Links in it can lead to someone who is gone. */
V_EXPORT const void *vr_list(const World *w, VLink who, const char *name, int *store, size_t *count) {
    int row;
    Col *c = col_of(w, who, name, &row);
    *count = 0;
    *store = -1;
    if (c && c->store >= V_NUMS) {
        const VItems *l = &((const VItems *)c->c.data)[row];
        *store = c->store;
        *count = (size_t)l->count;
        return l->at;
    }
    const VFieldInfo *f;
    const VItems *l = field_of(w, who, name, &c, &f);
    if (!l) return NULL;
    *store = f->store;
    *count = (size_t)l->count;
    return array_of(l, f);
}
/* Gives a list of numbers, or a field of a list of parts, these values. The list is as long as that from then on. */
V_EXPORT int vr_set_list(World *w, VLink who, const char *name, const float *from, size_t count) {
    int row;
    Col *c = col_of(w, who, name, &row);
    const VFieldInfo *f = &v_a_number;
    VItems *l = c && c->store == V_NUMS ? &((VItems *)c->c.data)[row] : NULL;
    if (!l) l = field_of(w, who, name, &c, &f);
    if (!l || f->store != V_NUM || count > (size_t)V_MOST_ITEMS) return 0;
    w->v.budget = 0; /* nobody counts what the world outside does */
    resize_to(&w->v, l, (int)count, c->store == V_NUMS ? &V_ROWS_OF_NUMBERS : &c->rows);
    if (count) memcpy(array_of(l, f), from, count * sizeof(float));
    return 1;
}
/* Everyone of a kind, the oldest first. Gives back how many there are, and writes as many as there is room for. */
V_EXPORT size_t vr_all(const World *w, const char *kind, VLink *to, size_t room) {
    int k = find_kind(w, kind);
    if (k < 0) return 0;
    const VKind *seen = &w->v.kinds[k];
    for (int i = 0; i < seen->rows && (size_t)i < room; i++)
        to[i] = (VLink)(uint32_t)seen->place[i] << 32 | w->v.places[seen->place[i]].generation;
    return (size_t)seen->rows;
}
/* One number of everyone of a kind, in the same order. NULL if there is no such number. */
V_EXPORT const float *vr_numbers(const World *w, const char *kind, const char *name, size_t *count) {
    int k = find_kind(w, kind);
    Col *c = k < 0 ? NULL : find_col(&w->kinds[k], name);
    if (!c || c->store != V_NUM) return NULL;
    static const float none;
    *count = (size_t)w->v.kinds[k].rows;
    return c->c.data ? c->c.data : &none;
}
/* Where everyone of a kind is, in the same order, whatever the body is called there. 0 if this kind has no body. */
V_EXPORT int vr_places(const World *w, const char *kind, const float *out[3], size_t *count) {
    int k = find_kind(w, kind);
    if (k < 0 || !role(w, k, V_PLACE, 0)) return 0;
    static const float none;
    *count = (size_t)w->v.kinds[k].rows;
    for (int i = 0; i < 3; i++) out[i] = role(w, k, V_PLACE, i)->c.data ? role(w, k, V_PLACE, i)->c.data : &none;
    return 1;
}
/* Their radii, in the same order: from the middle to the edge. NULL if this kind has no body. */
V_EXPORT const float *vr_radii(const World *w, const char *kind, size_t *count) {
    int k = find_kind(w, kind);
    if (k < 0 || !role(w, k, V_RADIUS, 0)) return NULL;
    static const float none;
    *count = (size_t)w->v.kinds[k].rows;
    return role(w, k, V_RADIUS, 0)->c.data ? role(w, k, V_RADIUS, 0)->c.data : &none;
}
/* What the world outside calls somebody. NULL if that one is gone. */
V_EXPORT uint64_t *vr_host_id(World *w, VLink who) { return v_exists(&w->v, who) ? &w->v.places[who >> 32].host_id : NULL; }
V_EXPORT int vr_get_tuning(const World *w, VLink who, const char *name, float *value, int *is_own) {
    int row;
    Col *c = col_of(w, who, name, &row);
    if (!c || !c->tuning) return 0;
    *value = NUM(c, row);
    *is_own = c->c.own[row];
    return 1;
}
V_EXPORT int vr_set_tuning(World *w, VLink who, const char *name, const float *value) {
    int row;
    Col *c = col_of(w, who, name, &row);
    if (!c || !c->tuning) return 0;
    c->c.own[row] = value != NULL;
    NUM(c, row) = value ? *value : c->first;
    return 1;
}
/* --- the state in one number ---------------------------------------------------------------------------------- */
/* Two worlds with the same hash go on in the same way, given the same inputs and edits. So everything that can make a
 * difference later is in here: besides the values, which of them are an object's own, which code is running, what every
 * waiting task is in the middle of, and the limits that a later step can run into. Left out is what makes no difference: where something is kept in memory,
 * effects that are over, this tick's input, messages, and what the world outside calls somebody. */
static uint64_t mix(uint64_t h, const void *at, size_t n) {
    for (size_t i = 0; i < n; i++) h = (h ^ ((const unsigned char *)at)[i]) * 0x100000001b3u;
    return h;
}
static uint64_t mix_whole(uint64_t h, int64_t n) { return mix(h, &n, 8); }
static uint64_t mix_text(uint64_t h, const char *text) { return mix(h, text, strlen(text) + 1); }
static uint64_t mix_float(uint64_t h, float f) {
    uint32_t bits = number_bits(f);
    if ((bits & 0x7fffffffU) > 0x7f800000U) bits = 0x7fc00000; /* all NaNs mean the same */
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
static uint64_t mix_items(uint64_t h, const World *w, const VItems *l, int what) {
    for (int i = 0; i < l->count; i++) {
        if (what == V_LINKS && !v_exists(&w->v, LINK(l, i))) continue;
        const float *at = (const float *)((const char *)l->at + (size_t)i * item_size(what));
        if (what == V_LINKS) h = mix_link(h, w, LINK(l, i));
        else for (size_t j = 0; j < item_size(what) / sizeof(float); j++) h = mix_float(h, at[j]);
    }
    return mix_whole(h, -1);
}
static uint64_t mix_rows(uint64_t h, const World *w, const VItems *l, const VRows *r) {
    for (int i = 0; i < r->count; i++) {
        const VFieldInfo *f = &r->fields[i];
        const char *at = array_of(l, f);
        for (int j = 0; j < l->count; j++)
            h = f->store == V_NUM ? mix_float(h, ((const float *)(const void *)at)[j]) : f->store == V_BOOL ? mix_whole(h, at[j] != 0) : mix_link(h, w, ((const VLink *)(const void *)at)[j]);
    }
    return mix_whole(h, l->count);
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
    h = mix_whole(mix_whole(mix_whole(mix_whole(h, v->hz), w->max_tasks), w->max_objects), w->undo);
    for (int i = 0; i < g->kind_count; i++) {
        const int at = w->versions->b.rows[i];
        const Kind *k = &w->kinds[at];
        const VKind *seen = &v->kinds[at];
        h = mix_whole(mix_text(h, k->name), seen->rows);
        for (int row = 0; row < seen->rows; row++) {
            for (int j = 0; j < k->count; j++) {
                const Col *c = k->cols[j];
                const char *data = (const char *)c->c.data + (size_t)row * WIDTH[c->store];
                if (c->role == V_DIRECTION || c->role == V_JUMP || c->role == V_DASH) continue;
                switch (c->store) {
                case V_NUM: h = mix_float(h, *(const float *)(const void *)data); break;
                case V_BOOL: h = mix_whole(h, *(const _Bool *)data); break;
                case V_LINK: h = mix_link(h, w, *(const VLink *)(const void *)data); break;
                case V_TICK: h = mix_whole(h, *(const int64_t *)(const void *)data); break;
                case V_LIST: h = mix_effects(h, w, (const void *)data); break;
                case V_PARTS: h = mix_rows(h, w, (const void *)data, &c->rows); break;
                default: h = mix_items(h, w, (const void *)data, c->store);
                }
                /* a value of its own stays when the default changes */
                if (c->c.own) h = mix_whole(h, c->c.own[row]);
            }
        }
    }
    for (int i = 0; i < w->order_count; i++) {
        const VTask *t = task(w, w->order[i]);
        if (t) h = mix_task(h, w, t);
    }
    /* who touches already is not told again */
    for (int i = 0; i < w->touch_count; i++) {
        const Touch *t = &w->touching[i];
        if (v_exists(v, t->a) && v_exists(v, t->b)) h = mix_link(mix_link(h, w, t->a), w, t->b);
    }
    return h;
}
