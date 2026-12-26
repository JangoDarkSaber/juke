/* A whole game in plain C, without any engine: game/gems.volley, played by somebody who only ever presses Space. It
 * prints how the game stands every 200 ticks. native/tests/gems.txt has the same lines from another host.
 * Before that, it makes every wrong call that the functions in volley_native.h can get. */
#include "../native/include/volley_native.h"
#include <inttypes.h>
#include <math.h>
#include <stdio.h>
#include <string.h>
#define EXPECT(call, want) do { long got = (long)(call); if (got != (long)(want)) { fprintf(stderr, "line %d: got %ld, wanted %ld\n", __LINE__, got, (long)(want)); bad++; } } while (0)
#define TEXT(s) (s), strlen(s)

static float number(volley_world *w, volley_handle who, const char *field) {
    float v = NAN;
    volley_get(w, who, TEXT(field), &v);
    return v;
}
static int wrong_calls(const char *src, size_t n) {
    int bad = 0;
    volley_world *w = NULL;
    volley_diagnostic why;
    volley_handle game;
    const volley_event *e;
    const volley_object *o;
    const float *x;
    size_t k;
    float v;
    EXPECT(volley_open(src, n, &(volley_options){ .ticks_per_second = 5000 }, &w, &why), VOLLEY_BAD_ARGUMENT);
    EXPECT(volley_open("object", 6, NULL, &w, &why), VOLLEY_BAD_CODE);
    EXPECT(volley_open(src, n, &(volley_options){ .max_objects = 1 }, &w, &why), VOLLEY_OK);
    EXPECT(volley_spawn(w, TEXT("Game"), TEXT("Game"), 7, &game), VOLLEY_OK);
    EXPECT(volley_spawn(w, TEXT("Gem"), TEXT("Gem"), 7, &game), VOLLEY_BAD_ARGUMENT); /* the level is full */
    EXPECT(volley_get(w, game, TEXT("wave"), NULL), VOLLEY_BAD_ARGUMENT);
    EXPECT(volley_get(w, game, TEXT("waves of water"), &v), VOLLEY_BAD_ARGUMENT);
    EXPECT(volley_get(w, game, TEXT("hero"), &v), VOLLEY_BAD_ARGUMENT); /* a link is not a number */
    EXPECT(volley_get(w, (volley_handle){ 0, 9 }, TEXT("wave"), &v), VOLLEY_STALE_HANDLE);
    EXPECT(volley_set(w, game, TEXT("wave"), INFINITY), VOLLEY_BAD_ARGUMENT);
    EXPECT(volley_set(w, game, TEXT("won"), 0.5f), VOLLEY_BAD_ARGUMENT);
    EXPECT(volley_set(w, game, TEXT("won"), 1), VOLLEY_OK);
    EXPECT(number(w, game, "won"), 1);
    EXPECT(volley_objects(w, TEXT("Game"), &o, &k), VOLLEY_OK);
    EXPECT(k == 1 && o[0].host_id == 7, 1);
    EXPECT(volley_set_host_id(w, game, 8), VOLLEY_OK);
    EXPECT(volley_set_host_id(w, (volley_handle){ 5, 5 }, 8), VOLLEY_STALE_HANDLE);
    EXPECT(volley_objects(w, TEXT("Nobody"), &o, &k), VOLLEY_OK);
    EXPECT(k, 0);
    EXPECT(volley_objects(w, TEXT("Game"), NULL, &k), VOLLEY_BAD_ARGUMENT);
    EXPECT(volley_numbers(w, TEXT("Wolf"), TEXT("foe.body.place.x"), &x, &k), VOLLEY_OK);
    EXPECT(k, 0);
    EXPECT(volley_numbers(w, TEXT("Wolf"), TEXT("foe"), &x, &k), VOLLEY_BAD_ARGUMENT);
    const float *at[3];
    EXPECT(volley_places(w, TEXT("Game"), at, &k), VOLLEY_BAD_ARGUMENT); /* it has no body */
    EXPECT(volley_places(w, TEXT("Wolf"), NULL, &k), VOLLEY_BAD_ARGUMENT);
    EXPECT(volley_places(w, TEXT("Wolf"), at, &k), VOLLEY_OK);
    EXPECT(volley_radii(w, TEXT("Game"), &x, &k), VOLLEY_BAD_ARGUMENT);
    EXPECT(volley_radii(w, TEXT("Wolf"), NULL, &k), VOLLEY_BAD_ARGUMENT);
    EXPECT(volley_radii(w, TEXT("Wolf"), &x, &k), VOLLEY_OK);
    EXPECT(volley_events(w, NULL, &k), VOLLEY_BAD_ARGUMENT);
    /* wolves and archers both have a wind_up, and only the hero has a reload */
    int found = 0;
    for (size_t i = 0; i < volley_tuning_count(w); i++) {
        volley_tuning t;
        EXPECT(volley_tuning_at(w, i, &t), VOLLEY_OK);
        found += !strcmp(t.name, "Wolf.wind_up") + !strcmp(t.name, "Archer.wind_up") + !strcmp(t.name, "reload");
    }
    EXPECT(found, 3);
    uint32_t own;
    EXPECT(volley_get_tuning(w, game, TEXT("Game.waves"), &v, &own), VOLLEY_OK);
    EXPECT(volley_get_tuning(w, game, TEXT("Wolf.wind_up"), &v, &own), VOLLEY_BAD_ARGUMENT);
    EXPECT(volley_set_override(w, game, TEXT("Game.waves"), 3), VOLLEY_OK);
    EXPECT(volley_get_tuning(w, game, TEXT("waves"), &v, &own), VOLLEY_OK);
    EXPECT(v == 3 && own == 1, 1);
    /* a level without room for a hero: the step fails, says so, and nobody was made */
    EXPECT(volley_tick(w, &(volley_input){ game, 0, 0, VOLLEY_JUMP_PRESSED }, 1), VOLLEY_OK);
    EXPECT(volley_events(w, &e, &k), VOLLEY_OK);
    EXPECT(k, 0);
    volley_message m;
    EXPECT(volley_next_message(w, &m), 1);
    EXPECT(strstr(m.text, "Too many objects are in the level") != NULL, 1);
    EXPECT(number(w, game, "playing"), 0);
    volley_world_destroy(w);
    return bad;
}

