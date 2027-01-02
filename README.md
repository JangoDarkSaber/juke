# Juke

**A programming language for games, from gameplay down to the engine.** It is small and meant to be easy to read, and it is compiled to native code through C. Code can be changed while the game runs, an error never ends the game, and the same inputs give the same game on every machine.

Juke is an experiment. Everything on this page works today, unless it says **planned**.

[Install it](#install-it) · [Gameplay](#a-gameplay-example) · [Engine work](#an-engine-level-example) · [What works](#what-works-and-what-does-not) · [Build and test](#build-and-test) · [Architecture](#architecture) · [Roadmap](#roadmap) · [Specification](docs/specification.md)

## Why

Many games are written in two languages: a fast one for the engine, and an easy one for gameplay. Whatever goes back and forth between them has to be connected by hand, and pays for the trip. Juke tries to do without that border.

- **Gameplay code stays simple.** There are no pointers, no cleanup, and nothing to write about lifetimes or memory. Speed is the compiler's job.
- **The same language goes further down.** Lists of plain data become tight loops over arrays. More control over memory and hardware is **planned**, and will stay out of ordinary gameplay code.
- **What usually goes wrong is caught early.** The compiler knows units, and it knows who may have left the game. If something still goes wrong while the game runs, only that step ends, and it has changed nothing.

[docs/design.md](docs/design.md) has the reasons, and what they cost.

## Install it

You need [Rust](https://rustup.rs) 1.97.1 or newer, and `clang` or `gcc`. On Windows, rustup also asks for the Visual Studio C++ build tools, and [LLVM](https://llvm.org) brings `clang`. On a Mac, run `xcode-select --install` once.

```
git clone https://github.com/JangoDarkSaber/juke
cd juke
cargo install --path .              # the command juke
juke check examples/player.jk       # says whether a file is fine, or what is wrong and where
```

Without installing it, `cargo run -- check examples/player.jk` does the same.

**Play a game that is written in Juke:**

```
cargo run -p gems                   # the first time, this compiles Bevy, which takes several minutes
```

Space starts it, the arrow keys run, Shift dashes, and Space spends gems on a blast. While it runs, open `examples/gems/gems.jk`, change a number under `tuning`, and save. The game goes on with it.

**There is no `juke run` yet.** The command checks and translates. A game runs inside of a host, a program that draws and passes on the keys. Here that is [Bevy](integrations/bevy), and `examples/gems/gems.c` is a small one in plain C.

| The command | |
| --- | --- |
| `juke check FILE` | Says whether the file is fine, or what is wrong and where. A file with nothing but parts can be checked as well |
| `juke c FILE` | Prints the C that it becomes |
| `juke steps FILE` | Prints the form between the language and C |

## A gameplay example

A wolf that runs to a hero and bites. Bites take time, a hero can leave in the middle of one, and nothing has to be cleaned up.

```juke
/// What everyone has in common who can be hurt.
part Health {
    tuning { most = 100 }
    left = most

    function hurt(damage: number) {
        left -= damage
        if left <= 0 { destroy self }
    }
}
object Wolf {
    tuning {                            // change a number and save: the running game goes on with it
        reach = 1.5m
        speed = 2.5m/s
        wind_up = 0.4s
    }
    body: Body(radius: 0.5m)
    health: Health(most: 60)
    prey: Hero?                         // a hero, or nobody
    busy: Flag

    on update {
        body.velocity = vec(0m/s, 0m/s, 0m/s)
        if prey and not busy.is_on() {  // the compiler insists on asking whether the prey is still there
            let way = prey.body.place - body.place
            if way.length() < reach { start bite(prey) } else { body.run(way.normalized() * speed) }
        }
    }
    task bite(hero: Hero) {
        needs hero                      // if the hero is gone, so is this bite
        busy.hold()                     // until this task is over, however it ends
        cue("growl")                    // the world outside plays the sound
        wait wind_up
        hero.health.hurt(20)
    }
}
object Hero {
    body: Body(radius: 0.4m)
    health: Health
}
```

## An engine-level example

What a 2D engine does for every picture, in the same language. The list is laid out as arrays, and nothing is allocated from one picture to the next.

```juke
/// One picture that is to be drawn somewhere.
part Sprite {
    place: Place
    radius = 0.5m
    image = 0
}
/// Leaves out what the camera cannot see, and counts how many there are of each image, so that the rest can be put in order.
object Renderer {
    tuning { half_width = 8m }
    camera: Place
    sprites: list of Sprite             // every field gets an array of its own in memory
    visible: list of number
    starts: list of number

    on update {
        visible.clear()                 // a list keeps its memory, so nothing is allocated for the next picture
        starts.clear()
        starts.resize(257)
        for each i in 0 to sprites.count - 1 {
            let sprite = sprites[i]     // a name for the place in the list, and not a copy
            let away = sprite.place.x - camera.x
            if max(away, -away) < half_width + sprite.radius {
                visible.add(i)
                starts[sprite.image + 1] += 1
            }
        }
        for each image in 1 to 256 { starts[image] += starts[image - 1] }
    }
}
```

`benchmarks/sprites/painter.jk` is the whole thing: it leaves out, sorts, and writes down what the graphics card reads.

## Using it from an engine

An engine opens a game from its text, makes the first object, and lets the game run step by step. After every step it reads what has happened: who was made and who is gone, which sounds to play, and where everyone is. Juke never calls the engine.

- **From C, or anything that can call C:** [juke.h](c_api/include/juke.h) is all of it, and `cargo build --release -p juke_c` builds the library. [gems.c](examples/gems/gems.c) plays a whole game that way.
- **In Bevy:** `HostPlugin` and `GamePlugin` from [integrations/bevy](integrations/bevy) do it, as in [this example](examples/gems/src/lib.rs). Every object of the game gets an entity, which follows it and goes when it goes.

**If a program writes Juke files while a game runs in Bevy,** it should write a new file next to the old one, and then rename it to that. The game takes in a save once its files have not changed for 50 milliseconds. This makes it unlikely that half of a file gets in. It does not rule it out, because nobody can see whether a program has finished writing.

## What works, and what does not

| | Works today | Planned |
| --- | --- | --- |
| **Language** | Objects, parts, links, functions, loops, lists, units, tasks that wait, making and destroying objects, touching, games in several files, each with its own names, public and private | Handing lists to functions, text that is put together, a type for larger numbers |
| **Libraries** | `Body`, `Input`, `Stopwatch`, `Countdown`, `Boost` and `Flag` are built in. [Libraries of your own](docs/specification.md#libraries), for several games | C libraries, a standard library in Juke, packages |
| **C** | A C program can run Juke, through [juke.h](c_api/include/juke.h) | Juke calls C |
| **Live edits** | New code, fields, objects and tuning go into the running game | Compiling in the background, renaming a field |
| **Errors** | A step that fails has changed nothing, and the message names the file and the line | |
| **Engine work** | Lists of plain data, laid out as arrays | Automatic layout, threads, words for memory and hardware |
| **Hosts** | Bevy 0.20, plain C, Rust | |
| **Shipping a game** | Players need a C compiler | A packed game that needs none |

**How fast it is.** Everyday gameplay code takes 2.4 to 2.9 times as long as the same in C or Rust with the same guarantees. A crowd in which everybody looks at everybody takes 1.0 to 1.2 times as long as the fastest version in C or Rust. Preparing sprites takes 2.4 to 5.3 times as long as the fastest one in C++ or Rust. A small game does not notice any of that: a tick of `examples/gems` takes less than a thousandth of a millisecond. [benchmarks](benchmarks/README.md) has the numbers, how they were measured, and what could make Juke faster.

**Other limits.** Touching compares everyone with everyone, which is fine for some hundreds. Numbers have 32 bits, so a world gets coarse at about 8 kilometers from its center. The only input that an engine passes on is a direction, a jump and a dash for each object. Everything else it has to write into fields, between two ticks. Nobody but its makers has written a game in Juke yet.

[docs/specification.md](docs/specification.md) is the complete language as it is today.

## Build and test

```
cargo test                          # the language: compiler, runtime and command. Needs clang or gcc
cargo test --workspace              # everything, also with Bevy, and what came before Juke
./check.sh                          # Juke from plain C
cargo bench --bench gameplay        # how fast gameplay is, on a quiet computer
cargo run --release -p engine_lab   # how fast engine work is, next to C++ and Rust
```

The tests run on Linux, macOS and Windows for every pull request. Two games are recorded, and have to go the same way on all three, to the last bit. [CONTRIBUTING.md](CONTRIBUTING.md) says how changes are made.

## Architecture

```
game.jk ─▶ compiler ─▶ C ─┐
                          ├─▶ clang or gcc ─▶ the running game
           runtime, in C ─┘                          ▲
                                                     │ juke.h
                                               Bevy, C, ...
```

| Folder | What is in it |
| --- | --- |
| [compiler/](compiler/README.md) | From text to C, and running it from Rust |
| `runtime/` | The C that every game contains: objects, tasks, effects, undoing, live edits |
| `cli/` | The command `juke` |
| `c_api/` | `juke.h`, and the library behind it. This is how engines use Juke |
| `integrations/bevy/` | A plugin that runs any Juke game in Bevy, and only uses `juke.h` |
| `examples/` | `player.jk`, a character that runs, jumps and dashes, and `gems/`, a small complete game |
| [benchmarks/](benchmarks/README.md) | `gameplay/` and `sprites/` |
| `tests/` | What the language, the runtime, the command and the documents promise |
| `docs/` | [The specification](docs/specification.md), [the reasons](docs/design.md), [the roadmap](docs/roadmap.md) and [a review of the architecture](docs/architecture-review.md) |
| [history/](history/README.md) | What came before Juke, still built and tested. Nothing else needs it |

## Roadmap

1. **Libraries**: C libraries, a standard library in Juke, packages
2. **More compiler optimization**, beginning with the layout of data
3. **Finer control over memory and hardware**, step by step

None of this exists yet. The aim is a language that a whole game engine can be written in, and that is still approachable enough for everyday gameplay. [docs/roadmap.md](docs/roadmap.md) has the details.

## Where it comes from

Until December 2026, Juke was called Volley. The same small game was built in Volley, Rust and Lua to find out whether a language of its own is worth it. All of that is kept in [history/](history/README.md). C programs that were written for the old names go on working.
