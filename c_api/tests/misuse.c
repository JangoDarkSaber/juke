/* Every wrong call must return an error, never crash. All of c_api/include/juke.h, with the files of two examples:
 * misuse examples/player.jk examples/gems/gems.jk
 * history/c_host/misuse.c makes the first part of these calls to the library under its old names. */
#include "../include/juke.h"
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
/* What every host needs: opening a world, one object, ticks, tuning, live edits and messages. */
static int one_player(const char *src, size_t n) {
    int bad = 0;
    juke_world *w = NULL;
    juke_diagnostic why;
    juke_handle a, b;
    const juke_move *m;
    juke_message msg;
    juke_tuning t;
    size_t k;
    float v;
    uint32_t own;
    EXPECT(juke_world_create(NULL, 4, 60, 8, &w, &why), JUKE_BAD_ARGUMENT);
    EXPECT(juke_world_create(src, n, 0, 8, &w, &why), JUKE_BAD_ARGUMENT);
    EXPECT(juke_world_create(src, n, 60, 8, NULL, &why), JUKE_BAD_ARGUMENT);
    EXPECT(juke_world_create("part", 4, 60, 8, &w, NULL), JUKE_BAD_CODE);
    EXPECT(w == NULL, 1);
    EXPECT(juke_check("\xff\xfe", 2, &why), JUKE_BAD_ARGUMENT);
    EXPECT(juke_check("", 0, &why), JUKE_BAD_CODE);
    EXPECT(juke_world_create(src, n, 60, 8, &w, &why), JUKE_OK);
    EXPECT(juke_spawn(w, TEXT("Nobody"), TEXT("A"), 1, &a), JUKE_BAD_ARGUMENT);
    EXPECT(juke_spawn(w, TEXT("tuning"), TEXT("A"), 1, &a), JUKE_BAD_ARGUMENT);
    EXPECT(juke_spawn(w, TEXT("Player"), TEXT("A"), 1, &a), JUKE_OK);
    juke_input in = { a, NAN, 0, 0 };
    EXPECT(juke_tick(w, &in, 1), JUKE_BAD_ARGUMENT);
    EXPECT(juke_tick(w, NULL, 1), JUKE_BAD_ARGUMENT);
    in.move_x = 1;
    in.flags = 0xffffffffu;
    EXPECT(juke_tick(w, &in, 1), JUKE_OK);
    EXPECT(juke_tick(w, NULL, 0), JUKE_OK);
    EXPECT(juke_moves(w, &m, &k), JUKE_OK);
    EXPECT(k, 1);
    EXPECT(juke_moves(w, NULL, &k), JUKE_BAD_ARGUMENT);
    EXPECT(juke_set_override(w, a, TEXT("jump_speed"), INFINITY), JUKE_BAD_ARGUMENT);
    EXPECT(juke_set_override(w, a, TEXT("nope"), 1), JUKE_BAD_ARGUMENT);
    EXPECT(juke_get_tuning(w, a, TEXT("jump_speed"), &v, &own), JUKE_OK);
    EXPECT(own, 0);
    EXPECT(juke_tuning_count(w), 7);
    EXPECT(juke_tuning_at(w, 7, &t), JUKE_BAD_ARGUMENT);
    EXPECT(juke_tuning_at(w, 1, &t), JUKE_OK);
    EXPECT(strcmp(t.name, "jump_speed") || strcmp(t.type, "a speed"), 0);
    EXPECT(juke_despawn(w, a), JUKE_OK);
    EXPECT(juke_despawn(w, a), JUKE_STALE_HANDLE);
    EXPECT(juke_spawn(w, TEXT("Player"), TEXT("B"), 2, &b), JUKE_OK);
    EXPECT(juke_get_tuning(w, a, TEXT("jump_speed"), &v, &own), JUKE_STALE_HANDLE);
    in.object = a;
    EXPECT(juke_tick(w, &in, 1), JUKE_STALE_HANDLE);
    in.object = (juke_handle){ 4000000000u, 1 };
    EXPECT(juke_tick(w, &in, 1), JUKE_STALE_HANDLE);
    in.object = b;
    EXPECT(juke_tick(w, &in, 1), JUKE_OK);
    static char deep[40000];
    size_t d = (size_t)snprintf(deep, sizeof deep, "object X {\nx = ");
    memset(deep + d, '(', 30000);
    EXPECT(juke_reload(w, deep, d + 30000, &why), JUKE_BAD_CODE);
    EXPECT(strstr(why.message, "nested too deeply") != NULL, 1);
    static char wide[40000];
    d = (size_t)snprintf(wide, sizeof wide, "object X {\n");
    memset(wide + d, 'a', 30000);
    EXPECT(juke_reload(w, wide, d + 30000, &why), JUKE_BAD_CODE);
    EXPECT(memchr(why.message, 0, sizeof why.message) != NULL, 1);
    EXPECT(juke_reload(NULL, src, n, &why), JUKE_BAD_ARGUMENT);
    EXPECT(juke_tick(NULL, NULL, 0), JUKE_BAD_ARGUMENT);
    EXPECT(juke_next_message(w, NULL), 0);
    EXPECT(juke_next_message(NULL, &msg), 0);
    EXPECT(juke_next_ending(w, NULL), 0);
    EXPECT(juke_next_ending(NULL, &msg), 0);
    EXPECT(juke_next_ending(w, &msg), 1);
    EXPECT(strcmp(msg.text, "dash on A stopped: A is gone"), 0);
    EXPECT(juke_next_ending(w, &msg), 0);
    EXPECT(juke_live_tasks(NULL), 0);
    EXPECT(juke_tick(w, NULL, 0), JUKE_OK);
    juke_world_destroy(w);
    juke_world_destroy(NULL);
    return bad;
}
/* What a whole game needs: objects that it makes and destroys, events, and reading what is there. */
static int whole_game(const char *src, size_t n) {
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
/* A game in three files, and one that nobody names. */
#define FILE_OF(name, text) { name, strlen(name), text, strlen(text) }
static int several_files(void) {
    int bad = 0;
    juke_world *w = NULL;
    juke_diagnostic why;
    juke_message msg;
    juke_handle wolf, game;
    size_t which = 9;
    char name[16];
    static const char wolf_old[] = "use game\nobject Wolf {\n  bites = 0\n  sad = 0\n  on update { bites += 1 }\n}\n";
    static const char wolf_new[] = "use game\nobject Wolf {\n  bites = 0\n  sad = 0\n  on update { bites += 10 }\n}\n";
    static const char wolf_wrong[] = "use game\nobject Wolf {\n  bites = 0\n  sad = 0\n  on update { bites += 1s }\n}\n";
    static const char wolf_other[] = "use game\nobject Wolf {\n  bites = 0\n  sad = 0s\n  on update { bites += 1 }\n}\n";
    static const char wolf_fails[] = "use game\nobject Wolf {\n  bites = 0\n  sad = 0\n  all: list of number\n  on update {\n    all.resize(-1)\n  }\n}\n";
    static const char main_file[] = "use wolf // here\nobject Game { on update { } }\n";
    juke_file files[] = { FILE_OF("game.jk", main_file), FILE_OF("notes.jk", "nobody names this"), FILE_OF("wolf.jk", wolf_old) };
    EXPECT(juke_check_files(files, 3, &which, &why), JUKE_OK);
    EXPECT(juke_check_files(files, 3, NULL, NULL), JUKE_OK);
    EXPECT(juke_check_files(files, 2, &which, &why), JUKE_BAD_CODE);
    EXPECT(which == 0 && why.line == 1 && !strcmp(why.message, "there is no file called wolf.jk"), 1);
    EXPECT(juke_check_files(files, 0, &which, &why), JUKE_BAD_ARGUMENT);
    EXPECT(juke_check_files(NULL, 1, &which, &why), JUKE_BAD_ARGUMENT);
    juke_file broken[] = { files[0], { NULL, 3, wolf_old, 3 } };
    EXPECT(juke_check_files(broken, 2, &which, &why), JUKE_BAD_ARGUMENT);
    broken[1] = (juke_file){ "\xff.jk", 4, wolf_old, 3 };
    EXPECT(juke_check_files(broken, 2, &which, &why), JUKE_BAD_ARGUMENT);
    EXPECT(juke_open_files(files, 3, NULL, NULL, &which, &why), JUKE_BAD_ARGUMENT);
    EXPECT(juke_open_files(files, 2, NULL, &w, &which, &why), JUKE_BAD_CODE);
    EXPECT(juke_open_files(NULL, 3, NULL, &w, &which, &why), JUKE_BAD_ARGUMENT);
    EXPECT(w == NULL, 1);
    EXPECT(juke_open_files(files, 3, NULL, &w, &which, &why), JUKE_OK);
    EXPECT(juke_spawn(w, TEXT("Game"), TEXT("Game"), 1, &game), JUKE_OK);
    EXPECT(juke_spawn(w, TEXT("Wolf"), TEXT("Wolf"), 2, &wolf), JUKE_OK);
    EXPECT(juke_tick(w, NULL, 0), JUKE_OK);
    files[2] = (juke_file)FILE_OF("wolf.jk", wolf_new);
    EXPECT(juke_reload_files(w, files, 3, &which, &why), JUKE_OK);
    EXPECT(juke_tick(w, NULL, 0), JUKE_OK);
    EXPECT(number(w, wolf, "bites"), 11);
    files[2] = (juke_file)FILE_OF("wolf.jk", wolf_wrong);
    which = 9;
    EXPECT(juke_reload_files(w, files, 3, &which, &why), JUKE_BAD_CODE);
    EXPECT(which == 2 && why.line == 5, 1);
    files[2] = (juke_file)FILE_OF("wolf.jk", wolf_other);
    which = 9;
    EXPECT(juke_reload_files(w, files, 3, &which, &why), JUKE_REFUSED); /* a field with another type */
    EXPECT(which == 2 && why.line == 4, 1);
    EXPECT(juke_reload_files(w, NULL, 3, &which, &why), JUKE_BAD_ARGUMENT);
    EXPECT(juke_reload_files(NULL, files, 3, &which, &why), JUKE_BAD_ARGUMENT);
    EXPECT(juke_tick(w, NULL, 0), JUKE_OK);
    EXPECT(number(w, wolf, "bites"), 21); /* the old code goes on */
    files[2] = (juke_file)FILE_OF("wolf.jk", wolf_fails);
    EXPECT(juke_reload_files(w, files, 3, NULL, NULL), JUKE_OK);
    EXPECT(juke_tick(w, NULL, 0), JUKE_OK);
    EXPECT(juke_next_message(w, &msg), 1);
    EXPECT(strcmp(msg.text, "Wolf.update stopped at line 7 of wolf.jk: A list cannot be this long"), 0);
    juke_world_destroy(w);
    /* two objects of the same name. Every kind is found by the name that the main file has for it */
    static const char doors[] = "use town\nuse dungeon with Door as DungeonDoor\nobject Game { }\n";
    static const char swapped[] = "use town with Door as DungeonDoor\nuse dungeon\nobject Game { }\n";
    juke_file house[] = { FILE_OF("game.jk", doors), FILE_OF("town.jk", "object Door { n = 1 }"), FILE_OF("dungeon.jk", "object Door { n = 2 }") };
    juke_handle town, dungeon;
    EXPECT(juke_open_files(house, 3, NULL, &w, &which, &why), JUKE_OK);
    EXPECT(juke_reload_files(w, house, 3, &which, &why), JUKE_OK);
    house[0] = (juke_file)FILE_OF("game.jk", swapped);
    which = 9;
    EXPECT(juke_reload_files(w, house, 3, &which, &why), JUKE_REFUSED); /* nobody is there yet, and it is refused all the same */
    EXPECT(which == 0 && why.line == 1 && !strcmp(why.field, "DungeonDoor") && strstr(why.message, "is Door in dungeon.jk") != NULL, 1);
    EXPECT(juke_spawn(w, TEXT("Door"), TEXT("gate"), 1, &town), JUKE_OK);
    EXPECT(juke_spawn(w, TEXT("DungeonDoor"), TEXT("gate"), 2, &dungeon), JUKE_OK);
    EXPECT(juke_spawn(w, TEXT("TownDoor"), TEXT("gate"), 3, &dungeon), JUKE_BAD_ARGUMENT);
    EXPECT(number(w, town, "n") * 10 + number(w, dungeon, "n"), 12);
    juke_world_destroy(w);
    /* A game that begins as one text without a name and comes from files later. Two of those have a door, and the one from the
     * beginning could be either, also after an edit without any. With one of them, it is certain, and stays so */
    static const char built_in[] = "object Door { n = 5 }\nobject Game { }\n", empty[] = "object Game { }\n";
    house[0] = (juke_file)FILE_OF("game.jk", doors);
    juke_file one[] = { FILE_OF("game.jk", "use town\nobject Game { }\n"), house[1] };
    EXPECT(juke_open(TEXT(built_in), NULL, &w, &why), JUKE_OK);
    EXPECT(juke_reload(w, TEXT(empty), &why), JUKE_OK);
    EXPECT(juke_reload_files(w, house, 3, &which, &why), JUKE_REFUSED);
    EXPECT(which == 1 && why.line == 1 && !strcmp(why.field, "Door") && strstr(why.message, "is Door in a file without a name") != NULL, 1);
    EXPECT(juke_reload_files(w, one, 2, &which, &why), JUKE_OK);
    EXPECT(juke_reload_files(w, house, 3, &which, &why), JUKE_OK);
    /* and back to the text, in which it could be either as well */
    EXPECT(juke_reload(w, TEXT(built_in), &why), JUKE_REFUSED);
    EXPECT(why.line == 1 && !strcmp(why.field, "Door") && strstr(why.message, "is Door in town.jk") != NULL, 1);
    EXPECT(juke_spawn(w, TEXT("Door"), TEXT("gate"), 1, &town), JUKE_OK);
    EXPECT(number(w, town, "n"), 1);
    juke_world_destroy(w);
    /* a path of 500 letters. A message has no room for it and ends in time, and `which` says which file it is */
    char path[504], far_name[512], far_game[600];
    for (int i = 0; i < 500; i++) path[i] = i % 41 == 40 ? '/' : 'f';
    path[500] = 0;
    snprintf(far_name, sizeof far_name, "%s.jk", path);
    snprintf(far_game, sizeof far_game, "use %s with Door as FarDoor\nobject Game { }\n", path);
    juke_file far[] = { FILE_OF("game.jk", far_game), FILE_OF(far_name, "object Door { n = 3 }") };
    EXPECT(juke_open_files(far, 2, NULL, &w, &which, &why), JUKE_OK);
    EXPECT(juke_spawn(w, TEXT("FarDoor"), TEXT("gate"), 1, &town), JUKE_OK);
    EXPECT(number(w, town, "n"), 3);
    far[1] = (juke_file)FILE_OF(far_name, "object Door { n = 3s }");
    EXPECT(juke_reload_files(w, far, 2, &which, &why), JUKE_REFUSED);
    EXPECT(which == 1 && why.line == 1 && !strncmp(why.message, "FarDoor.n changed from", 22), 1);
    far[1] = (juke_file)FILE_OF(far_name, "object Gate { n = 3 }");
    EXPECT(juke_reload_files(w, far, 2, &which, &why), JUKE_BAD_CODE);
    EXPECT(which == 0 && !strncmp(why.message, "there is no Door in fff", 23) && strlen(why.message) == sizeof why.message - 1, 1);
    juke_world_destroy(w);
    EXPECT(juke_use_at(TEXT(main_file), 0, name, sizeof name), JUKE_OK);
    EXPECT(strcmp(name, "wolf.jk"), 0);
    EXPECT(juke_use_at(TEXT(main_file), 1, name, sizeof name), JUKE_BAD_ARGUMENT);
    EXPECT(juke_use_at(TEXT(main_file), 0, name, 7), JUKE_BAD_ARGUMENT);
    EXPECT(juke_use_at(TEXT(main_file), 0, name, 8), JUKE_OK);
    EXPECT(juke_use_at(TEXT(main_file), 0, NULL, 8), JUKE_BAD_ARGUMENT);
    EXPECT(juke_use_at(NULL, 4, 0, name, 8), JUKE_BAD_ARGUMENT);
    return bad;
}
/* A game with a library that needs another one. A host can hand over every file that it has, in any order behind the main file, or
 * ask from there on which ones it needs. Both are the same game. */
static size_t place_of(const juke_file *files, size_t count, const char *name) {
    size_t i = 0;
    while (i < count && strcmp(files[i].name, name)) i++;
    return i;
}
static int libraries(void) {
    int bad = 0;
    juke_world *w = NULL, *other = NULL;
    juke_diagnostic why;
    juke_handle farm, cloud;
    size_t which = 99;
    char name[64];
    static const char farm_jk[] = "use library weather with Cloud as RainCloud\nobject Farm {\n  wet: Wet\n  on update { wet.dry() }\n}\nobject Cloud { n = 7 }\n";
    static const char weather[] = "use clouds\nuse library wind\npart Wet {\n  water = 3\n  wind: Wind\n  function dry() { water -= wind.force }\n}\n";
    static const char clouds[] = "use main\nobject Cloud {\n  on update {\n    for each wet in all(Wet) { wet.water += 10 }\n  }\n}\n";
    static const char wind[] = "use more/gusts\npart Wind { force = 1 }\n", gusts[] = "part Gust { n = 1 }\n";
    juke_file files[] = {
        FILE_OF("farm.jk", farm_jk), FILE_OF("libraries/wind/more/gusts.jk", gusts), FILE_OF("notes.jk", "nobody names this"),
        FILE_OF("libraries/weather/clouds.jk", clouds), FILE_OF("libraries/wind/main.jk", wind), FILE_OF("clouds.jk", "nor this"),
        FILE_OF("libraries/weather/main.jk", weather)
    };
    enum { N = sizeof files / sizeof *files };
    /* looking for them one after the other: 5 of the 7 are needed */
    juke_file found[N] = { files[0] };
    size_t n = 1;
    for (size_t at = 0; at < n; at++) {
        for (size_t i = 0; juke_file_use_at(&found[at], i, name, sizeof name) == JUKE_OK; i++) {
            size_t k = place_of(files, N, name);
            EXPECT(k < N, 1);
            if (place_of(found, n, name) == n && k < N) found[n++] = files[k];
        }
    }
    EXPECT(n, 5);
    static const char *const order[] = { "farm.jk", "libraries/weather/main.jk", "libraries/weather/clouds.jk", "libraries/wind/main.jk", "libraries/wind/more/gusts.jk" };
    for (size_t i = 0; i < n && i < 5; i++) EXPECT(strcmp(found[i].name, order[i]), 0);
    EXPECT(juke_open_files(files, N, NULL, &w, &which, &why), JUKE_OK);
    EXPECT(juke_open_files(found, n, NULL, &other, &which, &why), JUKE_OK);
    for (int i = 0; i < 2; i++) {
        juke_world *one = i ? other : w;
        /* an object that the library keeps to itself has a name for the host all the same, and here it is the one from the main file */
        EXPECT(juke_spawn(one, TEXT("Farm"), TEXT("Farm"), 1, &farm), JUKE_OK);
        EXPECT(juke_spawn(one, TEXT("RainCloud"), TEXT("cloud"), 2, &cloud), JUKE_OK);
        for (int t = 0; t < 4; t++) EXPECT(juke_tick(one, NULL, 0), JUKE_OK);
        EXPECT(number(one, farm, "wet.water"), 39);
    }
    EXPECT(juke_state_hash(w) == juke_state_hash(other), 1);
    juke_world_destroy(other);
    /* without one of them, the message is about the file that names it */
    found[3] = (juke_file)FILE_OF("libraries/winds/main.jk", wind);
    EXPECT(juke_check_files(found, n, &which, &why), JUKE_BAD_CODE);
    EXPECT(which == 1 && why.line == 2 && !strcmp(why.message, "there is no library called wind. Its main file would be libraries/wind/main.jk"), 1);
    /* a mistake deep in a library is refused, and everything goes on. `which` is its place among all files that were handed over */
    uint64_t before = juke_state_hash(w);
    files[1] = (juke_file)FILE_OF("libraries/wind/more/gusts.jk", "\npart Gust { n = 1m + 1 }\n");
    which = 99;
    EXPECT(juke_reload_files(w, files, N, &which, &why), JUKE_BAD_CODE);
    EXPECT(which == 1 && why.line == 2 && !strcmp(why.message, "cannot add a distance and a plain number"), 1);
    files[1] = (juke_file)FILE_OF("libraries/wind/more/gusts.jk", gusts);
    /* the host knows that cloud by this name, and somebody else cannot get it */
    files[0] = (juke_file)FILE_OF("farm.jk", "use library weather with Cloud as WetCloud\nobject Farm { wet: Wet }\nobject Cloud { n = 7 }\nobject RainCloud { n = 7 }\n");
    EXPECT(juke_reload_files(w, files, N, &which, &why), JUKE_REFUSED);
    EXPECT(which == 0 && why.line == 4 && strstr(why.message, "RainCloud is Cloud in libraries/weather/clouds.jk, and it would be RainCloud in farm.jk now") != NULL, 1);
    EXPECT(juke_state_hash(w) == before, 1);
    files[0] = (juke_file)FILE_OF("farm.jk", farm_jk);
    EXPECT(juke_reload_files(w, files, N, &which, &why), JUKE_OK);
    EXPECT(juke_tick(w, NULL, 0), JUKE_OK);
    EXPECT(number(w, farm, "wet.water"), 48);
    juke_world_destroy(w);
    /* the function that has no name to go by is for the files of a game */
    EXPECT(juke_use_at(TEXT(farm_jk), 0, name, sizeof name), JUKE_OK);
    EXPECT(strcmp(name, "libraries/weather/main.jk"), 0);
    EXPECT(juke_use_at(TEXT(weather), 0, name, sizeof name), JUKE_OK);
    EXPECT(strcmp(name, "clouds.jk"), 0);
    juke_file one = FILE_OF("libraries/weather/main.jk", weather);
    EXPECT(juke_file_use_at(&one, 0, name, 28), JUKE_OK);
    EXPECT(strcmp(name, "libraries/weather/clouds.jk"), 0);
    EXPECT(juke_file_use_at(&one, 0, name, 27), JUKE_BAD_ARGUMENT);
    EXPECT(juke_file_use_at(&one, 1, name, sizeof name), JUKE_OK);
    EXPECT(strcmp(name, "libraries/wind/main.jk"), 0);
    EXPECT(juke_file_use_at(&one, 2, name, sizeof name), JUKE_BAD_ARGUMENT);
    EXPECT(juke_file_use_at(&one, 0, NULL, sizeof name), JUKE_BAD_ARGUMENT);
    EXPECT(juke_file_use_at(NULL, 0, name, sizeof name), JUKE_BAD_ARGUMENT);
    one.source = NULL;
    EXPECT(juke_file_use_at(&one, 0, name, sizeof name), JUKE_BAD_ARGUMENT);
    one = (juke_file){ NULL, 3, weather, 3 };
    EXPECT(juke_file_use_at(&one, 0, name, sizeof name), JUKE_BAD_ARGUMENT);
    one = (juke_file){ "\xff.jk", 4, weather, sizeof weather - 1 };
    EXPECT(juke_file_use_at(&one, 0, name, sizeof name), JUKE_BAD_ARGUMENT);
    /* and a file without a name is one of the game */
    one = (juke_file){ "", 0, farm_jk, sizeof farm_jk - 1 };
    EXPECT(juke_file_use_at(&one, 0, name, sizeof name), JUKE_OK);
    EXPECT(strcmp(name, "libraries/weather/main.jk"), 0);
    return bad;
}
/* What a file keeps to itself is a matter for code. A host finds all of it, as if that word were not there: objects, fields,
 * lists and tuning. */
#define WAND(hide) "use game\npart Wand {\n  tuning { " hide "most = 2 }\n  " hide "made = 0\n  " hide "lit: bool\n  " hide "bits: list of Bit\n" \
    "  function cast() { if made < most { spark() } }\n  " hide "function spark() {\n    made += 1\n    lit = true\n" \
    "    bits.add(Bit(size: made))\n    let new = make Spark\n    new.glow.left = made\n  }\n}\n" \
    hide "part Bit { size = 0 }\npart Glow { left = 0 }\n" \
    hide "object Spark {\n  tuning { " hide "heat = 3 }\n  " hide "glow: Glow\n  " hide "body: Body(radius: 0.5m)\n}\n"
static int private_things(void) {
    int bad = 0;
    juke_world *w = NULL;
    juke_diagnostic why;
    juke_handle game, spark;
    const juke_object *o;
    const juke_event *e;
    const float *x, *at[3], new[1] = { 7 };
    size_t which = 9, k;
    float v;
    uint32_t own;
    static const char main_file[] = "use fire\nuse wand with Spark as MagicSpark\nobject Game {\n  wand: Wand\n  n = 0\n  on update { wand.cast() }\n}\n";
    static const char reads[] = "use fire\nuse wand with Spark as MagicSpark\nobject Game {\n  wand: Wand\n  n = 0\n  on update { n = wand.made }\n}\n";
    static const char makes[] = "use fire\nuse wand with Spark as MagicSpark\nobject Game {\n  wand: Wand\n  n = 0\n  on update { make MagicSpark }\n}\n";
    static const char hidden[] = WAND("private "), open[] = WAND("");
    juke_file files[] = { FILE_OF("game.jk", main_file), FILE_OF("fire.jk", "object Spark { n = 1 }"), FILE_OF("wand.jk", hidden) };
    EXPECT(juke_open_files(files, 3, NULL, &w, &which, &why), JUKE_OK);
    EXPECT(juke_spawn(w, TEXT("Game"), TEXT("Game"), 1, &game), JUKE_OK);
    EXPECT(juke_tick(w, NULL, 0), JUKE_OK);
    EXPECT(juke_events(w, &e, &k), JUKE_OK);
    EXPECT(k == 1 && e[0].what == JUKE_MADE && !strcmp(e[0].text, "MagicSpark"), 1);
    EXPECT(juke_tick(w, NULL, 0) || juke_tick(w, NULL, 0), JUKE_OK);
    /* fields, a list of private parts, and everybody of a private kind */
    EXPECT(number(w, game, "wand.made"), 2);
    EXPECT(number(w, game, "wand.lit"), 1);
    EXPECT(juke_list(w, game, TEXT("wand.bits.size"), &x, &k), JUKE_OK);
    EXPECT(k == 2 && x[0] == 1 && x[1] == 2, 1);
    EXPECT(juke_set_list(w, game, TEXT("wand.bits.size"), new, 1), JUKE_OK);
    EXPECT(juke_numbers(w, TEXT("MagicSpark"), TEXT("glow.left"), &x, &k), JUKE_OK);
    EXPECT(k == 2 && x[0] == 1 && x[1] == 2, 1);
    EXPECT(juke_places(w, TEXT("MagicSpark"), at, &k), JUKE_OK);
    EXPECT(k, 2);
    EXPECT(juke_radii(w, TEXT("MagicSpark"), &x, &k), JUKE_OK);
    EXPECT(k == 2 && x[0] == 0.5f, 1);
    EXPECT(juke_objects(w, TEXT("Spark"), &o, &k), JUKE_OK); /* that is the other one */
    EXPECT(k, 0);
    EXPECT(juke_spawn(w, TEXT("MagicSpark"), TEXT("one more"), 5, &spark), JUKE_OK);
    EXPECT(juke_set(w, spark, TEXT("glow.left"), 9), JUKE_OK);
    EXPECT(number(w, spark, "glow.left"), 9);
    /* tuning: all of it is there to be shown, and to be changed */
    int found = 0;
    for (size_t i = 0; i < juke_tuning_count(w); i++) {
        juke_tuning t;
        EXPECT(juke_tuning_at(w, i, &t), JUKE_OK);
        found += !strcmp(t.name, "wand.most") + !strcmp(t.name, "heat");
    }
    EXPECT(found, 2);
    EXPECT(juke_set_override(w, spark, TEXT("heat"), 4), JUKE_OK);
    EXPECT(juke_get_tuning(w, spark, TEXT("heat"), &v, &own), JUKE_OK);
    EXPECT(v == 4 && own == 1, 1);
    EXPECT(juke_set_override(w, game, TEXT("wand.most"), 3), JUKE_OK);
    EXPECT(juke_tick(w, NULL, 0), JUKE_OK);
    EXPECT(number(w, game, "wand.made"), 3);
    /* it is the same program whether the word is there or not, and nothing has happened after an edit that is turned down */
    const uint64_t before = juke_state_hash(w);
    files[2] = (juke_file)FILE_OF("wand.jk", open);
    EXPECT(juke_reload_files(w, files, 3, &which, &why), JUKE_OK);
    EXPECT(juke_state_hash(w) == before, 1);
    files[2] = (juke_file)FILE_OF("wand.jk", hidden);
    EXPECT(juke_reload_files(w, files, 3, &which, &why), JUKE_OK);
    files[0] = (juke_file)FILE_OF("game.jk", reads);
    EXPECT(juke_reload_files(w, files, 3, &which, &why), JUKE_BAD_CODE);
    EXPECT(which == 0 && why.line == 6 && !strcmp(why.message, "made is private in wand.jk, so only that file can use it"), 1);
    files[0] = (juke_file)FILE_OF("game.jk", makes);
    EXPECT(juke_check_files(files, 3, &which, &why), JUKE_BAD_CODE);
    EXPECT(which == 0 && why.line == 6 && !strncmp(why.message, "MagicSpark is only a name for the host. ", 40), 1);
    EXPECT(juke_state_hash(w) == before, 1);
    juke_world_destroy(w);
    return bad;
}
static size_t file(const char *path, char *into, size_t room) {
    FILE *f = path ? fopen(path, "rb") : NULL;
    if (!f) return 0;
    const size_t n = fread(into, 1, room, f);
    fclose(f);
    return n;
}
int main(int argc, char **argv) {
    static char player[1 << 16], game[1 << 16];
    const size_t n = file(argc > 2 ? argv[1] : NULL, player, sizeof player), m = file(argc > 2 ? argv[2] : NULL, game, sizeof game);
    if (!n || !m) return fprintf(stderr, "misuse examples/player.jk examples/gems/gems.jk\n"), 2;
    const int bad = one_player(player, n) + whole_game(game, m) + lists() + several_files() + libraries() + private_things();
    puts(bad ? "FAILED" : "Every wrong call through juke.h was refused.");
    return bad != 0;
}
