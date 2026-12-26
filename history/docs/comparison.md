# Volley, plain Rust and Lua, compared

> **Archived.** Measured with Volley, before Juke was compiled to native code. The speed of Juke is in [benchmarks](../../benchmarks/README.md).

The jump lab exists three times: with its gameplay in Volley, in plain Rust and Bevy, and in Lua. Scene, controls, physics and file watching are shared code. This page is what a machine can measure. Whether people work better in one of them is a question for [the trial](../trial/README.md).

**The short version**

- **Lua matches Volley on live editing.** Both took in all six trial solutions while the game ran, and 10,000 generated edits each without a silent fault. Rust with hot patching took in two of the six.
- **Lua needs less than a quarter of the code underneath:** 817 lines of library and connecting code, against 3,641 for Volley. Lua itself comes on top, but other people maintain it.
- **Volley notices mistakes earlier.** Of ten easy mistakes it refused nine when saving. Lua refused one, found five only when that code ran, and never noticed four. A free type checker brings that to four in the editor, two when run and four never.
- With the same kind of library, Volley's gameplay is about as short as Lua's: 42 lines and 33. Without one it was 62.
- Volley is now about twice as fast as Lua with many characters. Both are far slower than Rust.

So the case for Volley over Lua is no longer live editing. It is **catching mistakes before they reach the game**, and whatever people turn out to prefer.

Measured on 24 December 2026 on a two-core Linux machine with no graphics card, with Rust 1.100.1, Bevy 0.20.1 and Lua 5.4.9. A normal development computer will be faster. The ratios matter more than the numbers.

## Same behavior

`rust_host/tests/parity.rs` plays all three with the same controls. Over 30,000 random ticks at four tick rates, positions stayed within 0.02 mm. The tests also cover jump height, dash distance, late jumps, live settings, broken saves, and removing a player in mid-dash.

Volley's library is held to more than that. The longer player from before it existed is kept in `browser/player.vol`, and both must put every player in exactly the same place, to the last bit.

There is one known difference. When a jump lasts an exact number of ticks, rounding decides which tick it lands on, and Lua can land one tick later than the other two.

Writing the tests also found a fault in the first two versions. Rounding could cost a player the last tick of the late-jump allowance: at 30 and 240 ticks a second in Volley, and at 60 and 240 in Rust. Both now have a one-line correction. The two copies of the gameplay in Draft 2.1 do not have it yet. Both libraries count whole ticks, so gameplay code no longer has to think about it.

## Size and what is underneath

Lines of code, without blank lines, comments or tests.

| | Volley | Rust | Lua |
| --- | --- | --- | --- |
| Gameplay and its numbers | 42 | 193 | 33 |
| Gameplay library | In the runtime, about 410 | 0 | 544 |
| Connecting it to Bevy | 384 | 23 | 273 |
| Compiler and runtime we maintain | 3,257, with the library | 0 | 0 |
| Maintained by others | Nothing | Bevy only | Lua (29,000 lines of C) and mlua (31,000 of Rust) |

**Most of the difference in length came from the library, not the language.** Clocks, boosts, falling and sliding took Volley from 62 lines to 42 without any new syntax. The nine lines that are left between Volley and Lua are mostly types, checks that a player is still there, and the check that a dash could start.

The solutions to the six trial tasks are now nearly the same size in Volley and Lua, from 1 to 9 new lines each. In Rust they take 1 to 27.

Volley's library is smaller because reloading, tasks and removing objects were in its runtime already. Part of its 410 lines is the checking that Lua does not do. It was 287 lines before effects could be held and `needs` was added, on 25 December. The Lua library has not had the corrections that came with them. See [the principles](principles.md).

Of the 544 lines in the Lua library, 192 take in edited files, 114 are what the host calls, 80 run functions that take time, 55 define kinds of object, and the rest are clocks, vectors and movement. The editor also gets 108 lines that describe the library to it. Those never run.

**The Lua library is new code with its own faults.** Writing its tests found five, all fixed. In one, a single character with a broken speed stopped the whole game. In another, the guard against endless loops mistook a save with thousands of characters for an endless loop. Volley's runtime went through the same stage, with more code to go wrong.

## Live editing

### What reaches a running game

Each solved trial task was saved into a running game, and then the new behavior was tried. `trial/check-solutions.sh` repeats this for Volley and Lua.

| Task | Volley | Lua | Rust with hot patching |
| --- | --- | --- | --- |
| Jump height | Live | Live | Live, through the settings file |
| Double jump | Live | Live | Live |
| Dash cooldown | Live | Live | Old behavior until restart |
| Hard landing | Live | Live | Old behavior until restart |
| Speed boost | Live | Live | Old behavior until restart |
| Three dashes | Live | Live | Old behavior until restart |

In the four Rust cases the tool said the patch succeeded, the game kept running, and nothing changed. These solutions add components or systems, which is the usual way to write them in Bevy. Hot patching replaces the code of systems that already exist. It does not run the setup code again or give existing players new components. Someone who knows this can write some of these changes in a form that patches, as the double jump shows.

### Ten thousand edits

`rust_host/tests/live_edits.rs` changes numbers and code, adds, removes and renames what players remember, and saves broken files, all in the middle of play. It works out for itself where both players should be, and compares every tick. Neither language had a fault. Breaking the Lua library on purpose in five ways made the test fail each time.

### The hard cases

