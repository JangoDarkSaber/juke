/* A host in plain C, without any engine: it plays examples/gems/gems.jk like somebody who only ever presses Space, and
 * prints how the game stands every 200 ticks. recorded-ids-1.txt has the same lines from other hosts. */
#include "../../c_api/include/juke.h"
#include <inttypes.h>
#include <math.h>
#include <stdio.h>
#include <string.h>
#define TEXT(s) (s), strlen(s)

static float number(juke_world *w, juke_handle who, const char *field) {
    float v = NAN;
    juke_get(w, who, TEXT(field), &v);
    return v;
}
int main(int argc, char **argv) {
    static char src[1 << 16];
    FILE *f = argc > 1 ? fopen(argv[1], "rb") : NULL;
    if (!f) return 2;
    size_t n = fread(src, 1, sizeof src, f);
    fclose(f);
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
