/* Volley, compiled to native code: what it offers beyond version 1 of the interface.
 *
 * All of runtime/include/volley.h works here as well, with the same meaning, so a host that was written for the
 * reference runtime only has to be linked with this library instead. The functions below are for games that make and
 * destroy objects themselves. The rules from volley.h hold for them too: Volley never calls the host, one thread at a
 * time uses a world, and a list that is handed out is valid until the next call that changes this world. */
#ifndef VOLLEY_NATIVE_H
#define VOLLEY_NATIVE_H
#include "../../runtime/include/volley.h"
#ifdef __cplusplus
extern "C" {
#endif

/* Zero means the usual: 60 ticks, 1024 tasks and 65536 objects. */
typedef struct volley_options {
    uint32_t ticks_per_second, max_tasks, max_objects;
    uint32_t fast; /* 1: takes longer to compile and runs faster, for playing. 0: the other way round, for editing.
                    * The game goes the same way, to the last bit. */
} volley_options;
volley_status volley_open(const char *source, size_t length, const volley_options *how, volley_world **out,
                          volley_diagnostic *why);

/* What happened in the last tick, in this order. Everything in here is certain: a step that failed is not in it.
 * MADE: gameplay code has made an object. text is its kind, and host_id is 0 until volley_set_host_id.
 * GONE: gameplay code has destroyed one. Objects that the host despawns itself are not reported.
 * CUE:  gameplay code said cue("name"), for a sound, some sparks, or whatever the host makes of it. */
enum { VOLLEY_MADE = 0, VOLLEY_GONE = 1, VOLLEY_CUE = 2 };
typedef struct volley_event { uint32_t what, reserved; volley_handle object; uint64_t host_id; const char *text; } volley_event;
volley_status volley_events(volley_world *world, const volley_event **out, size_t *count);

/* What the host calls an object. It comes back with moves, events and volley_objects. */
volley_status volley_set_host_id(volley_world *world, volley_handle object, uint64_t host_id);

/* Everyone of a kind, the oldest first. */
typedef struct volley_object { volley_handle object; uint64_t host_id; } volley_object;
volley_status volley_objects(volley_world *world, const char *kind, size_t length, const volley_object **out, size_t *count);
/* One number of everyone of a kind, in the same order, without copying anything: "body.place.x", "health.amount". */
volley_status volley_numbers(const volley_world *world, const char *kind, size_t kind_length, const char *field,
                             size_t field_length, const float **out, size_t *count);

/* Where they all are, in the same order: all x, all y and all z, in meters. VOLLEY_BAD_ARGUMENT if this kind has no
 * Body. */
volley_status volley_places(const volley_world *world, const char *kind, size_t length, const float *out[3], size_t *count);
/* The radius of each, in the same order: from the middle to the edge, in meters. Two bodies touch when their middles are
 * not further apart than both radii together. So a host that draws a ball with this radius shows exactly what touches. */
volley_status volley_radii(const volley_world *world, const char *kind, size_t length, const float **out, size_t *count);

/* One field of one object: a number, or 1 and 0 for true and false. Setting is for between two ticks, as when the host
 * works out collisions and puts a body back where it can be. */
volley_status volley_get(const volley_world *world, volley_handle object, const char *field, size_t length, float *value);
volley_status volley_set(volley_world *world, volley_handle object, const char *field, size_t length, float value);

/* Tuning works as in volley.h. If several kinds of objects have a value with the same name, volley_tuning_at puts the
 * kind in front, as in "Wolf.rest". Such a name can be used for reading and setting as well. */

/* Whether a volley_message was said by a step that failed later. Everything else that the step did has been put back. */
#define VOLLEY_WAS_UNDONE(message) ((message).reserved != 0)

#ifdef __cplusplus
}
#endif
#endif
