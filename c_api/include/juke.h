/* Juke: the complete C interface, version 1.
 *
 * Nothing here knows about any engine. A host opens a world from source text, spawns an object, then calls juke_tick once
 * for each fixed step of the simulation. Juke never calls the host. It hands over what has happened, and the host reads
 * it. So nothing can call back in the middle of a step, and no error has to cross from one language to another.
 *
 * Threads: one thread at a time uses a world. Separate worlds are independent.
 * Text: UTF-8. Text that goes in carries a length. Text that comes out ends in a zero byte.
 * Units: meters, seconds, meters per second, meters per second squared.
 * Lists that are handed out are valid until the next call that changes this world.
 *
 * Juke was called Volley until December 2026. The library still has every function under its old name too, so a host that
 * was written for volley.h or volley_native.h goes on working. A new host needs only this file. */
#ifndef JUKE_H
#define JUKE_H
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif

#define JUKE_ABI_VERSION 1u
uint32_t juke_abi_version(void);

typedef struct juke_world juke_world;

typedef enum juke_status {
    JUKE_OK = 0,
    JUKE_BAD_ARGUMENT = 1,  /* null pointer, unknown name, invalid UTF-8 or value */
    JUKE_BAD_CODE = 2,      /* the source does not compile: see juke_diagnostic */
    JUKE_REFUSED = 3,       /* the source compiles, but the running game cannot take it yet */
    JUKE_STALE_HANDLE = 4,  /* the object is gone */
    JUKE_INTERNAL = 5       /* a mistake in Juke: destroy this world */
} juke_status;

typedef struct juke_handle { uint32_t slot, generation; } juke_handle;

/* Why source text was turned down. Line and column start at 1, and 0 means that there is none. field, task and owner are
 * filled in when a running task still needs a field that the new code does not have. A message that has no room ends in time.
 * The command `juke check` says all of it. */
typedef struct juke_diagnostic {
    uint32_t line, column;
    char message[256], field[64], task[64], owner[64];
} juke_diagnostic;

/* --- A world ------------------------------------------------------------------------------------------------------- */

/* Check source without running it. */
juke_status juke_check(const char *source, size_t length, juke_diagnostic *why);

/* Zero means the usual: 60 ticks, 1024 tasks and 65536 objects. */
typedef struct juke_options {
    uint32_t ticks_per_second, max_tasks, max_objects;
    uint32_t fast; /* 1: takes longer to compile and runs faster, for playing. 0: the other way round, for editing.
                    * The game goes the same way, to the last bit. */
} juke_options;
juke_status juke_open(const char *source, size_t length, const juke_options *how, juke_world **out, juke_diagnostic *why);
/* The same with two of the options. */
juke_status juke_world_create(const char *source, size_t length, uint32_t ticks_per_second, uint32_t max_tasks,
                              juke_world **out, juke_diagnostic *why);
void juke_world_destroy(juke_world *world);

/* Replace the running code between two ticks. Code, state and tuning change together or not at all. */
juke_status juke_reload(juke_world *world, const char *source, size_t length, juke_diagnostic *why);

/* A game in several files. The first one is the main file, and it names the others with `use`. A file is called as it is
 * found from the main file's folder: enemies.jk for `use enemies`, and enemies/wolf.jk for `use enemies/wolf`. Files that
 * nobody names are left out, so a host can hand over everything that it has, in any order behind the main file. The main
 * file should have a name as well: after an edit, the files say who is who, and a game that was one text without a name could
 * be from any of them.
 * The files of a library are called libraries/weather/main.jk, libraries/weather/clouds.jk and so on, whoever uses it. Where
 * they are kept is up to the host, so several games can share them. A host that opens a file in there by itself calls it the
 * same, and looks for the others from the folder around `libraries`. It gets there by taking the last two names off the path.
 * ".." behind them does not do: if the library is a link, that leads to somewhere else, where other libraries can be. If there
 * is a ".." in the path already, the last library that it names is the one, as in libraries/weather/clouds/../main.jk.
 * If two files have an object of the same name, the main file gives one of them another name, and that is its kind here:
 * "DungeonDoor" after `use dungeon with Door as DungeonDoor`. That is so for what is inside of a library as well. While a world
 * is open, such a name never comes to mean another object. An edit that would do that is refused.
 * `private` in a file is about the code of other files, and never about the host: it finds private objects, fields, lists and
 * tuning like all others, by the same names, and can make, read, change and tune them. */
