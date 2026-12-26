# The full study: is Volley worth building?

**Kept for later, and never carried out.** Begin every command with `cd history`. It needs about 12 people for four hours each, someone neutral to run it, and the simpler version of Volley. Start with [the short study](README.md).

People make the same changes to the same game in Volley, in Rust with Bevy and in Lua, then build something of their own in whichever they choose.

- [tasks.md](tasks.md) is what each person reads.
- [volley-guide.md](volley-guide.md) and [lua-guide.md](lua-guide.md) are the only documentation they get for those. For Rust they may use anything public.
- [results-template.csv](results-template.csv) is what you fill in.
- `solutions/` and `planted/` are for you. Do not show them.

## Who to invite

Four experienced Rust or engine programmers, four gameplay programmers who work in C#, GDScript or Lua, and four designers with little programming experience.

## Order

Doing a task once makes it easier the second time, whatever the language. So nobody does the same task twice, and every version comes first, second and third equally often. Hold each session on a different day.

Split the tasks into set A (2 and 7), set B (4 and 5) and set C (3 and 6). Task 1 is the warm-up in every version.

| Person | First | Second | Third |
| --- | --- | --- | --- |
| 1 and 7 | Rust, A | Lua, B | Volley, C |
| 2 and 8 | Lua, C | Volley, A | Rust, B |
| 3 and 9 | Volley, B | Rust, C | Lua, A |
| 4 and 10 | Volley, A | Lua, C | Rust, B |
| 5 and 11 | Lua, B | Rust, A | Volley, C |
| 6 and 12 | Rust, C | Volley, B | Lua, A |

After the third session, everyone builds a small feature of their own for 30 minutes, in whichever version they choose.

## Before a session

1. Build everything, so nobody waits for the first build: `cargo build --workspace`.
2. Install the Rust version's live editing tool: `cargo install dioxus-cli --version 0.7.12 --locked`.
3. Open the game file and the guide side by side. For Rust, open `rust_host/src/gameplay.rs` and `game/player.ron` in an editor with rust-analyzer working.
4. Turn AI assistants off. They know Rust well and have never seen Volley. That is a real cost of adopting a new language, so test it separately: let each person redo one task with their usual assistant.

## Running a version

| | Volley | Rust | Lua |
| --- | --- | --- | --- |
| Start | `cargo run -p volley_jump_lab -- --log` | `cargo run -p rust_jump_lab -- --log` | `cargo run -p lua_jump_lab -- --log` |
| Start with live code changes | The same | `dx serve --hot-patch -p rust_jump_lab --features hot` | The same |
| Edit | `game/player.vol` | `rust_host/src/gameplay.rs` and `game/player.ron` | `game/player.lua` |
| Check a task | `cargo trial volley 2` | `cargo trial rust 2` | `cargo trial lua 2` |
| Reset for the next task | `git restore game` | `git restore game rust_host` | `git restore game` |

[docs/comparison.md](../docs/comparison.md) lists what live code changes can and cannot do in Rust. Tell the Rust testers before they start.

**Task 7:** before they begin, plant the mistake with `patch -p1 < trial/planted/volley.patch`, or the one for Rust or Lua. For Volley, start the game first and then plant it, so that they meet the refused save.

## What to write down

One row per person, version and task.

| Column | How to measure it |
| --- | --- |
| `minutes` | From when they finish reading the task to when the check passes. Stop at 15. |
| `done` | `yes` if the check passed without you giving the answer |
| `lines_added`, `lines_removed` | `git diff --numstat`, before you reset |
| `mistakes` | Times they saved or built something that did not do what they expected, including errors |
| `restarts` | Times the game was closed and opened again, including crashes |
| `help` | Times you said anything that moved them forward |

Also note what they said when they were confused, in their own words.

## At the end, ask

1. Which version would you choose for your next game, and why?
2. What would have to be true for you to pick another one?
3. Which was easiest to fix when it went wrong?
4. Would your team accept learning a new language for this?

## Reading the results

Report the middle person's result, how many people improved, and the spread, for each pair of versions.

| Result | Direction |
| --- | --- |
| Volley takes at least 20% less time than Rust, leaves fewer mistakes than Lua, and people choose it | Build Volley |
| Lua is as usable, safe, maintainable and quick to change as Volley, with much less underneath | Seriously consider shipping the library for Lua |
| Rust does as well across the tasks | Consider a Rust library or plugin |
| Volley mainly helps the designers | Consider a scripting environment for designers |
| Unclear | Say so. Fix what confused people, and keep going if the work is still teaching something |
