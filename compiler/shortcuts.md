# Shortcuts, and how the compiler becomes certain

A shortcut makes a game faster, and nobody can notice it from inside of the game. The compiler finds out by itself where one may be taken. Nobody has to write anything for that, and where the compiler is not certain, everything stays as it was.

[shortcuts.rs](shortcuts.rs) has them. This page says what they rest on, who checks them, and what we have learned from Rattle, Anthropic's language for verified systems code.

## The first one: reading by row

A loop over `all(Foe)` knows in which row everybody is. So `foe.place` does not have to find out where the link `foe` leads to. For that, one thing has to be certain: **from the beginning of a turn of the loop to its end, the name leads to the object in this row.**

| What could go wrong | Why it does not | Where that is made sure |
| --- | --- | --- |
| The name gets another value, as in `foe = other` | The compiler looks for that in the whole loop. If it finds one, this loop looks everybody up | `Why::Renamed` |
| The loop waits, and goes on in a later step, when everybody can be somewhere else | The language does not allow that. The compiler looks again all the same, in case it ever does | `Why::Waits` |
| Somebody is destroyed in the middle of a turn | `destroy` takes a note. Whoever it is leaves when the step is over | The runtime, `finish_step` |
| Rows close up when somebody has left | That happens at the end of the tick | The runtime, `sweep` |
| `make` needs more room, and all fields of that kind move in memory | The compiled code asks for their address at every single access | `c.rs`, `V_AT` |
| The same object is known under two names, and one of them changes it | No value is kept. Each access reads the memory, and the C compiler is never told that two names are different objects | `c.rs` |
| A live edit comes in between | It comes between two ticks, and no loop over everyone lasts that long. A task in older code has that version's own table of kinds and fields | The runtime, `vr_adopt` |
| A step fails and has to be put back | The same address is written down as before | `c.rs`, `v_set_num` and the others |

The order of things, the number of turns that are counted, and the lines in messages do not change. So the limits of a step end it in the same place.

`juke steps FILE` says at the end what became of every loop over everyone, and why.

### What it brings

From 26 December 2026, on two shared Intel Xeon processors in the cloud. The middle of three runs of `cargo bench --bench shortcuts`, which plays every game with and without the shortcut in turns:

| | Before | By row | Times as fast with clang 18 | With GCC 14 |
| --- | --- | --- | --- | --- |
| Everybody looks at everybody, 100 enemies, nanoseconds for each look | 4.26 | 2.86 | **1.5** | **1.9** |
| The same with 1,000 enemies | 3.75 | 2.38 | **1.6** | **2.1** |
| The gem game with 30 wolves, microseconds for a whole tick | 3.10 | 2.23 | **1.4** | **1.5** |
| With 100 wolves | 38.1 | 23.8 | **1.6** | **1.8** |
| With 300 wolves | 355 | 209 | **1.7** | **1.9** |
| The gem game as it is, with 3 wolves | 0.36 | 0.34 | No difference that can be told | No difference |
| A part that 2, 8 or 16 kinds have, nanoseconds for each turn | 18, 25, 29 | 14, 13, 14 | **1.3, 1.9, 2.1** | **2.1, 1.8, 1.6** |
| Compiled for editing: the enemies | 69.6 | 60.2 | 1.15 | 1.13 |
| Compiled for editing: the gem game with 100 wolves | 746 | 702 | 1.06 | 1.08 |

And what it costs:

| | Milliseconds to compile, clang | GCC | Bytes of machine code, clang | GCC |
| --- | --- | --- | --- | --- |
| The gem game, for editing | 143 → 142 | 160 → 158 | 57,597 → 56,713 | 57,955 → 57,628 |
| The gem game, for playing | 765 → 746 | 1,028 → 1,013 | 46,516 → 45,940 | 52,383 → 52,935 (+1.1%) |
| The enemies, for playing | 132 → 125 | 127 → 117 | 5,108 → 4,923 | 5,435 → 5,163 |
| A part that 8 kinds have, for editing | 79 → 75 | 66 → 59 | 18,682 → 14,525 | 18,609 → 16,039 |
| **A part that 8 kinds have, for playing** | 152 → 130 | **154 → 265 (+72%)** | 10,434 → 9,440 | **11,795 → 17,591 (+49%)** |
| A part that 16 kinds have, for playing | 161 → 154 | 197 → 180 | 19,693 → 19,019 | 22,755 → 22,139 |

**One case gets worse.** With GCC, for playing, a loop over a part that about eight kinds of objects have is copied for each kind, because GCC notices that the kind stays the same during a whole turn (`-fthread-jumps`). The loop is 1.8 times as fast, but it takes 0.1 seconds longer to compile, and there is more machine code. Two other ways to write the choice in C came out the same.