int main(int argc, char **argv) {
    static char src[1 << 16];
    FILE *f = argc > 1 ? fopen(argv[1], "rb") : NULL;
    if (!f) return 2;
    size_t n = fread(src, 1, sizeof src, f);
    fclose(f);
    if (wrong_calls(src, n)) return 1;

    volley_world *w = NULL;
    volley_diagnostic why;
    volley_handle game;
    if (volley_open(src, n, &(volley_options){ .fast = 1 }, &w, &why)) return fprintf(stderr, "line %u: %s\n", why.line, why.message), 1;
    if (volley_spawn(w, TEXT("Game"), TEXT("Game"), 0, &game)) return 1;
    unsigned cues = 0, alive = 0;
    uint64_t next = 1;
    for (int t = 1; t <= 6000; t++) {
        volley_input in = { game, 0, 0, VOLLEY_ON_GROUND | (number(w, game, "playing") == 0 ? VOLLEY_JUMP_PRESSED : 0) };
        if (volley_tick(w, &in, 1)) return 1;
        const volley_event *e;
        size_t k;
        volley_events(w, &e, &k);
        for (size_t i = 0; i < k; i++) {
            if (e[i].what == VOLLEY_CUE) cues++;
            if (e[i].what == VOLLEY_GONE) { if (!e[i].host_id) return 1; alive--; }
            /* whoever was made and destroyed in the same step cannot get a name any more */
            if (e[i].what == VOLLEY_MADE) { if (volley_set_host_id(w, e[i].object, next++)) return 1; alive++; }
        }
        volley_message m;
        while (volley_next_message(w, &m)) return fprintf(stderr, "%s\n", m.text), 1;
        if (t % 200) continue;
        printf("%d %016" PRIx64 " wave %g score %g best %g cues %u\n", t, volley_state_hash(w), number(w, game, "wave"),
               number(w, game, "score"), number(w, game, "best"), cues);
        size_t all = 0;
        static const char *const KINDS[] = { "Hero", "Wolf", "Archer", "Bolt", "Arrow", "Gem" };
        for (int i = 0; i < 6; i++) { const volley_object *o; volley_objects(w, TEXT(KINDS[i]), &o, &k); all += k; }
        if (all != alive) return fprintf(stderr, "%zu are there, and %u were reported\n", all, alive), 1;
    }
    volley_world_destroy(w);
    return 0;
}
