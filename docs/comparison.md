# Volley and plain Rust, compared

The jump lab exists twice: once with its gameplay in Volley, once in plain Rust and Bevy. Scene, controls, physics and file watching are shared code. This page is what a machine can measure. Whether people work better in one of them is a question for the trial.

**The short version**

- Rust with Bevy's hot patching is a strong baseline. Many gameplay edits reach the running game in about 1.4 seconds.
- Volley's advantage is **which** edits reach the running game. Volley applied all six of the trial's behavior and tuning changes live. Rust applied two, and silently kept the old behavior for the other four until a restart.
- Volley's gameplay code is shorter, but only because about 3,100 lines of runtime and connecting code sit underneath it.
- Rust is far faster with many players. With 10,000, Volley misses 60 frames a second and Rust does not come close to the limit.

Measured on 24 December 2026 on a two-core Linux machine with no graphics card, Rust 1.100.1 and Bevy 0.20.1. A normal development computer will be faster. The ratios matter more than the numbers.

## Same behavior

`rust_host/tests/parity.rs` plays both versions with the same controls. Over 30,000 random ticks at four tick rates, positions stayed within 0.02 mm. The tests also cover jump height, dash distance, late jumps, live settings, broken saves, and removing a player in mid-dash.

Writing them found a fault in both versions. Rounding could cost a player the last tick of the late-jump allowance: at 30 and 240 ticks a second in Volley, and at 60 and 240 in Rust. Both now have the same one-line correction. The two copies of the gameplay in Draft 2.1 do not have it yet.

## Size

Lines of code, without blank lines, comments or tests.

| | Volley | Rust |
| --- | --- | --- |
| Gameplay and its numbers | 62 | 193 |
| Connecting it to Bevy | 358 | 23 |
| Compiler and runtime | 2,769 | 0 |

Rust's 193 lines are 95 of gameplay, 90 that load the settings and let one player override them, and 8 of settings. Volley gets loading, overrides and unit checks from its runtime, for every number, without any code in the game. The Rust version supports an override for jump speed only.

## Time to see a change

| Change | Volley | Rust |
| --- | --- | --- |
| A number | Under 0.1 s, game keeps running | Under 0.1 s, game keeps running |
| Code inside a function | Under 0.1 s, game keeps running | 1.4 s with hot patching, game keeps running |
| The same, without hot patching | | 1.7 s to build and 0.3 s to open. The game starts over |
| The same, with Bevy linked dynamically | | 0.9 s to build and 0.3 s to open. The game starts over |

Larger patches, such as the trial tasks below, took 7 to 9 seconds in Rust. Checking and compiling the whole Volley file takes under a millisecond. The rest of its time is noticing the save and drawing the next frame.

### What reaches a running game

Each solved trial task was saved into a running game, and then the new behavior was tried.

| Task | Volley | Rust with hot patching |
| --- | --- | --- |
| Jump height | Live | Live, through the settings file |
| Double jump | Live | Live |
| Dash cooldown | Live | Old behavior until restart |
| Hard landing | Live | Old behavior until restart |
| Speed boost | Live | Old behavior until restart |
| Three dashes | Live | Old behavior until restart |

In the four Rust cases the tool said the patch succeeded, the game kept running, and nothing changed. These solutions add components or systems, which is the usual way to write them in Bevy. Hot patching replaces the code of systems that already exist. It does not run the setup code again or give existing players new components. Someone who knows this can write some of these changes in a form that patches, as the double jump shows, by adding fields to components that already exist.

### When the change is wrong

| Mistake | Volley | Rust |
| --- | --- | --- |
| Gravity not multiplied by time | Refused: "Line 48: Cannot subtract Acceleration from Speed" | Compiles. The player cannot jump |
| A time where a speed belongs, in the settings | Refused, and names both units | Refused as badly formed text |
| A wrong type in the code | Refused with a line number | Refused by the compiler with a line number |

Rust can check units with an extra library or hand-made types. The baseline uses plain numbers for speeds because most Bevy projects do.

## Build time

| | Time |
| --- | --- |
| Bevy, first build for development | 9 to 12 min. The same for both versions |
| Bevy, first build for hot patching | 12 min, on top of that |
| Volley's runtime | 3 s |

A Volley designer who is given a built game never compiles anything. A Rust gameplay change always needs the Rust tools.

## Speed with many players

Microseconds per tick, average, with nothing drawn. At 60 frames a second there are 16,667 to spend.

| Players | Bevy alone | Rust | Volley |
| --- | --- | --- | --- |
| 2 | 167 | 281 | 184 |
| 100 | 169 | 284 | 385 |
| 1,000 | 170 | 318 | 2,201 |
| 10,000 | 180 | 487 | 21,910 |

Each extra player costs about 2 microseconds in Volley and about 0.03 in Rust. That is fine for a few hundred characters and not for thousands. Volley's runtime interprets its code and has had no speed work beyond one fix: this test first showed costs growing with the square of the number of players, which was a fault in how the runtime looked things up.

`cargo bench-both` repeats this test.

## What these numbers cannot say

- **Claude wrote both versions**, and Volley's runtime too. Someone who works in Bevy every day might write a shorter or more patchable Rust version, and should try.
- The lab is tiny. Large projects patch more slowly in Rust, and nobody knows yet how Volley's checks behave there.
- Nobody else has used Volley. None of this shows that people prefer it.
