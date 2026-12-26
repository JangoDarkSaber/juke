# Benchmarks

| | What it is | How to run it |
| --- | --- | --- |
| `gameplay/` | Everyday gameplay, next to C written by hand and Luau | `cargo bench --bench gameplay` |
| [sprites/](sprites/README.md) | Engine work: preparing 100,000 sprites for the graphics card, next to Rust | `cargo run --release -p engine_lab` |

**What every comparison has to keep:** everyone does the same work, in the same order, from the same starting values. All C is compiled by the same compiler with the same settings, and nobody may reorder calculations. The results have to be the same in the last bit, or there is no figure. Everyone takes turns, so that a busy moment of the computer does not hit only one. The median counts.

Use a quiet computer. The numbers below come from two shared processors in the cloud, with clang 18, on 25 December 2026.

## Gameplay

Nanoseconds for one object in one tick, the median of seven runs:

| | Before Juke | Luau | Luau's native code | **Juke** | C by hand |
| --- | --- | --- | --- | --- | --- |
| Sparks: arithmetic only, 10,000 | 537 | 58 | 22 | **0.5** | 1.1 or 0.4 |
| Sparks: arithmetic only, 100,000 | 535 | 74 | 22 | **1.3** | 1.3 or 0.6 |
| Guards and mages: links, cooldowns, attacks that wait, 2,000 | 404 | 46 | 28 | **10** | 3.4 |
| Guards and mages: links, cooldowns, attacks that wait, 20,000 | 558 | 79 | 50 | **20** | 4.4 |
| Jump lab players, with input and movement, 1,000 | 930 | | | **36** | 13 |

- "C by hand" checks no links, survives no errors and takes no live edits. For the sparks there are two versions of it: structs, as most people would write it, and one array for each value.
- Luau calculates with 64 bits, so its results are compared to three digits. It takes part if `LUAU` names a Luau program.
- "Before Juke" is the runtime in `history/runtime`. It takes part with `cargo test -p volley_runtime --release speed -- --ignored --nocapture`.

**A live edit** takes about 0.06 seconds for the jump lab and 0.2 seconds for 1,800 lines. For that the C compiler does not optimize, which makes everyday gameplay 1.6 to 2.1 times slower than the figures above. In Bevy the game stands still while its code is compiled.

## Engine work

[sprites/README.md](sprites/README.md) has the experiment and what came out: 1.1 to 2.3 times as long as a tuned version in Rust, and 1.1 to 1.5 times as long as Rust with the same layout of data.

**That Rust version is not the fastest that is possible.** A first trial in C++ with a layout made for the job, which is not in this repository, suggests that Juke takes about 3 to 6 times as long as that. The next benchmark brings C++ and Rust in such a version, measured like everything here.
