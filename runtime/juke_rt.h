/* What compiled Juke code and the world around it know about each other.
 *
 * The world (juke_rt.c) keeps every object, task and message. Compiled code only reads and writes through what is
 * here, so new code can take over while the game runs, and tasks that began in old code can finish in it. */
#ifndef JUKE_RT_H
#define JUKE_RT_H
#include <math.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

#define JUKE_RT_ABI 4
#define V_NEVER_BACK __attribute__((noreturn))
#ifdef _WIN32
#define V_EXPORT __declspec(dllexport)
#else
#define V_EXPORT __attribute__((visibility("default")))
#endif

typedef struct VWorld VWorld;
/* Someone in the level: the place in the upper half, and whose turn it is to have that place in the lower. */
typedef uint64_t VLink;
typedef struct VVec { float x, y, z; } VVec;
typedef struct VEffect { int64_t name; uint64_t until; float amount; int32_t is_task; } VEffect;
typedef struct VList { VEffect *at; int64_t count; } VList;
/* A list that gameplay code has: numbers, vectors, links, or parts. */
typedef struct VItems { void *at; int32_t count, room; } VItems;
/* What stands in front of the memory of every list. Memory that a step has got for a list is its own: whoever puts the
 * step back puts the old memory back, so nothing that is written into the new one has to be written down before. */
typedef struct VBlock {
    uint64_t new_in, count_kept_in, whole_in; /* steps */
    uint64_t all_here; /* for links: how many had left when it was last certain that nobody in here is one of them */
    size_t bytes;
    int64_t later; /* where the runtime has noted what becomes of it */
} VBlock;
#define V_BLOCK(l) ((VBlock *)(l)->at - 1)
/* How a list of parts keeps them: every field has an array of its own, and all of the arrays are in one piece of memory.
 * The array of a field begins at `offset` bytes for each item that there is room for. */
typedef struct VFieldInfo { const char *name, *shown; int store; float first; size_t offset; } VFieldInfo;
typedef struct VRows { int count; size_t size; const VFieldInfo *fields; } VRows;

enum { V_NUM, V_BOOL, V_LINK, V_TICK, V_LIST, V_NUMS, V_VECS, V_LINKS, V_PARTS };
enum { V_L_NUM, V_L_VEC, V_L_BOOL, V_L_TEXT, V_L_LINK, V_L_COUNT };
enum { V_OWN, V_VELOCITY, V_GRAVITY, V_GROUND, V_PUSH, V_MOVES, V_PLACE, V_RADIUS, V_DIRECTION, V_JUMP, V_DASH, V_ROLES };
enum { V_DONE, V_LATER, V_OVER };
/* How much one step may do, and how much all steps of a tick may do together: turns of loops, calls of functions that call
 * themselves, and a little for work on a whole list. It is counted and not timed, so that code stops at the same point on
 * every machine. Only what a game can see is counted. How much room a list has, who is gone from it, and effects that are
 * over may cost time, but never a turn: they are not part of the state, so they must not decide anything. */
enum { V_NEEDS = 4, V_DEPTH = 64, V_BUDGET = 1000000, V_TICK_BUDGET = 4000000 };
enum { V_MOST_SECONDS = 1000000 }; /* for a wait, a countdown and the like */

