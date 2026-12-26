# Juke

One language for gameplay and engine code, translated to C and compiled by an ordinary C compiler. This is an experiment. The runtime in `runtime/` stays the reference: wherever the two disagree, this one is wrong, unless the difference is in the list below.

[docs/rules.md](../docs/rules.md) has the seven rules that it follows. `game/gems.jk` is a small complete game, and `cargo run -p juke_bevy` plays it. `game/player.jk` is the jump lab's player in the new form, next to `game/player.vol` in the old one.

```
cargo install --path native    # the command juke
juke check game/gems.jk        # says whether a file is fine, or what is wrong and where
juke c game/gems.jk            # prints the C that it becomes
juke steps game/gems.jk        # prints the form between the language and C
cargo test -p juke             # needs clang or gcc
```

Without installing it, `cargo run -p juke -- check game/gems.jk` does the same.

Juke was called Volley until December 2026. `runtime/` keeps that name. Inside of the C that is generated, and in the runtime that goes with it, names still begin with `v` or `V`, as in `v_keep`. Nobody who writes a game or a host sees them.

## How it is built

| Step | File | Knows about C |
| --- | --- | --- |
| Text to tree | `src/syntax.rs` | No |
| Names, types, units, who may have left, what each function changes | `src/check.rs` | No |
| The form in between: every name found, every step in order | `src/ir.rs` | No |
| That form to C | `src/c.rs` | Yes |
| Finding and running the C compiler | `src/toolchain.rs` | Yes |
| Objects, tasks, effects, errors, tuning, live edits | `rt/juke_rt.c`, `rt/juke_rt.h` | Written in it |
| Using it from Rust | `src/world.rs` | No |
| Using it from anything else, through C | `c/`, `include/juke.h` | Only the interface |

Another backend would replace `c.rs` and `toolchain.rs`, and leave the first three alone.

## What it does today

Objects, parts, tuning, links, tasks with `wait`, `start`, `stop` and `needs`, functions, loops, lists, making and destroying objects, touching, and the library: `Body`, `Input`, `Stopwatch`, `Countdown`, `Boost` and `Flag`.

```
object Nest {
    body: Body(radius: 1m)
    birds: list of Bird

    on update {
        for each bird in birds {
            if bird.age > 100 { destroy bird }
        }
        if birds.count < 3 {
            birds.add(make Bird(nest: self) at body.place)
        }
    }
    on touch(bird: Bird) {
        cue("welcome")              // the world outside plays the sound
    }
}
```

| | |
| --- | --- |
| `for each i in 1 to 10`, `for each bird in birds`, `for each bird in all(Bird)`, `while`, `break`, `continue` | A loop over a list or over objects goes through what was there when it began. Such a loop cannot wait. The others can |
| `list of number`, `list of Place`, `list of Bird` | `add`, `remove`, `has`, `clear` and `count`. Whoever is gone is no longer in it |
| `list of Sprite`, where `Sprite` is a part | The list owns them: `sprites.add(Sprite(image: 3))`, `clear`, `count`. See below |
| `scores[3]`, `sprites[i].x = 2m`, `scores.resize(10)` | For lists of numbers, places and parts. The first one is 0. Asking for one that is not there ends the step, with the line |
| `make Bird(age: 2) at place` | Can be linked to and changed at once. Its own first turn is in the next tick |
| `destroy bird` | Gone for everyone as soon as this step is over |
| `on touch(bird: Bird)` | Once, when two bodies that both have a `radius` begin to touch. Bodies are balls, and they touch when their middles are not further apart than both radii together |
| `cue("coin")` | For sounds and the like. The world outside hears of it only if the step does not fail |

### Lists of parts

A part in a list is plain data: numbers, places, yes or no, and links such as `Bird?`. It can have functions, but no tasks, tuning or lists of its own.

```
part Offer {
    what = 0
    price = 3

    function cost(some: number) { return price * some }
}
object Shop {
    offers: list of Offer

    on update {
        let first = offers[0]           // a name for what is in the list, and not a copy
        first.price += 1
        for each offer in offers {
            if offer.cost(10) > 90 { offer.price = 9 }
        }
        offers[1] = offers[0]           // this one copies
    }
}
```

A list of parts owns them, and a list of objects only leads to them. [Rule 2](../docs/rules.md) has the difference, and [rule 4](../docs/rules.md) says what a name such as `first` means when the list becomes longer or shorter, or is cleared or filled again.

What a list lends cannot be kept: it cannot be given back by a function, and after a `wait` it has to be looked up again. The compiler refuses the rest. Every field has an array of its own, all of them in one piece of memory.

Beyond that:

