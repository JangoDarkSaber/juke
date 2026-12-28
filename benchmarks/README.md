# Benchmarks

| | What it is | How to run it |
| --- | --- | --- |
| `gameplay/` | Everyday gameplay, next to C and Rust written by hand, and Luau | `cargo bench --bench gameplay`, and only the live edits with `-- edits` |
| `shortcuts.rs`, `updates.jk` | What each of the compiler's shortcuts brings, and what it costs. [shortcuts.md](../compiler/shortcuts.md) has the figures | `cargo bench --bench shortcuts`, and with GCC `JUKE_CC=gcc cargo bench --bench shortcuts` |
| [sprites/](sprites/README.md) | Engine work: preparing 100,000 sprites for the graphics card, next to C++ and Rust | `cargo run --release -p engine_lab` |

**What every comparison has to keep:** everyone does the same work, in the same order, from the same starting values. All C and C++ is compiled by the same compiler with the same settings, Rust at the same level, and nobody may reorder calculations. The results have to be the same in the last bit, or there is no figure. Everyone takes turns, so that a busy moment of the computer does not hit only one. The median counts.

Use a quiet computer. The numbers below are the baseline from 26 December 2026, for `main` at `d365840`, on two shared Intel Xeon processors in the cloud, with clang 18.

## Gameplay

Nanoseconds for one object in one tick: the median, and what 95% of the ticks stay under. The middle of five runs of the program.

| | **Juke** | Written by hand, in C | Written by hand, in Rust |
| --- | --- | --- | --- |
| Sparks, only arithmetic: 10,000 | **0.53**, 0.55 | 1.14, 1.73 as structs. 0.38, 0.37 as columns | 1.17, 1.63 as structs. 0.37, 0.37 as columns |
| Sparks, only arithmetic: 100,000 | **1.14**, 1.49 | 1.17, 1.73 as structs. 0.60, 1.00 as columns | 1.24, 1.84 as structs. 0.58, 0.99 as columns |
| Guards and mages: links, cooldowns, attacks that wait: 2,000 | **8.6**, 9.7 | 3.51, 3.88 with links and undoing. 3.22, 3.64 without | 4.62, 4.98 with links and undoing |
| Guards and mages: 20,000 | **13.2**, 16.7 | 4.60, 5.83 with links and undoing. 4.17, 5.83 without | 5.53, 6.85 with links and undoing |
| Players of the jump lab, with input and movement: 1,000 | **35.5**, 45.0 | 12.5, 13.0 | |
| A crowd, for each time that somebody looks at somebody: 100 enemies | **4.27**, 5.36 | 3.16, 3.68 as structs. 1.19, 1.38 as columns | 2.00, 2.25 as structs. 1.36, 1.56 as columns |
| A crowd: 1,000 enemies | **3.77**, 3.83 | 2.98, 3.04 as structs. 0.53, 0.55 as columns | 1.70, 1.74 as structs. 0.51, 0.53 as columns |

**Juke takes 1.4 to 7.4 times as long as the fastest native version:** 1.4 to 2.0 times for the sparks, 2.4 to 2.9 times for guards and mages, compared with the same guarantee, 2.8 times for the players, and 3.6 to 7.4 times for the crowd.

- **"With links and undoing"** is the same guarantee as in Juke: a link can lead to somebody who is gone, and a step that fails can be undone. By hand, that costs 9 to 10%. So the guarantee is not what makes Juke slower here.
- **Since then,** three shortcuts of the compiler have made the crowd 3.6 and 6.2 times as fast: 1.19 ns for each look with 100 enemies, and 0.61 with 1,000. That is 1.0 and 1.2 times as long as the fastest version. [shortcuts.md](../compiler/shortcuts.md) has these figures. The table above stays as it is, to compare with.
- **The crowd** is new: enemies walk around each other, and towers aim at the nearest enemy. Everybody looks at everybody, so these loops grow fastest when a game gets fuller. With 1,000 enemies, Juke needs 4.5 ms for one tick.
- **Compiled for editing,** Juke takes about twice as long for guards and mages, but 67 to 69 ns for each look in the crowd. That is 16 to 18 times as long as for playing. With 1,000 enemies, a tick takes 80 ms, so a game like that stutters while it is edited.
- **Before #19,** which changed how turns are counted, guards and mages took 10.3 and 19.3 ns. Everything else took the same time as now, the sprites too.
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