/* One value that every object of a kind has. All of them stand next to each other. */
typedef struct VColumn {
    void *data;
    uint8_t *own; /* for tuning: the objects that have a value of their own */
} VColumn;
struct VTask;
struct VBound;
typedef struct VColumnInfo { const char *name, *shown; int store, role, tuning, line; float first; int64_t tick; const VRows *rows; } VColumnInfo;
/* What an object does when it begins to touch one of these kinds. The list of kinds ends with -1. */
typedef struct VTouchInfo {
    int fails;
    const int *kinds;
    void (*run)(VWorld *, const struct VBound *, int row, VLink other);
} VTouchInfo;
typedef struct VKindInfo {
    const char *name;
    const VColumnInfo *columns;
    int column_count, touch_count, update_fails;
    void (*update)(VWorld *, const struct VBound *, int from);
    const VTouchInfo *touches;
} VKindInfo;
/* One local that a task keeps while it waits, and what it is. */
typedef struct VLocalInfo { int offset, type; } VLocalInfo;
typedef struct VTaskInfo {
    const char *name;
    int kind, size, use_count, local_count;
    int (*turn)(VWorld *, const struct VBound *, struct VTask *);
    const int *uses; /* every value that it can touch: kind and column, in pairs, or -1 for the kind as a whole */
    const VLocalInfo *locals;
} VTaskInfo;
/* One of several files. Lines go on counting from one file to the next. */
typedef struct VFile {
    const char *name;
    int before; /* how many lines there are in the files before it */
} VFile;
typedef struct VGame {
    int abi, kind_count, task_count, text_count;
    int file_count; /* 0 if there is only one, because then everybody knows which one a message means */
    uint64_t code; /* a different number for every different program */
    const VKindInfo *kinds;
    const VTaskInfo *tasks;
    const char *const *texts;
    const VFile *files;
} VGame;
/* One version of the code, tied to a world. */
typedef struct VBound {
    const VGame *game;
    VColumn *const *const *at; /* kind, then column */
    const int *kind_of;        /* the world's kinds to those of this version, or -1 */
    const int *rows;           /* the same the other way round: where to read how many there are */
    const int64_t *texts;
} VBound;
typedef struct VTask {
    uint64_t id; /* a number that only goes up, and in its last 24 bits where the task is kept */
    /* The task it replaced. What that one held goes on until this one has had its first turn. */
    uint64_t stands_in_for;
    VLink owner, needs[V_NEEDS];
    const VTaskInfo *info;
    const VBound *bound;
    void *locals;
    int64_t wake, stepped;
    int32_t state, phase, next;
} VTask;
enum { V_FREE = -1, V_LEFT = -2 };
typedef struct VPlace {
    uint32_t generation;
    int32_t kind; /* V_FREE, or V_LEFT for somebody who is gone and whose memory is not cleared up yet */
    int32_t row, first_task;
    uint64_t host_id;
    uint64_t born; /* everyone who is made gets a higher number */
    int64_t since; /* the tick */
    char *name;    /* if the world outside gave it one */
    int32_t number;
} VPlace;
/* Objects of one kind, the oldest first. Which place somebody got in memory decides nothing. */
typedef struct VKind {
    int32_t rows;
    int32_t acting; /* those who were there when the tick began. Only they have turns in it */
    int32_t alive;  /* without those who have left in this tick */
    int32_t *place;
} VKind;

/* What compiled code can ask of the world. */
typedef struct VRt {
    void (*fault)(VWorld *, int line, const char *why) V_NEVER_BACK;
    void (*keep_more)(VWorld *);
    void (*finish_step)(VWorld *);
    int (*holds)(VWorld *, uint64_t id);
    void (*add_effect)(VWorld *, VList *, VEffect);
    float (*amount)(VWorld *, VList *);
    void *(*start)(VWorld *, const VBound *, int task, VLink owner, int line);
    void (*stop)(VWorld *, const VBound *, int task, VLink owner);
    void (*need)(VWorld *, VLink, int line);
    void (*say)(VWorld *, const char *);
    void (*cue)(VWorld *, VLink, const char *);
    VLink (*make)(VWorld *, const VBound *, int kind, int line);
    void (*destroy)(VWorld *, VLink);
    /* Lists. The numbers say what they hold: V_NUMS, V_VECS or V_LINKS. */
    void *(*copy)(VWorld *, const VItems *, size_t item);
    void (*remove)(VWorld *, VItems *, const void *item, int what);
    void (*empty)(VWorld *, VItems *);
    int (*has)(VWorld *, VItems *, const void *item, int what);
    float (*length)(VWorld *, VItems *); /* for links: how many of them still lead to somebody */
    /* The first gives room for one more at the end, and says where. */
    int (*one_more)(VWorld *, VItems *, const VRows *, int line);
    void (*resize)(VWorld *, VItems *, float count, const VRows *, int line);
    void (*no_item)(VWorld *, int line, int64_t at, int count) V_NEVER_BACK;
    void (*tidy)(VWorld *, VItems *); /* takes out the links to those who are gone */
    void (*keep_lists)(VWorld *);
    int (*still_on)(VWorld *, VList *);
} VRt;
/* What a value in a list was before this step changed it. */
typedef struct VWas {
    VBlock *of;
    uint64_t where, was; /* how many bytes behind `of`, and in the last four bits how many there are */
} VWas;

