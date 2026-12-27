# Architecture review, 27 December 2026

The compiler and its runtime have 7,563 lines, close to the 8,000 at which we wanted to stop and look. This is that look. **It recommends, and changes nothing.** Every recommendation would be a pull request of its own, and which of them happen is not decided here.

All of `compiler/` and `runtime/` was read for it, at commit `619a702`. What was counted or timed says so. The rest is judgment.

## In short

**The way through the compiler is right, and should stay:** text, tree, a checked form in between, shortcuts, C. The files depend on each other in one direction only. Juke and its C interface need no crate from anybody else. A model as simple as it can be plays random games against the compiled code.

**No rewrite is needed. Five things will hurt soon if they stay as they are:**

1. What the compiler knows about a function (the facts) is noted by hand in about 50 lines all over `check.rs`. Forgetting one is a silent mistake, and most of these mistakes would lead to wrong results or broken memory. *Being done next.*
2. `c.rs` should only write C, but it still decides six things. One of them tells the C compiler that no two objects' turns touch the same value. If that were ever wrong, results would be wrong without a word.
3. The number that identifies a program is made from how the compiler's own structures print. So a harmless change inside of the compiler can make every recorded game invalid.
4. A part with functions that no object uses is refused. So a library of parts cannot be checked by itself.
5. Generated C is full of positions: numbers of functions, lines and texts. One more line in one function changes a third of all C functions. That stands in the way of compiling only what has changed.

## How it is organized

| File | Lines | What it does | Verdict |
| --- | --- | --- | --- |
| `syntax.rs` | 552 | Text to tree | Good. Stops at the first error, which is fine for now |
| `check.rs` | 2,383 | Six jobs, see below | 42% of the compiler. Right in what it does, too much in one place |
| `ir.rs` | 423 | The form in between, and the facts | Good, and the most valuable file. What it lacks is a number for the program that does not depend on how it prints |
| `shortcuts.rs` | 202 | Rewrites of that form | Good. This is how the other decisions should look |
| `c.rs` | 1,375 | Writes C, and decides things | Deciding should go. See below |
| `toolchain.rs` | 148 | Runs the C compiler | Good |
| `world.rs` | 526 | Running it from Rust, live edits | Good. Repeats five structures of the runtime, and nothing checks that they are the same |
| `juke_rt.c`, `juke_rt.h` | 1,939 | Objects, tasks, undoing, lists, movement, touching, live edits | Good, in clear parts. The library's own code sits in the middle of it |

**`check.rs` does six jobs:** where every value is kept, the built-in library, names with types and units, who is certain to be there, writing the form in between, and noting the facts. They share one state, so whoever changes one has to know all of them. The two longest functions have 393 and 249 lines.

**`c.rs` decides six things that belong into a step before it:** which updates can do several objects at once, which lists change their length, which kinds are made, which functions run in a loop, which lists and fields are asked for once, and which numbers are whole. To find out one of them, it writes the whole text again until nothing changes any more.

## What is there twice

| What | Where | What can go wrong |
| --- | --- | --- |
| What a function changes | Facts in `check.rs`, by name on the tree (`all_sets`), and again in `c.rs` (`reshaped`, `rewritten`, `made`) | They can disagree. Four of the walks in `c.rs` and one in the model pass over a statement that they do not know, without a word |
| Going through all statements | Seven times by hand in `c.rs`, next to `inner`, `sets`, `waits` and `any` in `ir.rs` and `Ask` in `shortcuts.rs` | Only those in `ir.rs` and `shortcuts.rs` make a new statement impossible to forget |
| `+=`, `-=`, `*=`, `/=` | Two lists in `check.rs`, for fields and for items | Little |
| Which list a part is in | Known in `check.rs`. `c.rs` gets it back by taking the function's name apart (`list_of`) | A change to how names look would break code |
| Limits: a million seconds, 16,777,216, four needs | `check.rs`, `c.rs`, `juke_rt.h` and the model | A change in one place only. The model has them on purpose, because it must not trust the others |
| `Input`, `Move`, events, messages and refusals | `juke_rt.c`, `world.rs`, the C interface and Bevy's side of it | The last two check their sizes. The first two do not check each other |

## What it depends on

- **Inside:** one direction, no circles. `ir` needs only `syntax`. `check`, `shortcuts` and `c` need `ir`, and never each other. `toolchain` and `world` put them together. Every module but `world` is open to everyone who uses the crate, and what is in `world` is handed on. But only that and the C interface are meant as promises. Nothing says so.
- **Outside:** nothing but a C compiler, on the machine of whoever plays, too. Only the Bevy integration brings crates, about 340 of them, and Juke never needs it.
- **On clang and GCC** we depend more than it looks. They have to leave the order of calculations alone, which we ask for with settings. And they believe us when we say that a loop touches nothing twice (`V_MANY_AT_ONCE`).

## How it is tested

Measured on two shared cores: 118 tests of the language and the compiler in 190 seconds. About half of that is the C compiler.

**What is strong:** the model, random games that are compared after every tick to the last bit, recorded games, and the reference from before Juke.

**What is weak:**

