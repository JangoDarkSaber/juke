# The short study

> **Archived.** It was never carried out. Begin every command with `cd history`, which is also where every path begins.

One person can run this, in 40 minutes per participant. It is a first look with 4 to 8 people, not proof. The larger study is kept in [full-study.md](full-study.md) for when there are enough people.

There are two kinds of session. A person can do either one, or both on different days.

| | Reading | Building |
| --- | --- | --- |
| Question | Can people tell what the code does, and where to change it? | How much faster is one version, and where do people get stuck? |
| Compares | Today's Volley, the proposed Volley and Lua | Rust and Lua now, and Volley once the simpler version exists |
| Needs | Paper | A computer with everything built |

The reading pages, script and answers are kept outside this repository, so that nobody who reads the code sees them first.

## The building session

| Minutes | What happens |
| --- | --- |
| 5 | Welcome. "We are testing the tools, not you. Please think out loud." |
| 15 | First version: read its guide for 3 minutes, then one task for up to 12 |
| 15 | Second version: the same, with the other task |
| 5 | Questions |

Use tasks 3 and 6 from [tasks.md](tasks.md). They are about the same size and change the same part of the game. Swap the order from person to person:

| Person | First | Second |
| --- | --- | --- |
| 1, 5 | Rust, task 3 | Lua, task 6 |
| 2, 6 | Lua, task 3 | Rust, task 6 |
| 3, 7 | Lua, task 6 | Rust, task 3 |
| 4, 8 | Rust, task 6 | Lua, task 3 |

Give people a language they can use. Someone who has never seen Rust cannot do a Rust task in 12 minutes, so leave Rust out for them, and record that you did.

**Guides:** [lua-guide.md](lua-guide.md) and [volley-guide.md](volley-guide.md). For Rust, show `rust_host/src/gameplay.rs` and let them use anything public.

### Before each session

1. Build everything the day before: `cargo build --workspace`, and `cargo install dioxus-cli --version 0.7.12 --locked` for Rust.
2. Open the game file and its guide side by side, in an editor that shows errors.
3. Turn AI assistants off.

| | Rust | Lua | Volley |
| --- | --- | --- | --- |
| Start | `dx serve --hot-patch -p rust_jump_lab --features hot` | `cargo run -p lua_jump_lab -- --log` | `cargo run -p volley_jump_lab -- --log` |
| Edit | `rust_host/src/gameplay.rs`, `game/player.ron` | `game/player.lua` | `game/player.vol` |
| Check task 3 | `cargo trial rust 3` | `cargo trial lua 3` | `cargo trial volley 3` |
| Reset | `git restore game rust_host` | `git restore game` | `git restore game` |

### Write down

One row per task in [results-template.csv](results-template.csv): minutes until the check passes (12 if it never does), mistakes, restarts and help. Note what they say when they are confused.

At the end, ask:

1. Which of the two would you carry on with, and why?
2. What would have to change for you to pick the other one?

## Reading the results

The target for Volley is **20% less development time than Rust**. Work out each person's time in one version divided by their time in the other, and report three things together:

- the middle person's ratio
- how many people were faster, such as "5 of 6"
- the fastest and slowest ratios

Do not report an average alone. With six people and no real difference, luck alone reaches the 20% target about one time in five, and reaches it with at least five people faster about one time in twelve.

So this study can point out what confuses people and show a very large difference. It cannot confirm a 20% one. **Unclear is a normal result here, and no reason to stop building.**

People who built any of this do not count as participants, and neither does an AI.