typedef struct juke_file {
    const char *name;
    size_t name_length;
    const char *source;
    size_t length;
} juke_file;
/* The same three as above. `which` gets the number of the file that the diagnostic is about, from 0. It can be null.
 * The files go in together, so they have to be from one moment. If one of them has changed while a host was reading the
 * others, it reads all of them once more. Otherwise, a game could run with files that nobody has written for each other. */
juke_status juke_check_files(const juke_file *files, size_t count, size_t *which, juke_diagnostic *why);
juke_status juke_open_files(const juke_file *files, size_t count, const juke_options *how, juke_world **out,
                            size_t *which, juke_diagnostic *why);
juke_status juke_reload_files(juke_world *world, const juke_file *files, size_t count, size_t *which,
                              juke_diagnostic *why);
/* The files that this one names, one by one, as text that ends in a zero byte. For a host that wants to know which files it
 * has to look for. JUKE_BAD_ARGUMENT: there is no such number, or the name has no room. This is for the files of a game. In a
 * library, `use clouds` means a file next to it, so the one below also has to know what the file is called. */
juke_status juke_use_at(const char *source, size_t length, size_t i, char *name, size_t room);
/* The same for every file, also for one in a library: for `use clouds` in libraries/weather/main.jk, this is
 * libraries/weather/clouds.jk, and for `use library wind` it is libraries/wind/main.jk. */
juke_status juke_file_use_at(const juke_file *file, size_t i, char *name, size_t room);

/* --- Objects ------------------------------------------------------------------------------------------------------- */

/* host_id is what the host calls this object. It comes back with moves, events and juke_objects. */
juke_status juke_spawn(juke_world *world, const char *kind, size_t kind_length, const char *name, size_t name_length,
                       uint64_t host_id, juke_handle *out);
juke_status juke_despawn(juke_world *world, juke_handle object);
juke_status juke_set_host_id(juke_world *world, juke_handle object, uint64_t host_id);

/* --- One step ------------------------------------------------------------------------------------------------------- */

enum { JUKE_ON_GROUND = 1u, JUKE_JUMP_PRESSED = 2u, JUKE_DASH_PRESSED = 4u };
/* What the host knows about one object at the start of a tick. The two for "pressed" have to be set for exactly one
 * tick. An object without an entry gets no input, and is on the ground if it was before. */
typedef struct juke_input { juke_handle object; float move_x, move_y; uint32_t flags; } juke_input;
juke_status juke_tick(juke_world *world, const juke_input *inputs, size_t count);

/* For a host that moves the bodies itself: how far each of them wants to go in this tick, in order, in meters. The host
 * says in the next tick whether it is on the ground. */
typedef struct juke_move { juke_handle object; uint64_t host_id; float dx, dy, dz; uint32_t reserved; } juke_move;
juke_status juke_moves(juke_world *world, const juke_move **out, size_t *count);

/* What happened in the last tick, in this order. Everything in here is certain: a step that failed is not in it.
 * MADE: gameplay code has made an object. text is its kind, and host_id is 0 until juke_set_host_id.
 * GONE: gameplay code has destroyed one. Objects that the host despawns itself are not reported.
 * CUE:  gameplay code said cue("name"), for a sound, some sparks, or whatever the host makes of it. */
enum { JUKE_MADE = 0, JUKE_GONE = 1, JUKE_CUE = 2 };
typedef struct juke_event { uint32_t what, reserved; juke_handle object; uint64_t host_id; const char *text; } juke_event;
juke_status juke_events(juke_world *world, const juke_event **out, size_t *count);