- **Errors.** An error ends one step, and that step has changed nothing. The message names the line.
- **Live edits and tuning.** They work as in the reference, with the same refusals. Tasks that are running finish in the code they started with.
- **Debugging.** A debugger such as `gdb` stops at lines of the `.jk` file and shows Juke's own names.
- **Lists keep their memory.** After a few turns, a list that is cleared and filled again asks for none.
- **Loops ask once.** Where a list or a field is, how long the list is, and whether a number is whole is asked once for a loop, if the compiler can see that the loop does not change it.
- **Many at once.** If an update only calculates with its own object, the compiler does several objects at a time. Nobody has to ask for it, and it changes no result.

## Using it from an engine

`c/` is the library, and `include/juke.h` is all of its interface: opening a world, one step at a time, what was made and destroyed, cues, where everyone is, reading fields, tuning and live edits. Juke never calls the host.

A host that was written for `runtime/include/volley.h`, or for `include/volley_native.h`, only has to be linked with this library. Every function is there under its old name too, and `c_host/names.c` mixes both in one world.

`bevy_native/` uses only that. `GamePlugin` runs a whole game: it spawns one object, and from then on every object that gameplay code makes gets an entity, which follows it and goes when it goes. The game file can be changed while it runs.

## What is different on purpose

| | `runtime/` | Here |
| --- | --- | --- |
| A step that fails halfway | Keeps what it already changed | Has changed nothing |
| Who goes first within a kind | By place in memory. A newcomer can get the place of someone who left, and goes before older ones | The oldest |
| Too many tasks | `replace` returns an error that has to be checked | The step fails, with its line |
| Names of tasks | Any text, so two tasks can take turns under one name | A task has its own name |
| `v.x = f()`, where `f` changes `v.y` | That change is lost | It stays |
| Code that never ends | Stopped after 64 calls inside each other, or 20,000 instructions | Stopped after 64 calls inside each other, a million turns of loops and calls in one step, or four million in one tick |

## Before the reference can go

| What has to be true | Today |
| --- | --- |
| Its tests pass | 21 of its 22 tests of tasks and the library are in `tests/reference.rs`. The other one plays random games, and the next row does that with both at once. The Bevy plugin of `bevy_host/` runs on native code without a change, and `bevy_native/tests/jump_lab.rs` has its tests. `c_host/misuse.c` makes the same wrong calls to both |
| It behaves the same when things go wrong | `runtime/src/vm/native.rs` writes random games in both forms, plays them with random inputs, edits, overrides and departures, and compares every value after every tick, bit for bit. `GAMES=1000` plays more. What the reference does not have, such as loops, lists and making objects, is compared in the same way with a second, much simpler implementation in `tests/model`, which copies the whole world before every step |
| A small complete game runs on it | `game/gems.jk`, 322 lines without comments and empty ones: waves of two kinds of enemies, health, gems, a dash, a blast, winning, losing and starting over. Simple players win and lose it in `tests/gems.rs`, also while it is being changed, and nothing goes on after the end. A host in Rust, one in plain C and one in Bevy come to the same recorded hashes |

Whether it goes, and when, is not decided here.

## How fast it is

`cargo test -p volley_runtime --release speed -- --ignored --nocapture` measures it. Everyone does the same work from the same starting values, all C is compiled with the same settings, and the results have to be the same in the last bit or there is no figure. Luau calculates with 64 bits, so its results are compared to three digits. Set `LUAU` to a Luau program to include it.

Nanoseconds for one object in one tick, the median of seven runs on two shared processors in the cloud, with clang 18:

| | `runtime/` | Luau | Luau's native code | **Native** | C by hand |
| --- | --- | --- | --- | --- | --- |
| Sparks: arithmetic only, 10,000 | 537 | 58 | 22 | **0.5** | 1.1 or 0.4 |
| Sparks: arithmetic only, 100,000 | 535 | 74 | 22 | **1.3** | 1.3 or 0.6 |
| Guards and mages: links, cooldowns, attacks that wait, 2,000 | 404 | 46 | 28 | **10** | 3.4 |
| Guards and mages: links, cooldowns, attacks that wait, 20,000 | 558 | 79 | 50 | **20** | 4.4 |
| Jump lab players, with input and movement, 1,000 | 930 |  |  | **36** | 13 |

"C by hand" checks no links, survives no errors and takes no live edits. For the sparks there are two versions of it: structs, as most people would write it, and one array for each value.

A live edit takes about 0.06 seconds for the jump lab and 0.2 seconds for 1,800 lines. For that the C compiler does not optimize, which makes everyday gameplay 1.6 to 2.1 times slower than the figures above. In Bevy the game stands still while its code is compiled.

## Engine work

[engine/](../engine/README.md) has the first experiment: preparing 100,000 sprites for the graphics card, next to the same work in Rust.

## Not yet

- Compiling a live edit in the background.
- Handing a list, or a part of one, to a function. Lists that start with something in them. Taking one part out of the middle of a list.
- Touching compares everyone with everyone. That is fine for some hundreds, and slow for many thousands.
- Renaming a field in a live edit.
- Packing a game so that players need no C compiler.
- Words for memory layout, parallel updates and `raw` files.
