/* A second host, in plain C, that knows nothing about Rust or Bevy.
 * It replays a recorded script through include/volley.h and prints everything the
 * runtime reports, so the output can be compared with another implementation. */
#include "../runtime/include/volley.h"
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

_Static_assert(sizeof(volley_handle) == 8 && sizeof(volley_diagnostic) == 456 && sizeof(volley_input) == 20, "layout");
_Static_assert(sizeof(volley_move) == 32 && sizeof(volley_message) == 272 && sizeof(volley_tuning) == 100, "layout");

typedef struct { volley_handle h; float pos[3]; int ground; } body;
static uint32_t bits(float f) { uint32_t u; if (f != f) return 0x7fc00000u; memcpy(&u, &f, 4); return u; }

int main(void) {
    if (volley_abi_version() != VOLLEY_ABI_VERSION) return 2;
    volley_world *w = NULL; volley_diagnostic why; body b[16]; int n = 0; char cmd; static char src[1 << 20];
    while (scanf(" %c", &cmd) == 1) {
        size_t len = 0; memset(&why, 0, sizeof why);
        if (strchr("WRF", cmd)) { unsigned hz = 0, max = 0; if (cmd == 'W') scanf("%u %u", &hz, &max); scanf("%zu", &len); getchar(); if (len >= sizeof src || fread(src, 1, len, stdin) != len) return 3;
            volley_status s;
            if (cmd == 'F') s = volley_check(src, len, &why);
            else if (cmd == 'R') s = volley_reload(w, src, len, &why);
            else { volley_world_destroy(w); n = 0; s = volley_world_create(src, len, hz, max, &w, &why); }
            if (s == VOLLEY_OK) printf("%c ok\n", cmd); else printf("%c no %u:%u %s\n", cmd, why.line, why.column, why.message);
        } else if (cmd == 'N') { char name[32]; scanf("%31s", name); body *p = &b[n]; memset(p, 0, sizeof *p); p->ground = 1; if (volley_spawn(w, "Player", 6, name, strlen(name), (uint64_t)n, &p->h)) return 4; n++; }
        else if (cmd == 'D') { int i; scanf("%d", &i); volley_status first = volley_despawn(w, b[i].h), again = volley_despawn(w, b[i].h); printf("D %d %d\n", first, again); }
        else if (cmd == 'O' || cmd == 'C') { int i; char f[32]; float v = 0; scanf("%d %31s", &i, f); if (cmd == 'O') scanf("%f", &v); volley_status s = cmd == 'O' ? volley_set_override(w, b[i].h, f, strlen(f), v) : volley_clear_override(w, b[i].h, f, strlen(f)); uint32_t own = 9; volley_get_tuning(w, b[i].h, f, strlen(f), &v, &own); printf("%c %d %08x %u\n", cmd, s, bits(v), own); }
        else if (cmd == 'I') { float x, y; unsigned flags; scanf("%f %f %u", &x, &y, &flags); volley_input in[16]; size_t c = 0;
            for (int i = 0; i < n; i++) { uint32_t own; if (volley_get_tuning(w, b[i].h, "jump_speed", 10, NULL, &own) == VOLLEY_STALE_HANDLE) continue; in[c++] = (volley_input){ b[i].h, x, y, flags | (b[i].ground ? VOLLEY_ON_GROUND : 0) }; }
            if (volley_tick(w, in, c)) return 5;
            const volley_move *m; size_t k; volley_moves(w, &m, &k);
            for (size_t j = 0; j < k; j++) { body *p = &b[m[j].host_id]; p->pos[0] += m[j].dx; p->pos[1] += m[j].dy; p->pos[2] += m[j].dz; p->ground = p->pos[1] <= 0; if (p->pos[1] < 0) p->pos[1] = 0; }
            printf("I"); for (int i = 0; i < n; i++) printf(" %08x %08x %08x", bits(b[i].pos[0]), bits(b[i].pos[1]), bits(b[i].pos[2])); printf(" t%u\n", volley_live_tasks(w));
            volley_message msg; while (volley_next_message(w, &msg)) printf("M %u %" PRIu64 " %s\n", msg.is_fault, msg.tick, msg.text);
        } else if (cmd == 'H') printf("H %016" PRIx64 "\n", volley_state_hash(w));
        else return 6;
    }
    volley_world_destroy(w); return 0;
}
