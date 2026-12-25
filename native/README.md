# Volley, compiled to native code

One language for gameplay and engine code, translated to C and compiled by an ordinary C compiler. This is an experiment. The runtime in `runtime/` stays the reference: wherever the two disagree, this one is wrong, unless the difference is in the list below.

[docs/rules.md](../docs/rules.md) has the seven rules that it follows. `game/player.volley` is the jump lab's player in the new form, next to `game/player.vol` in the old one.

```
cargo run -p volley_native -- check game/player.volley    # what is wrong with a file
cargo run -p volley_native -- steps game/player.volley    # the form between the language and C
cargo run -p volley_native -- c game/player.volley        # the C that it becomes
cargo test -p volley_native                               # needs clang or gcc
```

## How it is built

| Step | File | Knows about C |
| --- | --- | --- |
| Text to tree | `src/syntax.rs` | No |
| Names, types, units, who may have left, what each function changes | `src/check.rs` | No |
| The form in between: every name found, every step in order | `src/ir.rs` | No |
| That form to C | `src/c.rs` | Yes |
| Finding and running the C compiler | `src/toolchain.rs` | Yes |
| Objects, tasks, effects, errors, tuning, live edits | `rt/volley_rt.c`, `rt/volley_rt.h` | Written in it |
| Using it from Rust | `src/world.rs` | No |

Another backend would replace `c.rs` and `toolchain.rs`, and leave the first three alone.

## What it does today

Objects, parts, tuning, links, tasks with `wait`, `start`, `stop` and `needs`, functions, and the library: `Body`, `Input`, `Stopwatch`, `Countdown`, `Boost` and `Flag`. Beyond that:

- **Errors.** An error ends one step, and that step has changed nothing. The message names the line.
- **Live edits and tuning.** They work as in the reference, with the same refusals. Tasks that are running finish in the code they started with.
- **Debugging.** A debugger such as `gdb` stops at lines of the `.volley` file and shows Volley's own names.
- **Many at once.** If an update only calculates with its own object, the compiler does several objects at a time. Nobody has to ask for it, and it changes no result.

## What is different on purpose

| | `runtime/` | Here |
| --- | --- | --- |
| A step that fails halfway | Keeps what it already changed | Has changed nothing |
| Who goes first within a kind | By place in memory. A newcomer can get the place of someone who left, and goes before older ones | The oldest |
| Too many tasks | `replace` returns an error that has to be checked | The step fails, with its line |
| Names of tasks | Any text, so two tasks can take turns under one name | A task has its own name |
| `v.x = f()`, where `f` changes `v.y` | That change is lost | It stays |
| A function that calls itself forever | Stopped after 64 calls inside each other, or 20,000 instructions | Stopped after 64 calls inside each other, or 20,000 calls |

## Before the reference can go

| What has to be true | Today |
| --- | --- |
| Its tests pass | 21 of its 22 tests of tasks and the library are in `tests/reference.rs`. The other one plays random games, and the next row does that with both at once. Those that run inside Bevy or from C wait for the C interface |
| It behaves the same when things go wrong | `runtime/src/vm/native.rs` writes random games in both forms, plays them with random inputs, edits, overrides and departures, and compares every value after every tick, bit for bit. `GAMES=1000` plays more |
| A small complete game runs on it | Not started |

Whether it goes, and when, is not decided here.

## How fast it is

`cargo test -p volley_runtime --release speed -- --ignored --nocapture` measures it. Everyone does the same work from the same starting values, all C is compiled with the same settings, and the results have to be the same in the last bit or there is no figure. Luau calculates with 64 bits, so its results are compared to three digits. Set `LUAU` to a Luau program to include it.

Nanoseconds for one object in one tick, the median of seven runs on two shared processors in the cloud, with clang 18:

| | `runtime/` | Luau | Luau's native code | **Native** | C by hand |
| --- | --- | --- | --- | --- | --- |
| Sparks: arithmetic only, 10,000 | 540 | 58 | 22 | **0.6** | 1.1 or 0.4 |
| Sparks: arithmetic only, 100,000 | 552 | 67 | 21 | **1.3** | 1.3 or 0.6 |
| Guards and mages: links, cooldowns, attacks that wait, 2,000 | 404 | 45 | 28 | **9.7** | 3.4 |
| Guards and mages: links, cooldowns, attacks that wait, 20,000 | 542 | 76 | 48 | **17** | 4.3 |
| Jump lab players, with input and movement, 1,000 | 942 |  |  | **36** | 12.9 |

"C by hand" checks no links, survives no errors and takes no live edits. For the sparks there are two versions of it: structs, as most people would write it, and one array for each value.

A live edit takes about 0.06 seconds for the jump lab and 0.2 seconds for 1,800 lines. For that the C compiler does not optimize, which makes everyday gameplay 1.6 to 1.8 times slower than the figures above.

## Not yet

- Loops, lists, and making or destroying objects from gameplay code.
- Touching: nothing tells an object that it met another.
- The C interface in `runtime/include/volley.h`, and with it Bevy.
- Renaming a field in a live edit.
- Packing a game so that players need no C compiler.
- Words for memory layout, parallel updates and `raw` files.
