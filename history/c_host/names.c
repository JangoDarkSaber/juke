/* Juke was called Volley until December 2026. A program that was written for the old names has to go on working when it
 * is linked with the new library: this one uses all of the old names that c_host/misuse.c does not, and mixes them with
 * the new ones in the same world. */
#include "../../c_api/include/juke.h"
#include "../runtime/include/volley_native.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define SAME(type) _Static_assert(sizeof(juke_##type) == sizeof(volley_##type) && _Alignof(juke_##type) == _Alignof(volley_##type), #type)
#define AT(type, a, b) _Static_assert(offsetof(juke_##type, a) == offsetof(volley_##type, b), #type "." #a)
SAME(status); SAME(handle); SAME(diagnostic); SAME(input); SAME(move); SAME(message); SAME(tuning); SAME(options); SAME(event); SAME(object);
AT(handle, generation, generation); AT(diagnostic, message, message); AT(diagnostic, field, field); AT(diagnostic, task, task); AT(diagnostic, owner, owner);
AT(input, move_x, move_x); AT(input, move_y, move_y); AT(input, flags, flags); AT(move, host_id, host_id); AT(move, dx, dx); AT(move, dy, dy); AT(move, dz, dz);
AT(message, is_fault, is_fault); AT(message, was_undone, reserved); AT(message, tick, tick); AT(message, text, text); AT(tuning, type, type); AT(tuning, default_value, default_value);
AT(options, max_tasks, max_tasks); AT(options, max_objects, max_objects); AT(options, fast, fast); AT(object, host_id, host_id);
AT(event, what, what); AT(event, object, object); AT(event, host_id, host_id); AT(event, text, text);
_Static_assert((int)JUKE_OK == VOLLEY_OK && (int)JUKE_BAD_ARGUMENT == VOLLEY_BAD_ARGUMENT && (int)JUKE_BAD_CODE == VOLLEY_BAD_CODE && (int)JUKE_REFUSED == VOLLEY_REFUSED, "status");
_Static_assert((int)JUKE_STALE_HANDLE == VOLLEY_STALE_HANDLE && (int)JUKE_INTERNAL == VOLLEY_INTERNAL && JUKE_ABI_VERSION == VOLLEY_ABI_VERSION, "status");
_Static_assert((int)JUKE_ON_GROUND == VOLLEY_ON_GROUND && (int)JUKE_JUMP_PRESSED == VOLLEY_JUMP_PRESSED && (int)JUKE_DASH_PRESSED == VOLLEY_DASH_PRESSED, "flags");
_Static_assert((int)JUKE_MADE == VOLLEY_MADE && (int)JUKE_GONE == VOLLEY_GONE && (int)JUKE_CUE == VOLLEY_CUE, "events");
#define TEXT(s) s, strlen(s)
#define NEED(x) do { if (!(x)) { printf("line %d: %s\n", __LINE__, #x); return 1; } } while (0)

int main(int argc, char **argv) {
    static char src[1 << 20];
    FILE *f = argc > 1 ? fopen(argv[1], "rb") : NULL;
    NEED(f);
    const size_t n = fread(src, 1, sizeof src, f);
    volley_world *old = NULL;
    volley_diagnostic why;
    volley_handle game;
    NEED(volley_abi_version() == juke_abi_version());
    NEED(volley_open(src, n, &(volley_options){ .max_objects = 500 }, &old, &why) == VOLLEY_OK);
    juke_world *new = (juke_world *)old; /* the same world, whatever it is called */
    NEED(volley_spawn(old, TEXT("Game"), TEXT("Game"), 0, &game) == VOLLEY_OK);
    const juke_handle same = { game.slot, game.generation };
    size_t made = 0, k, k2;
    for (int t = 0; t < 600; t++) {
        float playing = 9, again = 8;
        NEED(volley_get(old, game, TEXT("playing"), &playing) == VOLLEY_OK && juke_get(new, same, TEXT("playing"), &again) == JUKE_OK && playing == again);
        const uint32_t keys = VOLLEY_ON_GROUND | (playing ? 0 : VOLLEY_JUMP_PRESSED);
        if (t % 2) NEED(volley_tick(old, &(volley_input){ game, 0, 0, keys }, 1) == VOLLEY_OK);
        else NEED(juke_tick(new, &(juke_input){ same, 0, 0, keys }, 1) == JUKE_OK);
        const volley_event *e;
        NEED(volley_events(old, &e, &k) == VOLLEY_OK);
        for (size_t i = 0; i < k; i++)
            if (e[i].what == VOLLEY_MADE) NEED(volley_set_host_id(old, e[i].object, ++made) == VOLLEY_OK);
    }
    NEED(made > 10 && volley_state_hash(old) == juke_state_hash(new) && volley_live_tasks(old) == juke_live_tasks(new));
    const volley_object *o; const juke_object *p; const float *a, *b, *at[3], *too[3];
    NEED(volley_objects(old, TEXT("Gem"), &o, &k) == VOLLEY_OK && k && o[0].host_id);
    const uint64_t first = o[0].host_id;
    NEED(juke_objects(new, TEXT("Gem"), &p, &k2) == JUKE_OK && k == k2 && p[0].host_id == first);
    NEED(volley_places(old, TEXT("Gem"), at, &k) == VOLLEY_OK && juke_places(new, TEXT("Gem"), too, &k2) == JUKE_OK && k == k2 && at[0] == too[0] && at[2] == too[2]);
    NEED(volley_radii(old, TEXT("Gem"), &a, &k) == VOLLEY_OK && juke_radii(new, TEXT("Gem"), &b, &k2) == JUKE_OK && a == b && a[0] == 0.35f);
    NEED(volley_numbers(old, TEXT("Gem"), TEXT("body.place.x"), &a, &k) == VOLLEY_OK && a == at[0]);
    float v;
    NEED(volley_set(old, game, TEXT("score"), 77) == VOLLEY_OK && juke_get(new, same, TEXT("score"), &v) == JUKE_OK && v == 77);
    volley_message m;
    NEED(!volley_next_message(old, &m));
    volley_world_destroy(old);
    puts("A program with the old names and one with the new ones share a world.");
    return 0;
}
