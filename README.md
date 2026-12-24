# Volley in Bevy

The jump lab from the browser prototype, rebuilt in [Bevy](https://bevy.org) 0.20. The gameplay is Volley code in `game/player.vol`. Bevy reaches it only through the C interface in `runtime/include/volley.h`.

## Run it

You need [Rust](https://rustup.rs) 1.97.1 or newer. On Windows, rustup also asks for the Visual Studio C++ build tools. On a Mac, run `xcode-select --install` once.

```
cargo run
```

The first build compiles Bevy, which takes several minutes. Later runs start in seconds.

Then open `game/player.vol` in any text editor, change `jump_speed` and save. The game picks it up while it runs.

| Key | Does |
| --- | --- |
| Left, Right | Move |
| Space or Up | Jump |
| Shift | Dash |
| A | Turn auto jump on or off |

The `-` and `+` buttons edit the same file. `cargo run -- --log` also records every save in `game/session-log.csv`. To use a different gameplay file, pass its path: `cargo run -- path/to/file.vol`.

## What is here

| Folder | What it holds |
| --- | --- |
| `game/` | The gameplay code a designer edits |
| `runtime/` | Compiler, bytecode machine, tasks and reload, with no dependencies. Its only public interface is `include/volley.h` |
| `bevy_host/` | The Bevy side: `ffi.rs` wraps the C interface, `plugin.rs` runs ticks and watches the file, `main.rs` draws the game |
| `c_host/` | Two plain C programs. `replay.c` replays a recorded game, and `misuse.c` makes wrong calls on purpose |
| `browser/` | The browser version of the runtime, used to check the Rust one. `python3 browser/build.py` builds the playable page |
| `docs/` | The language spec (Draft 2.1) and the plan for testing with designers |

## Test it

```
cargo test --workspace
./check.sh
```

`cargo test` runs the game inside Bevy without a window. `check.sh` needs a C compiler and Node.js. It confirms that the plain C host and the browser version agree on every position, message and error, bit for bit.

## Known limits

- Only the parts of Volley this player needs are built: no contracts, engine modules, jobs, arenas or field migrations.
- The C interface offers one fixed set of host types (a body, directional input, Update and Move). Hosts cannot register their own yet.
- Bodies stop at the floor and the edges of the screen. There is no physics engine and there are no other collisions.
