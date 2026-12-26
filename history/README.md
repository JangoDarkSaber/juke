# What came before Juke

Until December 2026, Juke was called Volley. To find out whether a language of its own is worth it, the same small game was built in [Bevy](https://bevy.org) three times: in Volley, in plain Rust, and in Lua. What came out of that led to Juke, which is one language for gameplay and engine code, and is compiled to native code.

All of it is kept, and is still built and tested with every change. It is not developed any further. It may use what is outside of this folder, and nothing outside needs it.

**Every command and every path on these pages is meant from this folder on.** So begin with `cd history`.

## What is here

| | |
| --- | --- |
| `runtime/` | Volley itself: compiler, bytecode machine, tasks and reload, with no dependencies. Its only public interface is `runtime/include/volley.h`. It is the reference that Juke is held against, in `runtime/src/vm/native.rs` |
| `browser/` | The first prototype, in JavaScript. It checks the Rust runtime. It has no library, so it plays `browser/player.vol`, a longer version of the player. `python3 browser/build.py` builds a page that can be played |
| `bevy_host/` | The jump lab in Volley: `ffi.rs` wraps the C interface, `plugin.rs` runs ticks and reloads the code |
| `rust_host/` | The jump lab in Rust: `gameplay.rs` moves the player, `tuning.rs` reloads the settings. Its `tests/` and `examples/` play all versions and compare them |
| `lua_host/` | The jump lab in Lua: `gameplay.lua` is the library, `world.rs` wraps Lua, `plugin.rs` runs ticks and reloads the code |
| `bevy_native/` | The jump lab in Juke, with the two files of `bevy_host/`, one for one. It shows that a host from that time works with Juke |
| `lab/` | What all versions of the jump lab share: scene, controls, physics, file watching and test tools |
| `game/` | What a designer edits: `player.vol`, `player.ron` and `player.lua`. `game/types/` tells an editor what Lua code can use |
| `c_host/` | Plain C programs. `replay.c` replays a recorded game, `misuse.c` makes wrong calls on purpose, and `names.c` shows that programs with the old names work with Juke |
| `trial/` | [Seven development tasks](trial/README.md) for comparing the versions with real people, with solutions. It was never carried out |

| Document | What became of it |
| --- | --- |
| [Volley, Draft 2.1](docs/Volley-Draft-2.1.md) | The plan for Volley with two tiers. Overtaken by [the specification](../docs/specification.md) |
| [The seven rules](docs/rules.md) | As they were approved on 25 December 2026. They still hold, and stand in [the specification](../docs/specification.md) now, with their reasons in [design.md](../docs/design.md) |
| [What Volley promised about time](docs/principles.md) | It still holds, and stands in [the specification](../docs/specification.md#11-tasks) now |
| [The comparison of Volley, Rust and Lua](docs/comparison.md) | What was measured on 24 December 2026. The numbers for Volley are not those of Juke |
| [The test with designers](docs/designer-test.md) | A plan that was never carried out |

## Run it

```
cd history
cargo run -p volley_jump_lab
cargo run -p rust_jump_lab
cargo run -p lua_jump_lab
cargo run -p jump_lab_native        # the same in Juke
```

Lua is compiled from C, so Linux needs a C compiler such as `gcc`. The first build compiles Bevy, which takes several minutes.

Open `game/player.vol`, `game/player.ron` or `game/player.lua` in any text editor, change `jump_speed` and save. The game picks it up while it runs. For the version in Juke, that is `examples/player.jk`, outside of this folder.

| Key | Does |
| --- | --- |
| Left, Right | Move |
| Space or Up | Jump |
| Shift | Dash |
| A | Turn auto jump on or off |

The `-` and `+` buttons edit the same file. Add `-- --log` to record every save in a file `session-log-vol.csv`, `-ron.csv`, `-lua.csv` or `-jk.csv` next to it. To use a different game file, pass its path after `--`.

## Test it

```
cargo test --workspace              # with everything else
./check.sh                          # needs a C compiler and Node.js
./trial/check-solutions.sh          # needs a clean checkout: it edits the game files and puts them back
cargo bench-both                    # how fast each version runs with many players
```

`check.sh` confirms that the plain C host and the browser version agree on every position, message and error, bit for bit, and that programs with the old names work with Juke.

## Where Juke is different on purpose

| | Volley | Juke |
| --- | --- | --- |
| A step that fails halfway | Keeps what it already changed | Has changed nothing |
| Who goes first within a kind | By place in memory. A newcomer can get the place of someone who left, and goes before older ones | The oldest |
| Too many tasks | `replace` returns an error that has to be checked | The step fails, with its line |
| Names of tasks | Any text, so two tasks can take turns under one name | A task has its own name |
| `v.x = f()`, where `f` changes `v.y` | That change is lost | It stays |
| Code that never ends | Stopped after 64 calls inside each other, or 20,000 instructions | Stopped after 64 calls inside each other, a million turns of loops and calls in one step, or four million in one tick |

If they differ in anything else that both of them have, one of the two has a mistake.

## Before the reference can go

Whether it goes, and when, is not decided.

| What has to be true | Today |
| --- | --- |
| Its tests pass with Juke | 21 of its 22 tests of tasks and the library are in Juke's own tests. The other one plays random games, and the next row does that with both at once. The Bevy plugin runs on Juke without a change, and `bevy_native/tests/jump_lab.rs` has its tests. `c_host/misuse.c` makes the same wrong calls to both |
| Juke behaves the same when things go wrong | `runtime/src/vm/native.rs` writes random games in both languages, plays them with random inputs, edits, overrides and departures, and compares every value after every tick, bit for bit. `GAMES=1000` plays more |
| A small complete game runs on Juke | Gems and wolves, in `examples/gems` outside of this folder. A host in Rust, one in plain C and one in Bevy come to the same recorded hashes |

## Known limits of the jump labs

- Volley's library covers what this game and its trial tasks need. [trial/volley-guide.md](trial/volley-guide.md) describes it.
- Only the parts of Volley that this player needs were built: no contracts, engine modules, jobs, arenas or field migrations.
- The Lua library covers what this game and the reading test need, and no more. Nobody but its author has used it.
- Bodies stop at the floor and the edges of the screen. There is no physics engine and there are no other collisions.