Programs without a loop over everyone, such as the jump lab, the guards and the painter, become exactly the same C as before.

## Who checks it

1. **The model.** [tests/model](../tests/model/mod.rs) runs the form in between, and nothing else, as simply as it can be done. It runs a program before and after the shortcuts. At every shortcut it asks whether the link really leads to the row that the loop is at.
2. **The compiled code itself.** With `Speed::Check`, somebody looks after all at every shortcut, and if it leads to another place, the program ends at once.
3. **Random games** (`tests/busy.rs`) are played in both of these ways, with and without shortcuts, and are the same after every tick in the last bit.
4. **Wrong shortcuts.** `tests/shortcuts.rs` plants some and makes sure that the model notices.

**This is testing, and no proof.** It covers the programs that were run. A mistake in a rare case that nobody has played can still be there.

## What Rattle does, and what of it fits Juke

[Rattle](https://github.com/anthropics/rattle) looks like Rust. Its programs can carry proofs, and its compiler is proved from the form in between down to the machine code. It is a research preview from December 2026. This is about the version `237c149`. We have taken ideas from it, and no code.

| | In Rattle | What Juke does with it |
| --- | --- | --- |
| **A form in between with an exact meaning** | Definitions in a proof assistant say what a program in this form does. Everything is proved about that. The step from the text to this form is not proved, and an audit found dozens of mistakes in what is not proved, and none in the proved step from this form to the program, as long as no foreign code takes part | The model is our definition, only as a program that can be run. It is worth keeping as simple as it is. Our weak spot is the same one: compiler and model share the checker, so neither can find a mistake in it. For that there are tests with results worked out by hand, and the reference from before Juke |
| **Contracts, and routine proofs that the compiler finds itself** | A function can say what it needs and what it promises. Whoever calls it relies on that and never looks inside. What finds the proofs is not trusted, because something small checks them | `ir::Facts` are contracts that nobody has to write: what a function reads, what it changes, whether it can fail. A shortcut needs a few facts, and they have names. Either the compiler finds them all, or it takes the long way. Nobody ever has to prove anything by hand |
| **Proved rewrites** | All of them keep to one relation between before and after, so any number of them can follow each other. Which rewrite is worth it is not trusted, and does not have to be. What is given up on stays as it was, with a note that says why | The same rules, tested instead of proved: from the form to the form, `may it` apart from `is it worth it`, the long way with a reason, and a check that does not trust the shortcut |
| **Doing little again after an edit** | Every step writes down what it has read, and runs again only if that has changed. What others can see of a crate is kept apart, so an edit inside of a function reaches nobody else | Not yet. Today the C compiler does everything again after every edit, also after a comment. Facts are what others can see of a function, so they are what a function has to be compared by. Rattle's list of dangers is worth heeding: old results that did not fit any more have made it accept wrong statements. Whatever decides a result belongs into the comparison: the compilers, their settings and the runtime too |
| **Meaning apart from machine code** | Three ways to make machine code keep to the same statement, so they can be mixed within one program | `check.rs` says what is meant, `shortcuts.rs` rewrites, `c.rs` writes. Until now, `c.rs` has also decided things. See below |

**What does not fit.** Types that depend on values, a proof assistant, and proofs next to the code. Rattle needs them because it wants to be certain about every program there can be. In Juke, everything that the compiler cannot find out by itself costs a little speed, and never a word in somebody's game. Our machine code comes from clang or GCC, and we trust them.

## What should become of the facts

**Nothing in this part exists yet.** Each of these belongs to the step that needs it, as a change of its own.

1. **One place that finds facts, and only from the form in between.** Now `check.rs` notes them on the way, in about 50 lines all over the file. Whoever forgets one there makes a silent mistake. *Before testing many at once, because that needs to know that a test cannot fail and changes nothing.*
2. **The model checks the facts too.** They are claims, and it can look at each of them while it plays: does a function that cannot fail really never fail? Does it change only what its facts say? *Together with 1.*
3. **The other decisions move out of `c.rs`,** one at a time: several objects at once, where a list is held, which fields are handed over, which numbers are whole. The first one tells the C compiler that no two turns touch the same value. If that were ever wrong, results would be wrong without a word. *Before GCC gets to do several objects at once.*
4. **New facts,** for all of these: which kinds a function makes, whether it destroys somebody, and which lists it makes longer or shorter. `c.rs` works out two of them for itself now.
5. **Facts are what a module shows to others.** Then a module can be compiled by itself, and compiled again only if its own code or the facts that it relies on have changed. *With modules.*
6. **Contracts that somebody can write, and nobody has to.** They would use the same words as the facts, such as "changes nothing". The compiler already knows the answer, so it can say at once where that is not so. *Long after that, and only if games or systems code show the need.*
