# Trial: is Volley worth building?

People make the same seven changes to the same game, once in Volley and once in Rust with Bevy. The results decide what Volley becomes. Until then, no new language features.

- [tasks.md](tasks.md) is what each person reads.
- [volley-guide.md](volley-guide.md) is the only Volley documentation they get. For Rust they may use anything public.
- [results-template.csv](results-template.csv) is what you fill in.
- `solutions/` and `planted/` are for you. Do not show them.

## Who to invite

At least one of each, and more if you can:

1. An experienced Rust developer
2. A gameplay programmer who works in C# or GDScript
3. A game designer with little programming experience

Three people can show where each version hurts. They cannot prove that one is better, so treat a close result as a tie.

## Order

Doing a task once makes it easier the second time, whatever the language. So split the tasks into set X (1, 2, 3, 6) and set Y (4, 5, 7), and hold two sessions on different days.

| | Session 1 | Session 2 |
| --- | --- | --- |
| First person, third person, … | X in Volley, then Y in Rust | X in Rust, then Y in Volley |
| Second person, fourth person, … | X in Rust, then Y in Volley | X in Volley, then Y in Rust |

**Compare speed using session 1 only**, because nobody has seen those tasks before. Session 2 lets everyone try both versions on everything, so ask which they prefer at the end of it.

With three people, each task gets only one or two first tries in each version. Invite six if you want speed numbers you can lean on.

## Before a session

1. Build everything, so nobody waits for the first build: `cargo build --workspace`.
2. Install the Rust version's live editing tool: `cargo install dioxus-cli --version 0.7.12 --locked`.
3. Open the game file and the guide side by side. For Rust, open `rust_host/src/gameplay.rs` and `game/player.ron` in an editor with rust-analyzer working.
4. Turn AI assistants off. They know Rust well and have never seen Volley. That is a real cost of adopting a new language, so test it separately: let each person redo one task with their usual assistant.

## Running a version

| | Volley | Rust |
| --- | --- | --- |
| Start | `cargo run -p volley_jump_lab -- --log` | `cargo run -p rust_jump_lab -- --log` |
| Start with live code changes | The same | `dx serve --hot-patch -p rust_jump_lab --features hot` |
| Edit | `game/player.vol` | `rust_host/src/gameplay.rs` and `game/player.ron` |
| Check a task | `cargo trial volley 2` | `cargo trial rust 2` |
| Reset for the next task | `git restore game` | `git restore game rust_host` |

[docs/comparison.md](../docs/comparison.md) lists what live code changes can and cannot do in Rust. Tell the Rust testers before they start.

**Task 7:** before they begin, plant the mistake with `patch -p1 < trial/planted/volley.patch` or `trial/planted/rust.patch`. For Volley, start the game first and then plant it, so that they meet the refused save.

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

## At the end of session 2, ask

1. Which version would you choose for your next game, and why?
2. What would have to be true for you to pick the other one?
3. Which was easier to fix when it went wrong?
4. Would your team accept learning a new language for this?

## Decide the rules now

| Result | Direction |
| --- | --- |
| Rust does as well across the tasks | Build a Rust library or plugin |
| Volley clearly improves gameplay development | Pursue Volley as a gameplay language |
| Volley mainly helps the designers | Pursue a designer-focused scripting environment |
| People run into the engine boundary itself | Reconsider the engine tier |

Suggested meaning of "clearly improves", to settle **before** the first session:

- In session 1, the typical (median) time in Volley is a third shorter or better on tasks 2 to 6, with no more mistakes.
- The Rust developer and the gameplay programmer would both choose it for a real project.

If only the designer meets both, that is the third row. Anything less is the first row: a language has to be much better to be worth its cost, not slightly better.
