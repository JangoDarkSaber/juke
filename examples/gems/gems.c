/* A whole game in plain C, without any engine: examples/gems/gems.jk, played by somebody who only ever presses Space. It
 * prints how the game stands every 200 ticks. recorded.txt has the same lines from another host.
 * Before that, it makes every wrong call that the functions in juke.h can get. */
#include "../../c_api/include/juke.h"
#include <inttypes.h>
#include <math.h>
#include <stdio.h>
#include <string.h>
#define EXPECT(call, want) do { long got = (long)(call); if (got != (long)(want)) { fprintf(stderr, "line %d: got %ld, wanted %ld\n", __LINE__, got, (long)(want)); bad++; } } while (0)
#define TEXT(s) (s), strlen(s)

static float number(juke_world *w, juke_handle who, const char *field) {
    float v = NAN;
    juke_get(w, who, TEXT(field), &v);
    return v;
}
static int wrong_calls(const char *src, size_t n) {
    int bad = 0;
    juke_world *w = NULL;
    juke_diagnostic why;
    juke_handle game;
    const juke_event *e;
    const juke_object *o;
    const float *x;
    size_t k;
    float v;
    EXPECT(juke_open(src, n, &(juke_options){ .ticks_per_second = 5000 }, &w, &why), JUKE_BAD_ARGUMENT);
    EXPECT(juke_open("object", 6, NULL, &w, &why), JUKE_BAD_CODE);
    EXPECT(juke_open(src, n, &(juke_options){ .max_objects = 1 }, &w, &why), JUKE_OK);
    EXPECT(juke_spawn(w, TEXT("Game"), TEXT("Game"), 7, &game), JUKE_OK);
    EXPECT(juke_spawn(w, TEXT("Gem"), TEXT("Gem"), 7, &game), JUKE_BAD_ARGUMENT); /* the level is full */
    EXPECT(juke_get(w, game, TEXT("wave"), NULL), JUKE_BAD_ARGUMENT);
    EXPECT(juke_get(w, game, TEXT("waves of water"), &v), JUKE_BAD_ARGUMENT);
    EXPECT(juke_get(w, game, TEXT("hero"), &v), JUKE_BAD_ARGUMENT); /* a link is not a number */
    EXPECT(juke_get(w, (juke_handle){ 0, 9 }, TEXT("wave"), &v), JUKE_STALE_HANDLE);
    EXPECT(juke_set(w, game, TEXT("wave"), INFINITY), JUKE_BAD_ARGUMENT);
    EXPECT(juke_set(w, game, TEXT("won"), 0.5f), JUKE_BAD_ARGUMENT);
    EXPECT(juke_set(w, game, TEXT("won"), 1), JUKE_OK);
    EXPECT(number(w, game, "won"), 1);
    EXPECT(juke_objects(w, TEXT("Game"), &o, &k), JUKE_OK);
    EXPECT(k == 1 && o[0].host_id == 7, 1);
    EXPECT(juke_set_host_id(w, game, 8), JUKE_OK);
    EXPECT(juke_set_host_id(w, (juke_handle){ 5, 5 }, 8), JUKE_STALE_HANDLE);
    EXPECT(juke_objects(w, TEXT("Nobody"), &o, &k), JUKE_OK);
    EXPECT(k, 0);
    EXPECT(juke_objects(w, TEXT("Game"), NULL, &k), JUKE_BAD_ARGUMENT);
    EXPECT(juke_numbers(w, TEXT("Wolf"), TEXT("foe.body.place.x"), &x, &k), JUKE_OK);
    EXPECT(k, 0);
    EXPECT(juke_numbers(w, TEXT("Wolf"), TEXT("foe"), &x, &k), JUKE_BAD_ARGUMENT);
    const float *at[3];
    EXPECT(juke_places(w, TEXT("Game"), at, &k), JUKE_BAD_ARGUMENT); /* it has no body */
    EXPECT(juke_places(w, TEXT("Wolf"), NULL, &k), JUKE_BAD_ARGUMENT);
    EXPECT(juke_places(w, TEXT("Wolf"), at, &k), JUKE_OK);
    EXPECT(juke_radii(w, TEXT("Game"), &x, &k), JUKE_BAD_ARGUMENT);
    EXPECT(juke_radii(w, TEXT("Wolf"), NULL, &k), JUKE_BAD_ARGUMENT);
    EXPECT(juke_radii(w, TEXT("Wolf"), &x, &k), JUKE_OK);
    EXPECT(juke_events(w, NULL, &k), JUKE_BAD_ARGUMENT);
    /* wolves and archers both have a wind_up, and only the hero has a reload */
    int found = 0;
    for (size_t i = 0; i < juke_tuning_count(w); i++) {
        juke_tuning t;
        EXPECT(juke_tuning_at(w, i, &t), JUKE_OK);
        found += !strcmp(t.name, "Wolf.wind_up") + !strcmp(t.name, "Archer.wind_up") + !strcmp(t.name, "reload");
    }
    EXPECT(found, 3);
    uint32_t own;
    EXPECT(juke_get_tuning(w, game, TEXT("Game.waves"), &v, &own), JUKE_OK);
    EXPECT(juke_get_tuning(w, game, TEXT("Wolf.wind_up"), &v, &own), JUKE_BAD_ARGUMENT);
    EXPECT(juke_set_override(w, game, TEXT("Game.waves"), 3), JUKE_OK);
    EXPECT(juke_get_tuning(w, game, TEXT("waves"), &v, &own), JUKE_OK);
    EXPECT(v == 3 && own == 1, 1);
    /* a level without room for a hero: the step fails, says so, and nobody was made */
    EXPECT(juke_tick(w, &(juke_input){ game, 0, 0, JUKE_JUMP_PRESSED }, 1), JUKE_OK);
    EXPECT(juke_events(w, &e, &k), JUKE_OK);
    EXPECT(k, 0);
    juke_message m;
    EXPECT(juke_next_message(w, &m), 1);
    EXPECT(strstr(m.text, "Too many objects are in the level") != NULL, 1);
    EXPECT(number(w, game, "playing"), 0);
    juke_world_destroy(w);
    return bad;
}