struct VWorld {
    const VRt *rt;
    int64_t tick;
    float dt;
    int32_t hz, in_tasks, row, depth;
    /* What this step has left, what it got, and what the whole tick has left. */
    int32_t budget, given;
    int64_t left;
    int32_t line; /* of the last turn of a loop */
    uint64_t born, step; /* the second one counts steps */
    uint64_t departures; /* how many have left so far */
    /* Something has to be tidied up once this step is certain to stay. */
    int32_t unfinished;
    /* While a step can fail, what it changes is written down here first. */
    int32_t careful;
    char *log;
    size_t log_used, log_room;
    size_t log_apart; /* how much of it is only about the memory of lists */
    VWas *items; /* the same for values in lists */
    size_t items_used, items_room;
    uint64_t running;
    VTask *tasks;
    VPlace *places;
    int32_t place_count, kind_count;
    VKind *kinds;
};

/* The compiler has made sure that this cannot happen. If it does, that is a mistake in Juke, and one step ends. */
#define V_GONE "This leads to nobody"
/* Everybody of a kind has this turn at once. No two of these turns touch the same value, and shortcuts.rs has made sure of
 * that. When the compiler itself is tested they go from the last one to the first, so a mistake there shows in the game. */
#ifdef V_CHECK
#define V_MANY_AT_ONCE
#define V_EVERY_ROW(i, from, to) int i = (to) - 1; i >= (from); i--
#else
#ifdef __clang__
#define V_MANY_AT_ONCE _Pragma("clang loop vectorize(assume_safety)")
#else
#define V_MANY_AT_ONCE _Pragma("GCC ivdep")
#endif
#define V_EVERY_ROW(i, from, to) int i = (from); i < (to); i++
#endif
#define V_AT(T, k, c) ((T *)b->at[k][c]->data)
/* The row of somebody whom a loop over everyone is at. The compiler is certain that this link leads there, so nobody looks,
 * except when the compiler itself is tested. */