**A live edit,** from the changed text to the end of the next tick, in milliseconds. Every change is made in the middle of the work, and the tick has to show it:

| | A comment | A number | Logic | A new part, for everyone | Of that, Juke itself | Of that, into the world |
| --- | --- | --- | --- | --- | --- | --- |
| The jump lab: 40 lines, for editing | 72 | 72 | 72 | 75 | 0.3 | 0.01 |
| The same, for playing | 128 | 127 | 128 | 135 | 0.3 | 0.01 |
| The gem game: 363 lines, 16 objects, for editing | 146 | 145 | 146 | 145 | 2.6 | 0.3 |
| The same, for playing | 758 | 753 | 768 | 768 | 2.7 | 0.3 |
| 40 times the guards: 1,839 lines, 2,000 objects, for editing | 229 | 230 | 229 | 231 | 3.8 | 0.1 |
| The same, for playing | 1,647 | 1,630 | 1,626 | 1,633 | 3.8 | 0.1 |

- **It makes no difference what is changed.** The C compiler always compiles everything again, and that is 98% of the time or more. A comment changes nothing that runs, so the first column is what the tools cost by themselves. Before a review, that was the only kind that was measured here.
- "Juke itself" is reading the text, checking it and writing the C. "Into the world" is what it takes to go back to the code before, which is still there.
- **However much is in the world, only what an edit changes costs time.** From one compiled version to another, 50,000 objects take 0.05 ms if only logic or a tuning value changes, and 0.09 if they get a new field. A new field in a part with 32 of them, which 4,096 lists keep, takes 0.35 ms with one item in each list and 0.8 with 24. With 2,000 different texts in the code it is 0.01 ms. Before 28 December 2026, this was 0.31, 0.36, 5.1, 5.3 and 4.3 ms. Nobody can feel the difference, because the C compiler takes at least 60 ms for every edit.
- Tuning one value of one object while the game runs needs no new code, and takes 0.00002 milliseconds.
- In Bevy the game stands still while its code is compiled.

**Opening a world when there is none,** in milliseconds, compiled for editing. That is what an editor does when it starts a game again, and what a program with many tests does all the time. Since 28 December 2026, a process compiles the runtime only once and keeps the result:

| | Before | Now | Before, with GCC 14 | Now, with GCC 14 |
| --- | --- | --- | --- | --- |
| The jump lab | 889 | 66 | 1,167 | 54 |
| The gem game | 966 | 140 | 1,281 | 158 |
| 40 times the guards | 1,056 | 221 | 1,472 | 356 |

- The first world of a process takes as long as before: 0.9 seconds for the jump lab, and 1.2 with GCC 14. So a game that is started from the command line gains nothing.
- Live edits gain nothing either, because the world is open and its runtime is there.
- `-- edits` measures this as well.

**With GCC 14 instead of clang,** Juke takes 2.5 ns for the sparks, almost five times as long with 10,000 of them, because GCC does not do several objects at once there. The crowd takes 5.1 to 5.7 ns, and the rest is within 14%. C by hand has the same trouble with the sparks: 1.23 instead of 0.38 ns.

Since 27 December, GCC does several of Juke's sparks at once as well. They take 0.54 ns with 10,000 of them and 1.06 with 100,000, instead of 2.40 both times. That is 1.5 and 1.9 times as long as the fastest version, which is in Rust. C by hand still takes 1.2 to 1.3 ns with GCC. The other scenes take the same time as before. [shortcuts.md](../compiler/shortcuts.md) says what GCC needed for that.

## Engine work

[sprites/README.md](sprites/README.md) has the baseline. Juke takes 2.4 to 5.3 times as long as the fastest native version for preparing a picture, and 3 to 7 times for the whole way from the engine's sprites to the graphics card. The first threshold is 1.5 times.

## What could make it faster

[leads.md](leads.md) has experiments with the C that Juke generates: what helps, what does not, and what to do first.