/* Returns 1 and fills in out while there are messages, and then 0. A fault is an error in gameplay code. One that keeps
 * happening is one message, until it has stayed away for a second or new code goes in. The last 200 are kept.
 * was_undone is 1 if the step that said it failed later, so that everything else it did has been put back. */
typedef struct juke_message { uint32_t is_fault, was_undone; uint64_t tick; char text[256]; } juke_message;
uint32_t juke_next_message(juke_world *world, juke_message *out);
/* The same for tasks that something ended early, and why, as in "attack on Guard stopped: Ada is gone". For whoever
 * writes the gameplay code: nothing in the game depends on it. */
uint32_t juke_next_ending(juke_world *world, juke_message *out);

uint32_t juke_live_tasks(const juke_world *world);
/* The same inputs have to give the same hash after every tick. */
uint64_t juke_state_hash(const juke_world *world);

/* --- Reading and drawing ------------------------------------------------------------------------------------------- */

/* Everyone of a kind, the oldest first. */
typedef struct juke_object { juke_handle object; uint64_t host_id; } juke_object;
juke_status juke_objects(juke_world *world, const char *kind, size_t length, const juke_object **out, size_t *count);
/* One number of everyone of a kind, in the same order, without copying anything: "body.place.x", "health.amount". */
juke_status juke_numbers(const juke_world *world, const char *kind, size_t kind_length, const char *field,
                         size_t field_length, const float **out, size_t *count);
/* Where they all are, in the same order: all x, all y and all z, in meters. JUKE_BAD_ARGUMENT if this kind has no Body. */
juke_status juke_places(const juke_world *world, const char *kind, size_t length, const float *out[3], size_t *count);
/* The radius of each, in the same order: from the middle to the edge, in meters. Two bodies touch when their middles are
 * not further apart than both radii together. So a host that draws a ball with this radius shows exactly what touches. */
juke_status juke_radii(const juke_world *world, const char *kind, size_t length, const float **out, size_t *count);

/* One field of one object: a number, or 1 and 0 for true and false. Setting is for between two ticks, as when the host
 * works out collisions and puts a body back where it can be. */
juke_status juke_get(const juke_world *world, juke_handle object, const char *field, size_t length, float *value);
juke_status juke_set(juke_world *world, juke_handle object, const char *field, size_t length, float value);

/* All numbers in a list that an object has, without copying anything: "scores", or for a list of parts one of its fields,
 * as in "sprites.x". Every field has an array of its own, in the order of the list. */
juke_status juke_list(const juke_world *world, juke_handle object, const char *field, size_t length, const float **out,
                      size_t *count);
/* Copies these numbers into it, 16,777,216 of them at most. The list is as long as that from then on, and whatever is new
 * in it begins with the first values of its other fields. */
juke_status juke_set_list(juke_world *world, juke_handle object, const char *field, size_t length, const float *from,
                          size_t count);

/* --- Tuning --------------------------------------------------------------------------------------------------------- */

/* The usual values come from the source, and an override belongs to one object. If several kinds of objects have a value
 * with the same name, juke_tuning_at puts the kind in front, as in "Wolf.rest". Such a name also works everywhere else. */
typedef struct juke_tuning { char name[64], type[32]; float default_value; } juke_tuning;
size_t juke_tuning_count(const juke_world *world);
juke_status juke_tuning_at(const juke_world *world, size_t index, juke_tuning *out);
juke_status juke_get_tuning(const juke_world *world, juke_handle object, const char *name, size_t length, float *value,
                            uint32_t *is_override);
juke_status juke_set_override(juke_world *world, juke_handle object, const char *name, size_t length, float value);
juke_status juke_clear_override(juke_world *world, juke_handle object, const char *name, size_t length);

#ifdef __cplusplus
}
#endif
#endif