#ifdef V_CHECK
#include <stdio.h>
#include <stdlib.h>
#define V_ROW(l, kind, row) v_look(w, b, l, kind, row, __LINE__)
#else
#define V_ROW(l, kind, row) (row)
#endif
#define V_FIELD(T, l, offset) ((T *)(void *)((char *)(l)->at + (size_t)(l)->room * (offset)))
static inline int v_exists(const VWorld *w, VLink l) {
    uint32_t p = (uint32_t)(l >> 32);
    return (uint32_t)l != 0 && p < (uint32_t)w->place_count && w->places[p].generation == (uint32_t)l && w->places[p].kind >= 0;
}
static inline int v_row(const VWorld *w, VLink l) { return w->places[l >> 32].row; }
static inline int v_kind(const VWorld *w, const VBound *b, VLink l) { return v_exists(w, l) ? b->kind_of[w->places[l >> 32].kind] : -1; }
static inline VLink v_me(const VWorld *w, const VBound *b, int kind, int row) {
    uint32_t p = (uint32_t)w->kinds[b->rows[kind]].place[row];
    return (VLink)p << 32 | w->places[p].generation;
}
#ifdef V_CHECK
static inline int v_look(const VWorld *w, const VBound *b, VLink l, int kind, int row, int line) {
    if (v_kind(w, b, l) == kind && v_row(w, l) == row) return row;
    fprintf(stderr, "Line %d reads row %d of kind %d, but the link leads to row %d of kind %d. That is a mistake in Juke\n",
            line, row, kind, v_exists(w, l) ? v_row(w, l) : -1, v_kind(w, b, l));
    abort();
}
#endif
static inline int v_same(const VWorld *w, VLink a, VLink c) { return (v_exists(w, a) ? a : 0) == (v_exists(w, c) ? c : 0); }
/* The bytes, then how many and where they belong, so that they can be put back from the end. */
static inline void v_keep(VWorld *w, void *at, size_t size) {
    if (!w->careful) return;
    size_t need = ((size + 7) & ~(size_t)7) + 16;
    while (w->log_used + need > w->log_room) w->rt->keep_more(w);
    char *p = w->log + w->log_used;
    memcpy(p, at, size);
    uint64_t n = size;
    memcpy(p + need - 16, &at, sizeof at);
    memcpy(p + need - 8, &n, 8);
    w->log_used += need;
}
/* Changes a value in a step that can fail. */
static inline void v_set_num(VWorld *w, float *at, float v) { v_keep(w, at, sizeof v); *at = v; }
static inline void v_set_bool(VWorld *w, _Bool *at, _Bool v) { v_keep(w, at, sizeof v); *at = v; }
static inline void v_set_link(VWorld *w, VLink *at, VLink v) { v_keep(w, at, sizeof v); *at = v; }
static inline void v_set_tick(VWorld *w, int64_t *at, int64_t v) { v_keep(w, at, sizeof v); *at = v; }
/* Whether the task that is running has just ended itself. */
static inline int v_over(const VWorld *w) {
    return w->running && (w->tasks[w->running & 0xffffff].id != w->running || w->tasks[w->running & 0xffffff].phase != 1);
}
static inline void v_new_budget(VWorld *w) {
    w->left -= w->given - w->budget;
    w->given = w->budget = w->left < V_BUDGET ? (int32_t)w->left : V_BUDGET;
}
static inline void v_nothing_kept(VWorld *w) { w->log_used = w->log_apart = w->items_used = 0; }
/* The next object's turn. */
static inline void v_begin(VWorld *w, int row) {
    if (w->unfinished) w->rt->finish_step(w);
    w->row = row;
    w->step++;
    v_nothing_kept(w);
    w->depth = 0;
    v_new_budget(w);
}
/* Whether somebody has left before its turn came. */
static inline int v_left(const VWorld *w, const VBound *b, int kind, int row) { return w->places[w->kinds[b->rows[kind]].place[row]].kind < 0; }
/* Whether somebody is there, and was there already when a loop began. */
static inline int v_is_in(const VWorld *w, const VKind *all, int row, uint64_t born) {
    const VPlace *p = &w->places[all->place[row]];
    return p->kind >= 0 && p->born <= born;
}
static inline int v_is_there(const VWorld *w, const VBound *b, int kind, int row, uint64_t born) {
    return v_is_in(w, &w->kinds[b->rows[kind]], row, born);
}
#define V_TOO_LONG "This ran too long and was stopped"
#define V_ALL_TOO_LONG "All loops of this tick together ran too long"
/* One more turn of a loop. */
static inline void v_spend(VWorld *w, int line) {
    w->line = line;
    if (--w->budget < 0) w->rt->fault(w, line, w->given < V_BUDGET ? V_ALL_TOO_LONG : V_TOO_LONG);
}
/* A loop that begins with a question is there twice. One by one, as it has always been. And next to that, the question is
 * worked out for many at once, and only those who pass have a turn. Everybody else is a turn all the same, and is counted as
 * one. */
typedef struct VAsked {
    uint64_t in;   /* who passes and has had no turn yet, one bit for each, and the lowest one is the first */
    int first, to; /* from here to there everybody has been asked, and nothing that matters has changed since */
    int then;      /* everybody before this one goes one by one */
    int pause;     /* so many do that if asking many does not bring much */
    int half;      /* they were only asked the first half of the question */
} VAsked;
static inline int v_least(int a, int b) { return a < b ? a : b; }
/* The runtime gives every field of a kind memory for so many objects, or for twice, four times... as many. */
#define V_ROOM 64
/* So this is how far one can look if there are so many. Behind the last one, the answers mean nothing. */
static inline int v_room(int rows) { return (rows + V_ROOM - 1) / V_ROOM * V_ROOM; }
/* Not in a pause. And not if fewer than so many are left, because then it can cost more than it brings, or if there are not
 * enough turns for them. */
