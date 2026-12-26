# Juke

A programming language for games. It is meant to stay easy to read from gameplay down to the engine, and is compiled to native code through C. This is an experiment, and [native/README.md](native/README.md) says how far it is.

```
cargo run -p juke_bevy                        # plays a small complete game
cargo run -p juke -- check game/gems.jk       # says whether a file is fine, or what is wrong and where
cargo install --path native                   # from then on: juke check game/gems.jk
```

Open `game/gems.jk` while the game runs, change something and save. All of this needs `clang` or `gcc`.

**Juke was called Volley until December 2026.** That name now only stands for what came before, which is kept as it was: the reference runtime that Juke is held against, its game files that end in `.vol`, and the comparisons, plans and tests from that time. `game/player.vol` and `game/player.jk` are the same player, first for the reference and then in Juke. C programs that were written for the old names go on working.

## Where it comes from

The same small game was built three times in [Bevy](https://bevy.org) 0.20, to find out whether the language is worth building.

- **Volley:** the gameplay is Volley code in `game/player.vol`, using a small library of clocks, boosts and movement that is part of the runtime. Bevy reaches it only through the C interface in `runtime/include/volley.h`.
- **Rust:** the gameplay is plain Rust and Bevy in `rust_host/src/`, with its numbers in `game/player.ron`.
- **Lua:** the gameplay is Lua code in `game/player.lua`, on top of a small gameplay library in `lua_host/src/gameplay.lua`.

Scene, controls and physics are shared, and automatic tests keep the three behaving the same. [docs/comparison.md](docs/comparison.md) has the measurements so far.

## Run it

You need [Rust](https://rustup.rs) 1.97.1 or newer. On Windows, rustup also asks for the Visual Studio C++ build tools. On a Mac, run `xcode-select --install` once. Lua is compiled from C, so Linux needs a C compiler such as `gcc`. Juke itself needs `clang` or `gcc` on every system.

```
cargo run -p volley_jump_lab
cargo run -p rust_jump_lab
cargo run -p lua_jump_lab
```

The first build compiles Bevy, which takes several minutes. Later runs start in seconds.

Open `game/player.vol`, `game/player.ron` or `game/player.lua` in any text editor, change `jump_speed` and save. The game picks it up while it runs.

| Key | Does |
| --- | --- |
| Left, Right | Move |
| Space or Up | Jump |
| Shift | Dash |
| A | Turn auto jump on or off |

The `-` and `+` buttons edit the same file. Add `-- --log` to record every save in `game/session-log-vol.csv`, `-ron.csv` or `-lua.csv`. To use a different game file, pass its path after `--`.

## What is here

| Folder | What it holds |
| --- | --- |
| `game/` | What a designer edits: the gameplay in Juke, Volley and Lua, and the Rust version's settings. `types/` tells an editor what Lua code can use |
| `lab/` | Everything the versions share: scene, controls, physics, file watching and test tools |
| `runtime/` | The reference runtime, Volley: compiler, bytecode machine, tasks and reload, with no dependencies. Its only public interface is `include/volley.h` |
| `native/` | Juke: the compiler, the command `juke`, and the C interface in `include/juke.h`. [Its README](native/README.md) says how far it is. `runtime/` is the reference that it is held against |
| `bevy_native/` | Juke in Bevy: a plugin for whole games that make and destroy their own objects, and the plugin of `bevy_host/`, file for file. `src/bin/gems.rs` draws the game in `game/gems.jk`, and `--bin jump_lab_native` plays the jump lab |
| `bevy_host/` | The Volley version: `ffi.rs` wraps the C interface, `plugin.rs` runs ticks and reloads the code |
| `rust_host/` | The Rust version: `gameplay.rs` moves the player, `tuning.rs` reloads the settings. Its `tests/` and `examples/` play all versions and compare them |
| `lua_host/` | The Lua version: `gameplay.lua` is the library, `world.rs` wraps Lua, `plugin.rs` runs ticks and reloads the code |
| `engine/` | An experiment: the part of an engine that prepares sprites for the graphics card, in Juke and in Rust, and [what came out](engine/README.md) |
| `trial/` | Seven development tasks for testing the versions with real people |
| `c_host/` | Plain C programs. `replay.c` replays a recorded game, `misuse.c` makes wrong calls on purpose, `gems.c` plays the small complete game, and `names.c` shows that programs with the old names go on working |
| `browser/` | The browser version of the runtime, used to check the Rust one. It has no library, so it plays `browser/player.vol`, the longer player from before there was one. `python3 browser/build.py` builds the playable page |
| `docs/` | [What Juke promises about time](docs/principles.md) and [its seven rules](docs/rules.md). From the time of Volley: the language spec (Draft 2.1, from before the library), the comparison and the plan for testing with designers |

## Test it

```
cargo test --workspace
./check.sh
```

`cargo test` plays every version inside Bevy without a window, and makes 10,000 live edits each to Volley and Lua. `check.sh` needs a C compiler and Node.js. It confirms that the plain C host and the browser version agree on every position, message and error, bit for bit, that native code refuses the same wrong calls, and that a whole game played from plain C goes as it was recorded.

## Known limits

These are the limits of the three jump labs. [native/README.md](native/README.md) has those of Juke.

- Volley's library covers what this game and its trial tasks need: `Stopwatch`, `Countdown`, `Boost`, `Flag`, and running, falling and sliding. [trial/volley-guide.md](trial/volley-guide.md) describes it.
- Only the parts of Volley this player needs are built: no contracts, engine modules, jobs, arenas or field migrations.
- The C interface offers one fixed set of host types (a body, directional input, Update and Move). Hosts cannot register their own yet.
- The Lua library covers what this game and the reading test need, and no more. Nobody but its author has used it.
- Bodies stop at the floor and the edges of the screen. There is no physics engine and there are no other collisions.