| Edit | Volley today | Lua |
| --- | --- | --- |
| Something new to remember | Existing players get its starting value | The same |
| A new name | Kept, if the file says what the old name was | The same |
| A different type | Refused | Starts over, with a message |
| Removing something that running code may use | Waits, only if that code really uses it | Waits for anything running on that kind of object |
| A loop that never ends | Volley has none yet | Takes in the edit at its next round, if it was started with `loop`. Otherwise it keeps the old code, and a message says so after 5 seconds |
| A value changed at the top of the file | Cannot happen | Kept if its name and type stay the same. Otherwise lost, with a message |

Lua itself does none of this. A plain reload would lose or mix up state in most of these rows. The 192 lines that prevent it are the part of the library most likely to need care later.

## When a mistake is noticed

`rust_host/tests/mistakes.rs` makes the same ten mistakes in Volley and Lua. The Rust and type checker columns were checked by hand.

| Mistake | Volley | Rust | Lua | Lua with a type checker |
| --- | --- | --- | --- | --- |
| A missing bracket | Saving | Compiling | Saving | Editor |
| A misspelled setting | Saving | Compiling | When it runs | Editor |
| A misspelled variable | Saving | Compiling | When it runs | Editor |
| Text where a number belongs | Saving | Saving the settings | When it runs | Editor |
| A missing argument | Saving | Compiling | When it runs | When it runs |
| A function that does not exist | Saving | Compiling | When it runs | When it runs |
| A time where a speed belongs | Saving | **Never** | **Never** | **Never** |
| A speed used as a distance | Saving | **Never** | **Never** | **Never** |
| Asking about the button, not whether it is pressed | Saving | Cannot be written here | **Never** | **Never** |
| Wrong logic, such as a longer dash | **Never** | **Never** | **Never** | **Never** |

"When it runs" means that the game is already using the broken code. The message names the line, and everything that does not run that code carries on.

The type checker is `emmylua_check` 0.25.1, reading `game/types/gameplay.lua`. Run it with `emmylua_check game`. An editor with a Lua language server uses the same file. Two mistakes escape it because functions that take time are started by name, as in `self:start("dash")`.

## Finding out why something happened

| | Volley | Rust | Lua |
| --- | --- | --- | --- |
| An error while playing | Line and message | Line and message, but the whole game stops | Line, message and the calls that led there |
| Pausing on a line and stepping | No | Yes, with a normal debugger | Debuggers exist for Lua 5.4. None has been tried here, and our guard against endless loops uses the same hook they need |
| What the library did by itself, such as stopping an attack | The last 200 are kept with the reason, and the terminal shows them | Not applicable | The last 50 are recorded, with the reason |

## Speed

Microseconds per tick with nothing drawn, average and 99th percentile. At 60 frames a second there are 16,667 to spend.

| Players | Bevy alone | Rust | Volley | Lua |
| --- | --- | --- | --- | --- |
| 2 | 164 / 235 | 272 / 382 | 174 / 243 | 183 / 261 |
| 100 | 166 / 234 | 275 / 386 | 283 / 389 | 376 / 962 |
| 1,000 | 166 / 239 | 301 / 415 | 1,280 / 2,341 | 2,451 / 9,925 |
| 10,000 | 177 / 245 | 486 / 2,033 | 11,869 / 22,793 | 23,725 / 113,953 |

Five minutes with 300 players:

| | Average | Slowest 1 in 1,000 | Slowest |
| --- | --- | --- | --- |
| Rust | 270 | 495 | 5,187 |
| Volley | 499 | 1,045 | 2,378 |
| Lua | 770 | 3,114 | 3,551 |

Both languages stay inside the proposed budget of 4 ms in 99.9% of ticks and 8 ms at worst. Lua is less even. Its slowest ticks are the ones where every player starts a dash at once, because starting a function that waits costs more there.

Before it had a library, Volley was about as fast as Lua. The library does in Rust what the player used to do step by step in Volley. The slowest tick of all is one measurement in 18,000 and changes from run to run, as Rust's shows.

Neither has had much speed work. LuaJIT and Luau are faster kinds of Lua, and have not been tried. `cargo bench-both` repeats these tests.

## Time to see a change

| Change | Volley and Lua | Rust |
| --- | --- | --- |
| A number | Under 0.1 s, game keeps running | Under 0.1 s, game keeps running |
| Code inside a function | Under 0.1 s, game keeps running | 1.4 s with hot patching, game keeps running |
| The same, without hot patching | | 1.7 s to build and 0.3 s to open. The game starts over |
| The same, with Bevy linked dynamically | | 0.9 s to build and 0.3 s to open. The game starts over |

Larger patches, such as the trial tasks, took 7 to 9 seconds in Rust.

The first development build of Bevy takes 9 to 12 minutes for every version. A build for hot patching takes 12 more. After that, Volley's runtime builds in 3 seconds, and Lua with its host in 13. A designer who is given a built game compiles nothing in Volley or Lua.

## What these numbers cannot say

- **Claude wrote all three versions**, both libraries and the tests. Someone who works in Bevy or Lua every day might do better, and should try. An experienced Lua developer should review `game/player.lua` and `lua_host/src/gameplay.lua` before anyone is tested on them.
- The lab is tiny. Large projects patch more slowly in Rust, and nobody knows how either library behaves there.
- Ten mistakes are a sample chosen by the author, not a measure of how often people make each one.
- Nobody else has used Volley or either library. None of this shows that people prefer either.