/* Lists of numbers and of parts, read and filled from outside. */
static int lists(void) {
    int bad = 0;
    const char *src = "part Dot { x = 1m\n seen = true\n who: Page? }\nobject Page {\n dots: list of Dot\n marks: list of number\n n = 0\n"
                      " on update { n = 0\n for each d in dots { n += d.x / 1m\n marks.add(n) } }\n}";
    juke_world *w = NULL;
    juke_diagnostic why;
    juke_handle page;
    const float *x, new[3] = { 1, 2, 4 };
    size_t k;
    EXPECT(juke_open(src, strlen(src), NULL, &w, &why), JUKE_OK);
    EXPECT(juke_spawn(w, TEXT("Page"), TEXT("Page"), 0, &page), JUKE_OK);
    EXPECT(juke_list(w, page, TEXT("dots.x"), &x, &k), JUKE_OK);
    EXPECT(k, 0);
    EXPECT(juke_set_list(w, page, TEXT("dots.x"), new, 3), JUKE_OK);
    EXPECT(juke_tick(w, NULL, 0), JUKE_OK);
    EXPECT(juke_list(w, page, TEXT("marks"), &x, &k), JUKE_OK);
    EXPECT(k == 3 && x[0] == 1 && x[1] == 3 && x[2] == 7, 1);
    EXPECT(juke_list(w, page, TEXT("dots"), &x, &k), JUKE_BAD_ARGUMENT); /* one of its fields has to be named */
    EXPECT(juke_list(w, page, TEXT("dots.seen"), &x, &k), JUKE_BAD_ARGUMENT); /* not a number */
    EXPECT(juke_list(w, page, TEXT("dots.who"), &x, &k), JUKE_BAD_ARGUMENT);
    EXPECT(juke_list(w, page, TEXT("dots.y"), &x, &k), JUKE_BAD_ARGUMENT);
    EXPECT(juke_list(w, page, TEXT("n"), &x, &k), JUKE_BAD_ARGUMENT);
    EXPECT(juke_list(w, page, TEXT("dots.x"), NULL, &k), JUKE_BAD_ARGUMENT);
    EXPECT(juke_list(w, page, NULL, 3, &x, &k), JUKE_BAD_ARGUMENT);
    EXPECT(juke_list(NULL, page, TEXT("dots.x"), &x, &k), JUKE_BAD_ARGUMENT);
    EXPECT(juke_list(w, (juke_handle){ 7, 7 }, TEXT("dots.x"), &x, &k), JUKE_STALE_HANDLE);
    EXPECT(juke_set_list(w, (juke_handle){ 7, 7 }, TEXT("dots.x"), new, 3), JUKE_STALE_HANDLE);
    EXPECT(juke_set_list(w, page, TEXT("dots.seen"), new, 3), JUKE_BAD_ARGUMENT);
    EXPECT(juke_set_list(w, page, TEXT("dots.x"), NULL, 3), JUKE_BAD_ARGUMENT);
    EXPECT(juke_set_list(w, page, TEXT("dots.x"), new, (size_t)1 << 40), JUKE_BAD_ARGUMENT);
    EXPECT(juke_set_list(w, page, TEXT("marks"), NULL, 0), JUKE_OK);
    EXPECT(juke_list(w, page, TEXT("marks"), &x, &k), JUKE_OK);
    EXPECT(k, 0);
    juke_world_destroy(w);
    return bad;
}
int main(int argc, char **argv) {
    static char src[1 << 16];
    FILE *f = argc > 1 ? fopen(argv[1], "rb") : NULL;
    if (!f) return 2;
    size_t n = fread(src, 1, sizeof src, f);
    fclose(f);
    if (wrong_calls(src, n) || lists()) return 1;

    juke_world *w = NULL;
    juke_diagnostic why;
    juke_handle game;
    if (juke_open(src, n, &(juke_options){ .fast = 1 }, &w, &why)) return fprintf(stderr, "line %u: %s\n", why.line, why.message), 1;
    if (juke_spawn(w, TEXT("Game"), TEXT("Game"), 0, &game)) return 1;
    unsigned cues = 0, alive = 0;
    uint64_t next = 1;
    for (int t = 1; t <= 6000; t++) {
        juke_input in = { game, 0, 0, JUKE_ON_GROUND | (number(w, game, "playing") == 0 ? JUKE_JUMP_PRESSED : 0) };
        if (juke_tick(w, &in, 1)) return 1;
        const juke_event *e;
        size_t k;
        juke_events(w, &e, &k);
        for (size_t i = 0; i < k; i++) {
            if (e[i].what == JUKE_CUE) cues++;
            if (e[i].what == JUKE_GONE) { if (!e[i].host_id) return 1; alive--; }
            /* whoever was made and destroyed in the same step cannot get a name any more */
            if (e[i].what == JUKE_MADE) { if (juke_set_host_id(w, e[i].object, next++)) return 1; alive++; }
        }
        juke_message m;
        while (juke_next_message(w, &m)) return fprintf(stderr, "%s\n", m.text), 1;
        if (t % 200) continue;
        printf("%d %016" PRIx64 " wave %g score %g best %g cues %u\n", t, juke_state_hash(w), number(w, game, "wave"),
               number(w, game, "score"), number(w, game, "best"), cues);
        size_t all = 0;
        static const char *const KINDS[] = { "Hero", "Wolf", "Archer", "Bolt", "Arrow", "Gem" };
        for (int i = 0; i < 6; i++) { const juke_object *o; juke_objects(w, TEXT(KINDS[i]), &o, &k); all += k; }
        if (all != alive) return fprintf(stderr, "%zu are there, and %u were reported\n", all, alive), 1;
    }
    juke_world_destroy(w);
    return 0;
}