static inline int v_are_enough(const VWorld *w, VAsked *a, int i, int rows, int room, int many, int least) {
    if (i < a->then) return 0;
    if (rows - i >= least && room >= many && w->budget >= v_least(rows - i, many)) return 1;
    a->then = INT32_MAX;
    return 0;
}
/* 28 of 32, or 16 if they are only asked a quick question. */
static inline int v_can_ask(const VWorld *w, VAsked *a, int i, int rows, int room, int many) {
    return v_are_enough(w, a, i, rows, room, many, (many * 7 + 7) / 8);
}
static inline int v_can_ask_quickly(const VWorld *w, VAsked *a, int i, int rows, int room, int many) {
    return v_are_enough(w, a, i, rows, room, many, (many + 1) / 2);
}
/* Of those who are asked from `from` on, who counts: nobody who has had a turn, and nobody behind the last one. */
static inline uint64_t v_here(int i, int from, int rows, int room, int many) {
#ifdef V_CHECK
    if (from < 0 || from > i || from + many > room) {
        fprintf(stderr, "Asks from number %d on, with room for %d. That is a mistake in Juke\n", from, room);
        abort();
    }
#else
    (void)room, (void)many;
#endif
    return ~(uint64_t)0 << (i - from) & (rows - from < 64 ? ((uint64_t)1 << (rows - from)) - 1 : ~(uint64_t)0);
}
/* One bit for each answer. As a table, because a processor can look up several at once, and shift only one. */
static const uint32_t V_BIT[32] = {
    1u << 0,  1u << 1,  1u << 2,  1u << 3,  1u << 4,  1u << 5,  1u << 6,  1u << 7,  1u << 8,  1u << 9,  1u << 10,
    1u << 11, 1u << 12, 1u << 13, 1u << 14, 1u << 15, 1u << 16, 1u << 17, 1u << 18, 1u << 19, 1u << 20, 1u << 21,
    1u << 22, 1u << 23, 1u << 24, 1u << 25, 1u << 26, 1u << 27, 1u << 28, 1u << 29, 1u << 30, 1u << 31,
};
/* The question is a function of its own, and stays one. Otherwise the registers that it needs would be missing in the loop
 * around it, also when nobody is asked. */
#define V_APART static __attribute__((noinline))
/* clang writes a short loop out before it looks whether several turns of it can be done at once, and then it is too late. */
#ifdef __clang__
#define V_TOGETHER _Pragma("clang loop unroll(disable)")
#elif defined(__OPTIMIZE__) && __GNUC__ < 12
#define V_TOGETHER _Pragma("omp simd reduction(|:some_)") /* newer ones do it by themselves, as there are always 32 */
#else
#define V_TOGETHER
#endif
/* The first half of the question is little work. If no more than one of eight passes that, they are asked the rest in their
 * turn, and nobody else is. */
static inline int v_few(VAsked *a, uint64_t in, int many) { return a->half = !in || __builtin_popcountll(in) * 8 <= many; }
/* The answers of those from `i` to `to`. If more than two of three pass, asking brings less than it costs, so there is a
 * pause after them. */