- **Compiler and model share the parser, the checker and the form in between.** That is 3,358 of 5,624 lines. If the checker misunderstands a rule, both are wrong in the same way. Only results worked out by hand and the old reference would show it, and the reference knows no loops, lists, making or touching.
- **Nothing checks the facts.** The tests only notice a wrong fact if a random game happens to run into it. In one place the model even relies on one of them: whether a loop makes a copy of its list. That copy counts as work, so if the fact were missing, both would let a step go on that has to stop. An independent review has found this, and it is easy to reproduce.
- **Mistakes planted on purpose** have shown several times what the tests do not notice. Each time that was a script for one day. Nothing in the repository repeats it.
- Nothing has run on macOS and Windows since pull request #17, because of the bill.

## Is it ready for modules?

Not yet. What stands in the way, in the order in which it would come up:

1. `check` takes one text. Kinds, functions, fields and texts are numbers in one list for the whole game, and the order of the file decides who acts first.
2. **A part is checked only where an object has it, once for every such object.** The gem game has 32 functions, and 46 are checked. In a library, mistakes would be found by whoever uses it, and not by whoever wrote it. A library that nobody uses yet does not compile at all. A file with nothing but parts is refused, because taking one while a game runs would empty the level. That has to stay for live edits. And next to an object, a part with functions needs somebody who has it: `no object has a Health, so nothing can use it yet`.
3. Names have no owner. Two modules with a `Health` each would be one mistake.
4. What a module promises to others is written down nowhere. The facts are the right start for that.

**One decision helps now:** copies of a part for every kind that has it make fields quick to reach, and should stay. But checking a part and copying it are two things. The first can be done once, with what the part itself says about its owner.

## Is it ready for compiling only what has changed?

No, but the way there is short. Measured with clang 18, for editing:

| | Milliseconds |
| --- | --- |
| Everything that Juke itself does for the gem game | 2.4 |
| The C compiler with an empty file: starting, reading the header, linking | 55 |
| The C compiler with the gem game | 138 |

So at most 83 of 138 milliseconds can be saved by compiling less, and the other 55 only by linking in another way or not at all. **Juke's own steps are quick enough. They need no memory of earlier results, now or for games ten times as large.**

What an edit to the gem game changes in the C text, leaving out `#line`:

| Edit | C functions that stay the same, word for word |
| --- | --- |
| Another number in one function | 64 of 65 |
| One more line in one function | 43 of 65 |
| One more field | 41 of 65 |
| One more function | 23 of 66 |

The first line shows what is possible. The others show what is in the way: functions are called `Wolf_foe_hurt_18`, where 18 is their place in the game, messages carry the number of a line, and fields are found by position.

Three things have to be in place first: C functions with names that stay, lines and positions in tables instead of in the code, and facts to compare by. A function has to be compiled again if its own text or a fact that it relies on has changed. The compilers, their settings and the runtime belong into that comparison too. Otherwise old results come back where they do not fit any more.

## Recommendations

In the order in which I would do them. **Size** is a guess.

| | What | When | Size | Risk |
| --- | --- | --- | --- | --- |
| 1 | **Facts in one place,** found from the form in between, and checked by the model | Now, before testing many at once | Medium | Low: old and new can be compared for every program |
| 2 | **Let `made`, `reshaped` and `rewritten` in `c.rs` go,** once the facts say the same | Right after 1 | Small | Low: the C text has to stay the same |
| 3 | **Move "several objects at once" out of `c.rs`,** with a reason where it is not done, and a check in the model that no two turns touch the same value | Before GCC does several objects at once | Medium | Medium: this is where a mistake is worst |
| 4 | **Check that `world.rs` and the runtime have the same structures:** size, alignment and where every field is | Any time | A few lines | None |
| 5 | **Keep the planted mistakes** as a script in the repository, one for the facts and shortcuts to begin with | With the next optimization | Small | None |
| 6 | **A number for the program that is defined,** and does not come from how the compiler prints | Before modules, on its own | Small | All recordings get a new number once. See below |
| 7 | **Check a part by itself,** apart from copying it | First step of modules | Medium | Medium: messages must not get worse |
| 8 | **Divide `check.rs` by its jobs:** places, library, names and types, writing the form | With 7, by moving and nothing else | Medium | Low, but every open branch would clash |
| 9 | **The library in one file of the compiler and one of the runtime** | As the roadmap says, with modules | Medium | Low |
| 10 | **Names that stay in the C text, and lines in a table** | Before compiling only what has changed | Medium | Low |
| 11 | **Say which Rust modules are promises** | Before somebody else uses the crate | A few lines | None |

**What I would not do:**

- **Rewrite `c.rs`, or put another form between `ir` and C.** The decisions can leave one at a time.
- **Build a framework for optimizations,** with a list of passes and settings. Two or three functions that are called one after the other are easier to read.
- **Remember results inside of Juke's own steps.** They take 2% of an edit.
- **Divide the compiler into several crates.** That solves no problem that we have.
- **Divide `check.rs` now.** It would clash with the facts and bring nothing until modules begin.

## What only you can decide

**The number of a program (6).** It is part of the number that says whether two worlds are in the same state, and so of every recorded game. Today, renaming something inside of the compiler would change it for every game. A definition of its own ends that, but all numbers change once. The earlier, the fewer recordings there are. Now it would be two.
