# Benchmarks

| | What it is | How to run it |
| --- | --- | --- |
| `gameplay/` | Everyday gameplay, next to C and Rust written by hand, and Luau | `cargo bench --bench gameplay` |
| [sprites/](sprites/README.md) | Engine work: preparing 100,000 sprites for the graphics card, next to C++ and Rust | `cargo run --release -p engine_lab` |

**What every comparison has to keep:** everyone does the same work, in the same order, from the same starting values. All C and C++ is compiled by the same compiler with the same settings, Rust at the same level, and nobody may reorder calculations. The results have to be the same in the last bit, or there is no figure. Everyone takes turns, so that a busy moment of the computer does not hit only one. The median counts.

Use a quiet computer. The numbers below are the baseline from 26 December 2026, for `main` at `0cace1d`, on two shared Intel Xeon processors in the cloud, with clang 18.

## Gameplay

Nanoseconds for one object in one tick: the median, and what 95% of the ticks stay under. The middle of five runs of the program.

| | **Juke** | Written by hand, in C | Written by hand, in Rust |
| --- | --- | --- | --- |
| Sparks, only arithmetic: 10,000 | **0.51**, 0.51 | 1.11, 1.72 as structs. 0.37, 0.37 as columns | 1.21, 1.60 as structs. 0.37, 0.37 as columns |
| Sparks, only arithmetic: 100,000 | **1.12**, 1.45 | 1.13, 1.60 as structs. 0.58, 0.95 as columns | 1.25, 1.78 as structs. 0.56, 0.95 as columns |
| Guards and mages: links, cooldowns, attacks that wait: 2,000 | **10.3**, 11.5 | 3.50, 3.84 with links and undoing. 3.23, 3.63 without | 4.52, 4.90 with links and undoing |
| Guards and mages: 20,000 | **19.3**, 21.8 | 4.58, 5.72 with links and undoing. 4.17, 5.83 without | 5.49, 6.74 with links and undoing |
| Players of the jump lab, with input and movement: 1,000 | **34.8**, 42.7 | 12.3, 13.1 | |
| A crowd, for each time that somebody looks at somebody: 100 enemies | **4.25**, 5.27 | 3.16, 3.62 as structs. 1.18, 1.37 as columns | 2.07, 2.26 as structs. 1.34, 1.55 as columns |
| A crowd: 1,000 enemies | **3.75**, 3.78 | 2.98, 3.00 as structs. 0.53, 0.55 as columns | 1.71, 1.73 as structs. 0.51, 0.53 as columns |

**Juke takes 1.4 to 7.4 times as long as the fastest native version:** 1.4 to 2.0 times for the sparks, 2.8 times for the players, 2.9 to 4.2 times for guards and mages, compared with the same guarantee, and 3.6 to 7.4 times for the crowd.

- **"With links and undoing"** is the same guarantee as in Juke: a link can lead to somebody who is gone, and a step that fails can be undone. By hand, that costs 8 to 10%. So the guarantee is not what makes Juke slower here.
- **The crowd** is new: enemies walk around each other, and towers aim at the nearest enemy. Everybody looks at everybody, so these loops grow fastest when a game gets fuller. With 1,000 enemies, Juke needs 4.5 ms for one tick.
- **Compiled for editing,** Juke takes 1.6 to 1.9 times as long for guards and mages, but 67 to 69 ns for each look in the crowd. That is 16 to 18 times as long as for playing. With 1,000 enemies, a tick takes 80 ms, so a game like that stutters while it is edited.
- **With turns counted as in #19,** guards and mages take 8.7 ns with 2,000 objects and 14.3 with 20,000. Everything else, the sprites too, takes the same time as here.
- **A whole game:** a tick of `examples/gems` takes 0.0006 ms with everything in it, and 0.0026 ms compiled for editing. For a small game, none of this matters.

The first table from 25 December had these two as well, in nanoseconds. They have not been measured again:

| | Before Juke | Luau | Luau's native code |
| --- | --- | --- | --- |
| Sparks: 10,000 | 537 | 58 | 22 |
| Sparks: 100,000 | 535 | 74 | 22 |
| Guards and mages: 2,000 | 404 | 46 | 28 |
| Guards and mages: 20,000 | 558 | 79 | 50 |
| Jump lab players: 1,000 | 930 | | |

- Luau calculates with 64 bits, so its results are compared to three digits. It takes part if `LUAU` names a Luau program.
- "Before Juke" is the runtime in `history/runtime`. It takes part with `cargo test -p volley_runtime --release speed -- --ignored --nocapture`.

**A live edit,** from the text to the new code running: 0.06 seconds for the jump lab and 0.22 seconds for 1,839 lines, compiled for editing. For playing it is 0.12 and 1.6 seconds. In Bevy the game stands still while its code is compiled.

**With GCC 14 instead of clang,** Juke takes 2.4 ns for the sparks, almost five times as long with 10,000 of them, because GCC does not do several objects at once there. The crowd takes 5.1 to 5.7 ns, and the rest is within 13%. C by hand has the same trouble with the sparks: 1.23 instead of 0.37 ns.

## Engine work

[sprites/README.md](sprites/README.md) has the baseline. Juke takes 2.3 to 4.9 times as long as the fastest native version for preparing a picture, and 3 to 7 times for the whole way from the engine's sprites to the graphics card. The first threshold is 1.5 times.

## What could make it faster

[leads.md](leads.md) has experiments with the C that Juke generates: what helps, what does not, and what to do first.