static inline void v_answers(VAsked *a, uint64_t in, int i, int from, int to, int many, int again) {
    a->in = in, a->first = from, a->to = a->then = to;
    if (in && __builtin_popcountll(in) * 3 > (to - i) * 2) {
        a->pause = a->pause < 1000 ? a->pause * 2 + many : a->pause;
        a->then += a->pause;
    } else if (!again) a->pause = 0;
}
#ifdef V_CHECK /* the compiler itself is tested: everybody comes next and is asked again, and has to say the same */
static inline int v_next(VWorld *w, VAsked *a, int i, int line) {
    if (i < a->to) v_spend(w, line);
    return i;
}
static inline int v_passes(const VAsked *a, int i, int passes, int line) {
    const int asked = (int)(a->in >> (i - a->first) & 1);
    if (asked == passes || (asked && a->half)) return passes;
    fprintf(stderr, passes ? "Line %d would leave out number %d, who passes. That is a mistake in Juke\n"
                           : "Line %d would give number %d a turn, who does not pass. That is a mistake in Juke\n", line, i);
    abort();
}
#define v_known(a) 0
#else
/* The next one who passes, or the first one behind those who were asked. Counts everybody up to there. */
static inline int v_next(VWorld *w, VAsked *a, int i, int line) {
    const int one = i < a->to && a->in, next = one ? a->first + __builtin_ctzll(a->in) : a->to, turns = next - i + one;
    if (w->budget < turns) { a->to = i; return i; } /* they run out before `then`, so from here on it goes one by one */
    a->in &= a->in - 1;
    w->budget -= turns;
    w->line = line;
    return next;
}
#define v_passes(a, i, passes, line) (passes)
#define v_known(a) (!(a)->half)
#endif
/* This turn can change what was asked. If that comes often, asking many brings nothing, so there is a pause in between. */
static inline void v_ask_again(VAsked *a, int i, int many) {
    const int got = i - a->first + 1;
    a->pause = got * 2 >= many ? a->pause / 2 : a->pause < 128 ? a->pause * 2 + 1 : a->pause;
    a->to = i + 1, a->then = i + 1 + a->pause;
}
/* The place of an item that has been found before. The list can have become shorter since. */
static inline int64_t v_at(VWorld *w, int count, int64_t i, int line) {
    if ((uint64_t)i >= (uint64_t)count) w->rt->no_item(w, line, i, count);
    return i;
}
#define V_NO_NUMBER "An item is found by a whole number from 0 on"
#define V_MOST_ITEMS 16777216.0f /* up to here, every whole number has a float of its own */
static inline int64_t v_find(VWorld *w, int count, float at, int line) {
    if (!(at >= 0 && at < V_MOST_ITEMS) || (float)(int32_t)at != at) w->rt->fault(w, line, V_NO_NUMBER);
    return v_at(w, count, (int32_t)at, line);
}
/* Whether this step can fail, and the list still has the memory that it had before. */
static inline int v_is_old(const VWorld *w, const VItems *l) { return w->careful && V_BLOCK(l)->new_in != w->step; }
/* If a change to an item has to be written down first: which memory it is in. */
static inline VBlock *v_keeps(const VWorld *w, const VItems *l) { return v_is_old(w, l) && V_BLOCK(l)->whole_in != w->step ? V_BLOCK(l) : NULL; }
/* There is no limit for these, because it depends on the memory which of them there are. If there are very many, the
 * runtime keeps whole lists instead. */
static inline void v_keep_item(VWorld *w, VBlock *of, const void *at, size_t size) {
    if (w->items_used == w->items_room) w->rt->keep_lists(w);
    VWas *k = &w->items[w->items_used++];
    k->of = of;
    k->where = (uint64_t)((const char *)at - (const char *)of) << 4 | size;
    memcpy(&k->was, at, size);
}
#define V_SELDOM(x) __builtin_expect(!!(x), 0) /* so that the way without it is the short one */
#define V_PUT(w, keeps, to, v) do { if (V_SELDOM(keeps)) v_keep_item(w, keeps, &(to), sizeof(to)); (to) = (v); } while (0)
/* A list for as long as nobody makes it longer or shorter. The compiler has made sure of that, so where it is and how
 * long it is does not have to be asked for in every turn of a loop. */
typedef struct VHeld { void *at; int32_t count, room; VBlock *keeps; } VHeld;
static inline VHeld v_hold(const VWorld *w, const VItems *l) { return (VHeld){ l->at, l->count, l->room, l->at ? v_keeps(w, l) : NULL }; }
static const VFieldInfo v_a_number = { "", "", V_NUM, 0, 0 }, v_a_vector = { "", "", V_VECS, 0, 0 }, v_a_link = { "", "", V_LINKS, 0, 0 };
static const VRows V_ROWS_OF_NUMBERS = { 1, sizeof(float), &v_a_number }, V_ROWS_OF_VECTORS = { 1, sizeof(VVec), &v_a_vector },
                   V_ROWS_OF_LINKS = { 1, sizeof(VLink), &v_a_link };
