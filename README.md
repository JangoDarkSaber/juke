# Volley

The same small game built twice in [Bevy](https://bevy.org) 0.20, to find out whether the Volley language is worth building.

- **Volley:** the gameplay is Volley code in `game/player.vol`. Bevy reaches it only through the C interface in `runtime/include/volley.h`.
- **Rust:** the gameplay is plain Rust and Bevy in `rust_host/src/`, with its numbers in `game/player.ron`.

Scene, controls and physics are shared, and automatic tests keep the two behaving the same. [docs/comparison.md](docs/comparison.md) has the measurements so far.

## Run it

You need [Rust](https://rustup.rs) 1.97.1 or newer. On Windows, rustup also asks for the Visual Studio C++ build tools. On a Mac, run `xcode-select --install` once.

```
cargo run -p volley_jump_lab
cargo run -p rust_jump_lab
```

The first build compiles Bevy, which takes several minutes. Later runs start in seconds.

Then open `game/player.vol` or `game/player.ron` in any text editor, change `jump_speed` and save. The game picks it up while it runs.

| Key | Does |
| --- | --- |
| Left, Right | Move |
| Space or Up | Jump |
| Shift | Dash |
| A | Turn auto jump on or off |

The `-` and `+` buttons edit the same file. Add `-- --log` to record every save in `game/session-log-vol.csv` or `game/session-log-ron.csv`. To use a different game file, pass its path after `--`.

## What is here

| Folder | What it holds |
| --- | --- |
| `game/` | What a designer edits: the Volley gameplay, and the Rust version's settings |
| `lab/` | Everything both versions share: scene, controls, physics, file watching and test tools |
| `runtime/` | Compiler, bytecode machine, tasks and reload, with no dependencies. Its only public interface is `include/volley.h` |
| `bevy_host/` | The Volley version: `ffi.rs` wraps the C interface, `plugin.rs` runs ticks and reloads the code |
| `rust_host/` | The Rust version: `gameplay.rs` moves the player, `tuning.rs` reloads the settings. Its `tests/` and `examples/` play both versions and compare them |
| `trial/` | Seven development tasks for testing both versions with real people |
| `c_host/` | Two plain C programs. `replay.c` replays a recorded game, and `misuse.c` makes wrong calls on purpose |
| `browser/` | The browser version of the runtime, used to check the Rust one. `python3 browser/build.py` builds the playable page |
| `docs/` | The language spec (Draft 2.1) and the plan for testing with designers |

## Test it

```
cargo test --workspace
./check.sh
```

`cargo test` plays both versions inside Bevy without a window. `check.sh` needs a C compiler and Node.js. It confirms that the plain C host and the browser version agree on every position, message and error, bit for bit.

## Known limits

- Only the parts of Volley this player needs are built: no contracts, engine modules, jobs, arenas or field migrations.
- The C interface offers one fixed set of host types (a body, directional input, Update and Move). Hosts cannot register their own yet.
- Bodies stop at the floor and the edges of the screen. There is no physics engine and there are no other collisions.
