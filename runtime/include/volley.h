/* Volley play runtime: the complete public interface, version 1.
 *
 * Nothing here knows about any engine. A host creates a world from source text,
 * spawns objects, then calls volley_tick once per fixed simulation step. The
 * runtime never calls the host: it returns movement requests and messages for
 * the host to read. That rules out re-entrant calls and errors crossing between
 * languages.
 *
 * Threads: one thread at a time per world. Separate worlds are independent.
 * Text: UTF-8. Input text carries a length. Output text ends in a zero byte.
 * Units: metres, seconds, metres per second, metres per second squared. */
#ifndef VOLLEY_H
#define VOLLEY_H
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif

#define VOLLEY_ABI_VERSION 1u

typedef struct volley_world volley_world;

typedef enum volley_status {
    VOLLEY_OK = 0,
    VOLLEY_BAD_ARGUMENT = 1,  /* null pointer, unknown name, invalid UTF-8 or value */
    VOLLEY_BAD_CODE = 2,      /* the source does not compile: see volley_diagnostic */
    VOLLEY_REFUSED = 3,       /* the source compiles, but the running game cannot take it yet */
    VOLLEY_STALE_HANDLE = 4,  /* the object is gone */
    VOLLEY_INTERNAL = 5       /* a bug in Volley: destroy this world */
} volley_status;

typedef struct volley_handle { uint32_t slot, generation; } volley_handle;

/* Why a save was turned down. Line and column start at 1; 0 means not applicable.
 * field, task and owner are filled in when running code still needs a field. */
typedef struct volley_diagnostic {
    uint32_t line, column;
    char message[256], field[64], task[64], owner[64];
} volley_diagnostic;

enum { VOLLEY_ON_GROUND = 1u, VOLLEY_JUMP_PRESSED = 2u, VOLLEY_DASH_PRESSED = 4u };

/* What the host knows about one object at the start of a tick. "Pressed" flags
 * must be set for exactly one tick. */
typedef struct volley_input { volley_handle object; float move_x, move_y; uint32_t flags; } volley_input;

/* Move this object's body by dx, dy, dz metres, then report whether it is grounded next tick. */
typedef struct volley_move { volley_handle object; uint64_t host_id; float dx, dy, dz; uint32_t reserved; } volley_move;

typedef struct volley_message { uint32_t is_fault, reserved; uint64_t tick; char text[256]; } volley_message;

typedef struct volley_tuning { char name[64], type[32]; float default_value; } volley_tuning;

uint32_t volley_abi_version(void);

/* Check source without running it. */
volley_status volley_check(const char *source, size_t length, volley_diagnostic *why);

volley_status volley_world_create(const char *source, size_t length, uint32_t ticks_per_second,
                                  uint32_t max_tasks, volley_world **out, volley_diagnostic *why);
void volley_world_destroy(volley_world *world);

/* host_id is returned with every movement request for this object. */
volley_status volley_spawn(volley_world *world, const char *type, size_t type_length,
                           const char *name, size_t name_length, uint64_t host_id, volley_handle *out);
volley_status volley_despawn(volley_world *world, volley_handle object);

/* Advance one fixed step. Objects without an entry keep their last grounded state and get no input. */
volley_status volley_tick(volley_world *world, const volley_input *inputs, size_t count);
/* Movement requests from the last tick, in order. Valid until the next call on this world. */
volley_status volley_moves(volley_world *world, const volley_move **out, size_t *count);

/* Replace the running code between ticks. Code, state and tuning change together or not at all. */
volley_status volley_reload(volley_world *world, const char *source, size_t length, volley_diagnostic *why);

/* Tuning: defaults come from the source. An override belongs to one object. */
size_t volley_tuning_count(const volley_world *world);
volley_status volley_tuning_at(const volley_world *world, size_t index, volley_tuning *out);
volley_status volley_get_tuning(const volley_world *world, volley_handle object, const char *name, size_t length,
                                float *value, uint32_t *is_override);
volley_status volley_set_override(volley_world *world, volley_handle object, const char *name, size_t length, float value);
volley_status volley_clear_override(volley_world *world, volley_handle object, const char *name, size_t length);

/* Returns 1 and fills in out while messages remain, else 0. A fault that keeps happening is one message,
 * until it has stayed away for a second or new code goes in. The last 200 are kept. */
uint32_t volley_next_message(volley_world *world, volley_message *out);
/* The same for tasks that something ended early, and why, as in "attack on Guard stopped: Ada is gone".
 * For the person writing the gameplay code: nothing in the game depends on it. */
uint32_t volley_next_ending(volley_world *world, volley_message *out);
uint32_t volley_live_tasks(const volley_world *world);
/* The same inputs must give the same hash after every tick. */
uint64_t volley_state_hash(const volley_world *world);

#ifdef __cplusplus
}
#endif
#endif