static inline int v_one_more(VWorld *w, VItems *l, const VRows *r, int line) {
    if (V_SELDOM(l->count >= l->room || v_is_old(w, l))) return w->rt->one_more(w, l, r, line);
    return l->count++;
}
/* Before anyone counts the links in a list, or goes through them. Nobody leaves within a step, so once is enough in each. */
static inline void v_tidy(VWorld *w, VItems *l) { if (l->at && V_BLOCK(l)->all_here != w->departures) w->rt->tidy(w, l); }
static inline int64_t v_ticks(VWorld *w, float d, int line) {
    if (!(d < (float)V_MOST_SECONDS)) w->rt->fault(w, line, "This duration is too long");
    double t = ceil((double)d * (double)w->hz - 1e-3);
    return t < 1 ? 1 : (int64_t)t;
}
static inline void v_enter(VWorld *w, int line) {
    if (++w->depth > V_DEPTH) w->rt->fault(w, line, "Too many nested calls");
    v_spend(w, line);
}
static inline int v_within(const VWorld *w, int64_t at, float d) { return at >= 0 && (double)(w->tick - at) <= (double)d * (double)w->hz + 0.5; }
static inline int v_is_on(VWorld *w, VList *l) { return l->count && (w->rt->holds(w, l->at->until) || w->rt->still_on(w, l)); }

/* One of two values, without a jump, so that many objects can be done at once. */
static inline int64_t v_pick_whole(_Bool c, int64_t a, int64_t b) { int64_t m = -(int64_t)c; return (a & m) | (b & ~m); }
static inline float v_pick(_Bool c, float a, float b) {
    uint32_t x, y, m = -(uint32_t)c;
    memcpy(&x, &a, 4);
    memcpy(&y, &b, 4);
    x = (x & m) | (y & ~m);
    memcpy(&a, &x, 4);
    return a;
}
static inline VVec v_vec(float x, float y, float z) { VVec v = { x, y, z }; return v; }
static inline float v_axis(VVec v, int i) { return i == 0 ? v.x : i == 1 ? v.y : v.z; }
static inline VVec v_add(VVec a, VVec c) { return v_vec(a.x + c.x, a.y + c.y, a.z + c.z); }
static inline VVec v_sub(VVec a, VVec c) { return v_vec(a.x - c.x, a.y - c.y, a.z - c.z); }
static inline VVec v_mul(VVec a, float s) { return v_vec(a.x * s, a.y * s, a.z * s); }
static inline VVec v_div(VVec a, float s) { return v_vec(a.x / s, a.y / s, a.z / s); }
static inline VVec v_neg(VVec a) { return v_vec(-a.x, -a.y, -a.z); }
static inline int v_vec_same(VVec a, VVec c) { return a.x == c.x && a.y == c.y && a.z == c.z; }
static inline int v_is_zero(VVec a) { return a.x == 0 && a.y == 0 && a.z == 0; }
static inline float v_min(float a, float c) { return a != a || c != c ? NAN : a < c ? a : c; }
static inline float v_max(float a, float c) { return a != a || c != c ? NAN : a > c ? a : c; }
static inline float v_lerp(float a, float c, float t) { return a + (c - a) * t; }
static inline VVec v_lerp_vec(VVec a, VVec c, float t) { return v_vec(v_lerp(a.x, c.x, t), v_lerp(a.y, c.y, t), v_lerp(a.z, c.z, t)); }
static inline VVec v_normalized(VVec v) {
    double x = v.x, y = v.y, z = v.z, n = sqrt(x * x + y * y + z * z);
    if (!(n != 0) || n != n) return v_vec(0, 0, 0);
    return v_vec((float)(x / n), (float)(y / n), (float)(z / n));
}
static inline float v_length(VVec v) { double x = v.x, y = v.y, z = v.z; return (float)sqrt(x * x + y * y + z * z); }
/* Whether `v_length(v) <= than` is possible. A 0 is certain, and after a 1 somebody has to ask, because rounding can turn a
 * length that is a little less into `than`, and one that is a little more as well. The square of `than` gets some room for
 * that: 16 units of the last place, where 6 can be needed, and a little that only counts for squares that are too small to
 * be exact. shortcuts.md says why this is enough for every number that there is. */
static inline float v_near_square(float than) { return than * than * 0x1.00001p0f + 0x1p-120f; }
static inline int v_near(VVec v, float than) { return !(v.x * v.x + v.y * v.y + v.z * v.z > v_near_square(than)); }
static inline float v_eased(float t) { return t * (2.0f - t); }

