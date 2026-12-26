/* Every wrong call must return an error, never crash.
 * Both libraries are tried: the reference with browser/player.vol, and the native one with examples/player.jk and
 * the number of tuning values in it. */
#include "../runtime/include/volley.h"
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define EXPECT(call, want) do { int got = (int)(call); if (got != (int)(want)) { printf("line %d: got %d, wanted %d\n", __LINE__, got, (int)(want)); bad++; } } while (0)
int main(int argc, char **argv) {
    const int native = argc > 2, tunings = native ? atoi(argv[2]) : 6;
    static char src[1 << 16]; int bad = 0; FILE *f = argc > 1 ? fopen(argv[1], "rb") : NULL; if (!f) return 2; size_t n = fread(src, 1, sizeof src, f); fclose(f);
    volley_world *w = NULL; volley_diagnostic why; volley_handle a, b; const volley_move *m; size_t k; float v; uint32_t own; volley_message msg; volley_tuning t;
    EXPECT(volley_world_create(NULL, 4, 60, 8, &w, &why), VOLLEY_BAD_ARGUMENT); EXPECT(volley_world_create(src, n, 0, 8, &w, &why), VOLLEY_BAD_ARGUMENT); EXPECT(volley_world_create(src, n, 60, 8, NULL, &why), VOLLEY_BAD_ARGUMENT);
    EXPECT(volley_world_create("play", 4, 60, 8, &w, NULL), VOLLEY_BAD_CODE); EXPECT(w == NULL, 1); EXPECT(volley_check("\xff\xfe", 2, &why), VOLLEY_BAD_ARGUMENT); EXPECT(volley_check("", 0, &why), VOLLEY_BAD_CODE);
    EXPECT(volley_world_create(src, n, 60, 8, &w, &why), VOLLEY_OK);
    EXPECT(volley_spawn(w, "Nobody", 6, "A", 1, 1, &a), VOLLEY_BAD_ARGUMENT); EXPECT(volley_spawn(w, "Tuning", 6, "A", 1, 1, &a), VOLLEY_BAD_ARGUMENT); EXPECT(volley_spawn(w, "Player", 6, "A", 1, 1, &a), VOLLEY_OK);
    volley_input in = { a, NAN, 0, 0 }; EXPECT(volley_tick(w, &in, 1), VOLLEY_BAD_ARGUMENT); EXPECT(volley_tick(w, NULL, 1), VOLLEY_BAD_ARGUMENT); in.move_x = 1; in.flags = 0xffffffffu; EXPECT(volley_tick(w, &in, 1), VOLLEY_OK); EXPECT(volley_tick(w, NULL, 0), VOLLEY_OK);
    EXPECT(volley_moves(w, &m, &k), VOLLEY_OK); EXPECT(k, 1); EXPECT(volley_moves(w, NULL, &k), VOLLEY_BAD_ARGUMENT);
    EXPECT(volley_set_override(w, a, "jump_speed", 10, INFINITY), VOLLEY_BAD_ARGUMENT); EXPECT(volley_set_override(w, a, "nope", 4, 1), VOLLEY_BAD_ARGUMENT); EXPECT(volley_get_tuning(w, a, "jump_speed", 10, &v, &own), VOLLEY_OK); EXPECT(own, 0);
    EXPECT(volley_tuning_count(w), tunings); EXPECT(volley_tuning_at(w, (size_t)tunings, &t), VOLLEY_BAD_ARGUMENT); EXPECT(volley_tuning_at(w, 1, &t), VOLLEY_OK); EXPECT(strcmp(t.name, "jump_speed") || strcmp(t.type, native ? "a speed" : "Speed"), 0);
    EXPECT(volley_despawn(w, a), VOLLEY_OK); EXPECT(volley_despawn(w, a), VOLLEY_STALE_HANDLE); EXPECT(volley_spawn(w, "Player", 6, "B", 1, 2, &b), VOLLEY_OK); EXPECT(volley_get_tuning(w, a, "jump_speed", 10, &v, &own), VOLLEY_STALE_HANDLE); in.object = a; EXPECT(volley_tick(w, &in, 1), VOLLEY_STALE_HANDLE);
    in.object = (volley_handle){ 4000000000u, 1 }; EXPECT(volley_tick(w, &in, 1), VOLLEY_STALE_HANDLE); in.object = b; EXPECT(volley_tick(w, &in, 1), VOLLEY_OK);
    static char deep[40000]; size_t d = (size_t)snprintf(deep, sizeof deep, "%s", native ? "object X {\nx = " : "play module x\nconst A = "); memset(deep + d, '(', 30000); EXPECT(volley_reload(w, deep, d + 30000, &why), VOLLEY_BAD_CODE); EXPECT(strstr(why.message, "nested too deeply") != NULL, 1);
    static char wide[40000]; d = (size_t)snprintf(wide, sizeof wide, "%s", native ? "object X {\n" : "play module x\nconst "); memset(wide + d, 'a', 30000); EXPECT(volley_reload(w, wide, d + 30000, &why), VOLLEY_BAD_CODE); EXPECT(memchr(why.message, 0, sizeof why.message) != NULL, 1);
    EXPECT(volley_reload(NULL, src, n, &why), VOLLEY_BAD_ARGUMENT); EXPECT(volley_tick(NULL, NULL, 0), VOLLEY_BAD_ARGUMENT); EXPECT(volley_next_message(w, NULL), 0); EXPECT(volley_next_message(NULL, &msg), 0); EXPECT(volley_next_ending(w, NULL), 0); EXPECT(volley_next_ending(NULL, &msg), 0); EXPECT(volley_next_ending(w, &msg), 1); EXPECT(strcmp(msg.text, "dash on A stopped: A is gone"), 0); EXPECT(volley_next_ending(w, &msg), 0); EXPECT(volley_live_tasks(NULL), 0); EXPECT(volley_tick(w, NULL, 0), VOLLEY_OK);
    volley_world_destroy(w); volley_world_destroy(NULL); puts(bad ? "FAILED" : "every wrong call was refused"); return bad != 0;
}