/* Clang does several at once with the usual code. GCC needs help with that:
 * - `ivdep` only tells it that it may, and with -O2 it leaves most loops alone. `omp simd` tells it to. So with that, it gets
 *   a loop of its own for whole groups, and whoever is left over is done as usual.
 * - It does not take a jump away if there is a comparison or a division behind it, because the processor takes a note when
 *   something is not a number, is divided by 0 or gets too large, and it stops the program if the host has asked for that. So
 *   all of them are done in any case here, but with numbers that give it nothing to note if nobody needs what comes out. The
 *   result is the same as usual, and so are the notes.
 * - It cannot do it with a `_Bool` in memory, but with a number.
 * For editing everything is done one by one, and none of this is needed. */
#if defined(__OPTIMIZE__) && !defined(__clang__)
#define V_IN_GROUPS _Pragma("omp simd")
#define VYes uint8_t
#define V_YES(x) ((x) != 0)
static inline uint32_t v_bits(float a) { uint32_t x; memcpy(&x, &a, 4); return x; }
/* A number if it is needed, and 0 if not. */
static inline float v_if(_Bool needed, float a) { const uint32_t x = v_bits(a) & -(uint32_t)needed; memcpy(&a, &x, 4); return a; }
static inline VVec v_if_vec(_Bool needed, VVec a) { return v_vec(v_if(needed, a.x), v_if(needed, a.y), v_if(needed, a.z)); }
/* `<` takes a note of what is not a number, and `!=` and `isunordered` do not. */
static inline float v_smooth_min(float a, float c) { const _Bool ok = !isunordered(a, c); return v_pick((v_if(ok, a) < v_if(ok, c)) | (a != a), a, c); }
static inline float v_smooth_max(float a, float c) { const _Bool ok = !isunordered(a, c); return v_pick((v_if(ok, a) > v_if(ok, c)) | (a != a), a, c); }
static inline int v_smooth_vec_same(VVec a, VVec c) { return (a.x == c.x) & (a.y == c.y) & (a.z == c.z); }
static inline int v_smooth_is_zero(VVec a) { return (v_bits(a.x) | v_bits(a.y) | v_bits(a.z)) << 1 == 0; } /* all but the sign */
/* Nothing has no direction, so that is divided by 1 instead of 0. `n` itself is never made a `float`, which can be too small
 * for it, and nobody goes by it, because older ones cannot go by a `double` and pick a `float`. */
static inline VVec v_smooth_normalized(VVec v) {
    const _Bool is_zero = v_smooth_is_zero(v), some = !(is_zero | isunordered(v.x, v.y) | (v.z != v.z));
    const double x = v.x, y = v.y, z = v.z, n = sqrt(x * x + y * y + z * z) + (double)v_if(is_zero, 1);
    return v_if_vec(some, v_vec((float)(x / n), (float)(y / n), (float)(z / n)));
}
/* Whether a whole number is not less than 0. Its upper half says so as well, and 32 bits are easier to compare. */
static inline int v_not_less(int64_t v) { return (int32_t)((uint64_t)v >> 32) >= 0; }
static inline int v_smooth_finished(const VWorld *w, int64_t at) { return v_not_less(w->tick - at); }
/* `(double)v`, exactly, for up to 2 to the 51st and as many below 0. Many processors cannot do several of these at once. But
 * between 2 to the 52nd and twice as much, the last bits of a `double` are a whole number, so it is put in there and the rest
 * is taken away again. */
static inline double v_fraction(int64_t v) { const uint64_t x = (uint64_t)v + 0x4338000000000000u; double d; memcpy(&d, &x, 8); return d - 0x1.8p52; }
/* What never ran is said to have begun before the first tick, and that is not within 0 seconds. So `runs` would not have to be
 * asked for a second time, but without that GCC before 13 cannot go by this, because it is about a `double`. */
static inline int v_smooth_within(const VWorld *w, int64_t at, float d) {
    const _Bool runs = v_not_less(at);
    return runs & (v_fraction(w->tick - at) <= (double)v_if(runs, d) * (double)w->hz + 0.5);
}
#else
#define VYes _Bool
#define V_YES(x) x
#define v_smooth_min v_min
#define v_smooth_max v_max
#define v_smooth_vec_same v_vec_same
#define v_smooth_is_zero v_is_zero
#define v_smooth_normalized v_normalized
#define v_smooth_finished(w, at) ((w)->tick >= (at))
#define v_smooth_within v_within
#endif
#endif
