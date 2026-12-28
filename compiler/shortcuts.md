# Shortcuts, and how the compiler becomes certain

A shortcut makes a game faster, and nobody can notice it from inside of the game. The compiler finds out by itself where one may be taken. Nobody has to write anything for that, and where the compiler is not certain, everything stays as it was.

[shortcuts.rs](shortcuts.rs) has them. This page says what they rest on, who checks them, and what we have learned from Rattle, Anthropic's language for verified systems code.

## The oldest one: everybody at once

Many updates only work out values and keep them in the object whose turn it is: a spark falls, a timer runs down. Then it makes no difference who goes first, and a processor can do four or eight objects with one instruction.

**This is the strongest thing that Juke says to a C compiler: no two of these turns touch the same value, so do them in any order.** If it were wrong, results would be wrong without a word. So it is decided in one place, `everybody` in [shortcuts.rs](shortcuts.rs). What it finds goes into `Program::at_once`, and `c.rs` only writes down what is there.

| What could go wrong | Why it does not | Where that is made sure |
| --- | --- | --- |
| A turn looks at somebody else, or changes something of theirs | The facts say that it has to do with nobody but its own object | `InTurn::Others` |
| Somebody can tell in which order it went | Messages, tasks, and whoever comes and goes count as others, too | The tables in [facts.rs](facts.rs) |
| One turn ends in an error, and later ones are done already | An update that can fail is left out. A loop can fail, because it can run too long | `InTurn::CanFail` |
| Something new gets into the language, and this is not true for it | Every statement is named there, with a yes or a no. It does not compile without | `InTurn::DoesMore` |
| Two fields share their memory | Every field of a kind has an array of its own | The runtime, `make_room` |

Who checks it: the model holds every access of such a turn against this, whatever the facts say. And with `Speed::Check` these turns go from the last object to the first, so if the order made a difference, the game would end up elsewhere.

`juke steps FILE` says for the update of every kind whether everybody has it at once, or why not.

### What GCC needs for that

Clang and GCC are told the same. For clang that has been enough from the start. GCC still did everything one by one, in all of 200 random updates of this kind. **So when a game is compiled for playing, GCC gets a loop of its own for them:** it goes over whole groups of 4 objects, or of 16 if there is a yes or no among their fields, and whoever is left over has their turn as before. Now GCC 10, 11, 12, 13 and 14 do all 200 of them several at once.

| What stops GCC | What Juke does about it |
| --- | --- |
| Its own word for it, `ivdep`, only says that it may. With `-O2` it then leaves a loop alone if nobody can say in advance how often it runs | `#pragma omp simd` says that it has to. That is about the order of turns in this one loop, and not about numbers |
| It does not take a jump away if there is a comparison or a division behind it, because the processor can take a note of these, and the game did not ask for it | `min`, `max`, `normalized`, `is_zero`, `within`, `and` and `or` are there a second time without a jump. Both sides are always worked out, and then one of them is taken. What nobody needs is worked out with numbers that are not worth a note |
| It cannot do it with a `_Bool` in memory | Such a field is a number there. A turn looks at it once at its beginning, and writes it down once at its end |
| The processors that every PC can be expected to have cannot compare whole numbers of 64 bits, or turn them into fractions, several at once | A countdown looks at the upper half of a number, which says as well whether it is below zero. A stopwatch puts the number into the last bits of a fraction, which is exact |
| Before GCC 13, it wants to tell `errno` when a root goes wrong | `-fno-math-errno` says that nobody asks for that |

All of that is in one place, at the end of [juke_rt.h](../runtime/juke_rt.h). **The decision who may have a turn at once is still the one above, and it is the same for both compilers.**

**Numbers stay exact.** GCC still may not reorder calculations, leave out a rounding or guess a root: `-ffp-contract=off -fno-fast-math`, as before. `tests/at_once.c` holds everything that is there a second time against the first one, for a million numbers. Zeros, infinities and what is no number at all are among them.

**Nothing is noted in vain.** A processor takes a note when something is not a number, is divided by 0 or gets too large. IEEE 754 calls these exceptions. Juke never looks at them, but a host can have itself stopped by them. So the loop for GCC may not cause one that the same objects would not cause one by one:

- In `if top > 0 and health / top < 0.3`, the division is now done for everybody. If the first half has settled the question, every number in the second half is taken as 0, and what it is divided by as 1.
- Where there is no direction, `normalized` divides by 1 instead of 0. It never turns the length into a `float`, which can be too small for it.
- `<` takes a note of what is not a number. So `min`, `max` and `within` do not ask it about that.

`in_vain` in `tests/at_once.c` tries 5,488 combinations of special numbers for each of these. `nothing_is_noted_in_vain` plays whole games with 48 objects against the same games with a single one. This is only about what the loop adds. **It does not make Juke safe in a host that is stopped by such notes:**

- Dividing by 0 is allowed in a game, and is worth a note with every compiler.
- What stands in the body of an `if` is worked out for everybody if they have their turn at once. That has been so since the first of these shortcuts, for editing and with GCC.
- Clang does not promise anything about these notes, and does cause them in vain.

**For clang, and for editing, nothing changes.** They get to see the same C as before. That was compared for 476 programs.

### What it brings with GCC

From 28 December 2026, on two shared Intel Xeon processors in the cloud, with GCC 14.2. Before and after took turns in one process, and this is the middle of three such runs. The first number is the median in nanoseconds for each object in one tick, and 95% of the ticks stay under the second one. The updates are in [updates.jk](../benchmarks/updates.jk), and all of them are compiled for playing:

| | 10 objects | 100 | 1,000 | 10,000 | 100,000 |
| --- | --- | --- | --- | --- | --- |
| **A spark** falls and bounces: before | 11.2, 14.9 | 7.5, 8.1 | 4.4, 7.4 | 2.3, 2.7 | 2.5, 3.0 |
| Now | 8.4, 9.8 | 1.21, 1.34 | 0.59, 0.64 | 0.55, 0.60 | 1.07, 1.42 |
| Times as fast | **1.3** | **6.2** | **7.4** | **4.3** | **2.3** |
| **A timer** runs down: before | 7.3, 8.6 | 1.67, 1.70 | 1.01, 1.03 | 0.94, 0.97 | 0.93, 1.09 |
| Now | 7.5, 8.7 | 1.02, 1.06 | 0.39, 0.40 | 0.30, 0.31 | 0.29, 0.32 |
| Times as fast | 0.98 | **1.6** | **2.6** | **3.1** | **3.2** |
| **An arrow** flies to its goal, with two roots: before | 12.9, 16.5 | 6.6, 6.8 | 6.0, 6.2 | 6.0, 7.4 | 6.4, 6.6 |
| Now | 13.1, 16.9 | 4.2, 4.3 | 3.5, 3.6 | 3.4, 3.8 | 3.4, 3.9 |
| Times as fast | 0.98 | **1.6** | **1.7** | **1.8** | **1.9** |
| **A fighter** gets better when a countdown is over: before | 7.9, 9.0 | 2.00, 2.13 | 1.35, 1.40 | 1.29, 1.34 | 1.30, 1.62 |
| Now | 8.1, 10.8 | 1.43, 1.48 | 0.82, 0.83 | 0.75, 0.76 | 0.77, 1.10 |
| Times as fast | 0.97 | **1.4** | **1.7** | **1.7** | **1.7** |
| **Smoke** drifts, fades and begins again: before | 8.4, 9.5 | 2.47, 2.64 | 2.02, 2.05 | 1.95, 2.00 | 2.12, 2.58 |
| Now | 8.6, 11.0 | 1.29, 1.34 | 0.60, 0.62 | 0.57, 0.59 | 1.09, 1.43 |
| Times as fast | 0.98 | **1.9** | **3.4** | **3.4** | **1.9** |

With GCC 13 it is 1.5 to 4.7 times as fast from 100 objects on, and with GCC 11 1.3 to 4.2 times. Working nothing out in vain that is worth a note costs the arrow 7% of its time, and the timer 0.05 ns. The sparks and the smoke do not have anything of that kind.

**Questions that many are asked** (see below) had the same trouble if they are about a yes or no, or about `min` and `max`. A crowd of 1,000 of whom half are asleep takes 0.70 instead of 1.34 ns for each look with GCC 14, and one that asks for a box instead of a distance 1.04 instead of 1.99. GCC 11 did not ask several at once at all. With it, the crowd from below is 1.6 times as fast with 100 enemies, and 2.3 times with 1,000.

**Everything else stays as it was:** the crowd, guards and mages, the players of the jump lab and the gem game take the same time as before, within 3% in both directions.

**What got slower:**

- **Small groups, a little.** Whoever is not in a whole group has their turn as before, but somebody has to look whether there is one. That is 2 to 3 ns for each kind in a tick, whatever it does.
- **Updates in which hardly any of the work is needed.** Both sides of every choice are always worked out now, so nothing is saved when the answer is clear from the start. The direction of 1,000 things takes 2.70 instead of 5.28 ns for each if they move, but 2.49 instead of 2.00 if all of them stand still.

**In 80 random updates** with 1,000 objects each, the middle one is 1.9 times as fast, and the best one 4.7 times. Five got slower by more than 5%, and the worst of them takes 1.5 times as long. With 10 objects each, the middle one takes 1% longer. Three got slower by more than 5% there, and the worst takes 1.4 times as long.

### What it costs

| With GCC 14 | Milliseconds to compile for playing | Bytes of machine code |
| --- | --- | --- |
| The gem game, the painter, guards and mages, the jump lab | The same, within 1% | The same, within 0.2% |
| The sparks, with one such update | 42 → 56 (+32%) | 2,139 → 2,507 (+17%) |
| The five updates above, and nothing else | 83 → 217 (+161%) | 5,287 → 12,819 (+142%) |
| 60 random programs with two large ones each | 279 → 375 on average (+34%) | 17,907 → 23,684 (+32%) |

**Each of these updates costs 14 to 48 ms and 0.4 to 2.9 KB more,** because it is there twice, and the larger ones do 16 objects in one go. Nothing changes for editing, and memory stays the same.

### What GCC still does one by one

- **Questions that call a function only in some cases,** as in `foe.awake and foe.is_weak()`. Of 1,140 random questions it does 957 at once, and 573 before. Clang does 1,081.
- **Questions, before GCC 11.** Updates work from GCC 10 on. Older ones were not tried.

**Who checks that it really happens:** `several_at_once` in `tests/at_once.rs` asks the C compiler for each of 13 updates and 5 questions whether it does several at once. Without that nobody would notice if it stopped, because everything would stay right and only take longer. [tests/planted/gcc.txt](../tests/planted/gcc.txt) has 31 mistakes that only GCC can show, and all of them are noticed.

### Later: the same loop for clang

Clang does 148 of the 200 random updates at once with its usual code. With the loop for GCC it would do all of them, and that was tried on 28 December 2026. **It is not worth it as it is:**

| With clang 18, 1,000 objects | With the usual code | With the loop for GCC |
| --- | --- | --- |
| Arrow | 5.14 ns | 2.99 (1.7 times as fast) |
| Fighter | 1.65 ns | 1.27 (1.3 times) |
| Spark, smoke | 0.54, 0.57 ns | The same |
| Timer | 0.32 ns | 0.35 (0.9 times) |
| 80 random updates | | 0.99 times as fast in the middle, 2.3 at best. 33 got slower by more than 5%, and the worst takes twice as long |

Clang finds good ways for `min`, `max` and most choices by itself, and the forms that GCC needs only stand in its way there. What helps is `normalized` without a jump, and `and` with a countdown. So this would be a change of its own that takes only these, one after the other. It would also have to say what clang may note in vain, because it promises nothing about that unless it is told to with `-ffp-exception-behavior`. Everybody's machine code would change, so it needs its own measurements for the gem game and the crowds.

## The first one: reading by row

A loop over `all(Foe)` knows in which row everybody is. So `foe.place` does not have to find out where the link `foe` leads to. For that, one thing has to be certain: **from the beginning of a turn of the loop to its end, the name leads to the object in this row.**

| What could go wrong | Why it does not | Where that is made sure |
| --- | --- | --- |
| The name gets another value, as in `foe = other` | The compiler looks for that in the whole loop. If it finds one, this loop looks everybody up | `Why::Renamed` |
| The loop waits, and goes on in a later step, when everybody can be somewhere else | The language does not allow that. The compiler looks again all the same, in case it ever does | `Why::Waits` |
| Somebody is destroyed in the middle of a turn | `destroy` takes a note. Whoever it is leaves when the step is over | The runtime, `finish_step` |
| Rows close up when somebody has left | That happens at the end of the tick | The runtime, `sweep` |
| `make` needs more room, and all fields of that kind move in memory | The compiled code asks for their address at every single access. A loop that asks many at once does so only once, if the facts say that nothing in it makes anybody of that kind | `V_AT` in `c.rs`, and `Facts::fields_stay` |
| The same object is known under two names, and one of them changes it | No value is kept. Each access reads the memory, and the C compiler is never told that two names are different objects | `c.rs` |
| A live edit comes in between | It comes between two ticks, and no loop over everyone lasts that long. A task in older code has that version's own table of kinds and fields | The runtime, `vr_adopt` |
| A step fails and has to be put back | The same address is written down as before | `c.rs`, `v_set_num` and the others |

The order of things, the number of turns that are counted, and the lines in messages do not change. So the limits of a step end it in the same place.

`juke steps FILE` says at the end what became of every loop over everyone and over a list, and why.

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

## The second one: asking many at once

Many loops begin with a question that few pass: is it close, can it be seen? When such a loop is compiled for playing, it asks 32 of them at once, before anybody has a turn, and then only those who pass have one, in the same order as before. **That way the processor can work out several answers with one instruction.**

For that, one thing has to be certain: **the answer in advance is the answer that everybody would get in their own turn, and nobody can notice that it came early.**

| What could go wrong | Why it does not | Where that is made sure |
| --- | --- | --- |
| A turn changes what others are asked, as in `closest = far` | The facts say what a turn can change, and what the question reads. If they have a field or a name in common, everybody after such a turn is asked again | `Sifter::loops`, `v_ask_again` |
| Somebody notices that the question was asked early | Only what cannot be noticed may be in it: arithmetic, fields of the object itself and of whoever the loop is at, and functions that only look at their own object. Whatever can fail, changes something, follows a link or asks the runtime stays out | `Can`, `OneByOne::Hard` |
| Something from one turn is needed in a later one, or after the loop | The compiler looks for such names, and if there is one, the loop stays as it is | `OneByOne::Keeps` |
| A task goes on later and still knows what it worked out on the way | Loops in tasks stay as they are | `OneByOne::InTask` |
| The step stops at another turn than before | Whoever is left out counts as a turn all the same. If the turns run out among them, the loop goes on one by one from there | `v_next` |
| An error comes in another order | The question cannot fail, and the turns come in the same order | `Can` |
| A number comes out differently in the last bit | The same instructions are used, only for several numbers. And no value that a game can see comes from the question: everything that a turn needs is worked out in the turn | `c.rs`, `answers` |
| Somebody is asked who is not there | If fewer than 32 are left, the question is also asked for rows that nobody has yet. The runtime gives every field memory for 64, 128, 256... objects, and sets it to zero. The answers do not count. For a list, only what is in it is asked | `v_room`, `v_here`, `make_room` |
| Somebody has left or come in the meantime | Whoever leaves keeps the row until the step is over. Whoever comes has a row behind all others, and has no turn yet. Every turn looks at both, as before | `v_is_in` |

### When it asks one by one

The loop is there twice: one by one, as it has always been, and many at once. The compiled code goes from one to the other and back, because asking many is not always worth it:

- **Fewer than 28 are left,** or fewer than 16 if no root is needed. Then one by one is as quick.
- **More than two of three pass.** Then it goes one by one for 32, and if that goes on, for up to 2,000, before it tries again.
- **Turns often change the question.** Then there is a pause as well, which gets longer each time.
- **The first half of the question is easy, and few pass it,** as in `if foe.asleep and (foe.place - place).length() < 1m`. Then only that half is asked at once, and the rest in the turn.
- **For editing.** Without optimizing, it brings nothing, and there would be more to compile.

If a turn has more than about a hundred statements, or a loop is deep inside of others that do the same, the code would grow too much. Those loops stay as they are too.

### What it brings

From 27 December 2026, on two shared Intel Xeon processors in the cloud: the middle of three runs of `cargo bench --bench shortcuts`. The first number is the median, and 95% of the ticks stay under the second one. Everything is compiled for playing:

| | By row alone | 32 at once | Times as fast with clang 18 | With GCC 14 |
| --- | --- | --- | --- | --- |
| Everybody looks at everybody, 100 enemies, nanoseconds for each look | 2.82, 3.31 | 1.90, 2.16 | **1.5** | **1.5** |
| The same with 1,000 enemies | 2.38, 2.40 | 1.38, 1.39 | **1.7** | **1.9** |
| 1,000, and about half of them are close enough | 7.26, 7.76 | 2.72, 2.82 | **2.7** | **3.1** |
| 1,000, and all of them are | 3.20, 3.22 | 3.20, 3.22 | 1.0 | 1.1 |
| 1,000, and each one is closer than all before. So the rest is asked again after every single turn | 3.91, 3.95 | 2.98, 3.02 | **1.3** | **1.3** |
| A part that 16 kinds have, for each look | 5.79, 6.14 | 2.16, 2.43 | **2.7** | **3.1** |
| A list of 20,000 of which a tenth passes, for each item | 1.67, 2.06 | 1.24, 1.59 | **1.4** | **1.6** |
| A list of 20,000 of which all pass | 2.57, 3.69 | 2.59, 3.67 | 1.0 | 1.1 |
| The gem game as it is, with 3 wolves, microseconds for a whole tick | 0.37, 0.57 | 0.36, 0.56 | No difference that can be told | No difference |
| With 30 wolves | 2.3, 3.0 | 2.1, 2.6 | 1.1 | **1.3** |
| With 100 wolves | 23.9, 28.8 | 17.4, 19.1 | **1.4** | **1.7** |
| With 300 wolves | 207, 224 | 138, 153 | **1.5** | **1.8** |

**Small groups got up to 5% slower with clang.** Fewer than 28 are never asked at once, but the loop is longer in machine code, and clang does not get it quite as tight. With 9 enemies, a look takes 4.60 instead of 4.40 ns. The gem game with 12 and 20 wolves takes 2 and 5% longer, 0.06 microseconds at most, and 95% of the ticks stay under 1.87 instead of 1.74. With 7, 12, 16 or 24 enemies there is no difference, and with GCC nothing got more than 2% slower.

**Next to C, C++ and Rust,** from the same day and in the same runs. How many times as long as the fastest native version Juke takes, everyone taking turns:

| | By row alone | 32 at once |
| --- | --- | --- |
| The crowd, 100 enemies | 2.4 | **1.6** |
| The crowd, 1,000 enemies | 4.8 | **2.8** |
| 100,000 sprites, all seen | 2.3 | 2.3 |
| Half of them seen | 3.0 | **2.2** |
| A tenth seen | 4.8 | **1.4** |
| All seen, with 1,024 images and layers | 2.6 | 2.6 |

With GCC for both C++ and Juke, half of them take 2.1 instead of 3.1 times as long, a tenth 1.2 instead of 4.3, and the crowds 1.5 instead of 2.2 and 2.6 instead of 4.9 times.

So the first scene is under the threshold of 1.5. And compared with the crowds as most people would write them in Rust and C, with structs, Juke is faster now: 1.93 ns for each look next to 2.03 and 3.17 with 100 enemies, and 1.38 next to 1.70 and 2.99 with 1,000.

**What is still missing in the crowd is mostly the root** in `gap.length() < room`. That is what the third shortcut is about. The figures here are without it.

**How many at once?** 32 is as good as anything else in every row, or close to it:

| | One by one | 8 | 16 | **32** | 64 |
| --- | --- | --- | --- | --- | --- |
| The crowd, 100 enemies, nanoseconds | 2.82 | 2.45 | 2.01 | **1.90** | 2.21 |
| The crowd, 1,000 enemies | 2.38 | 2.07 | 1.56 | **1.38** | 1.32 |
| The crowd, 9 enemies | 4.39 | 6.82 | 4.62 | **4.60** | 4.59 |
| The gem game with 100 wolves, microseconds | 23.9 | 22.8 | 19.4 | **17.4** | 18.8 |
| 100,000 sprites, half seen, milliseconds | 1.44 | 1.29 | 1.16 | **1.04** | 1.00 |
| 100,000 sprites, a tenth seen | 1.16 | 0.52 | 0.41 | **0.34** | 0.31 |

### What it costs

| | Milliseconds to compile for playing, clang | GCC | Bytes of machine code, clang | GCC |
| --- | --- | --- | --- | --- |
| The gem game | 724 → 890 (+23%) | 981 → 1,219 (+24%) | 45,940 → 51,456 (+12%) | 52,935 → 60,177 (+14%) |
| The painter | 166 → 210 (+27%) | 179 → 235 (+31%) | 9,251 → 10,825 (+17%) | 9,707 → 11,681 (+20%) |
| The enemies | 118 → 181 (+53%) | 113 → 196 (+73%) | 4,923 → 7,834 (+59%) | 5,163 → 8,141 (+58%) |

Each loop that asks many at once costs 20 to 45 ms with clang and up to 60 with GCC, because it is there twice. **For editing, nothing changes.** Memory hardly does: every kind of object has room for 64 at first instead of 16, so a process that plays the gem game takes 4.9 instead of 4.8 MB. The painter needs 168 bytes for each sprite, as before.

## The third one: distances without the root

Many questions are about a distance, as in `gap.length() < room`, and nearly everybody is too far away. To see that, nobody needs a root: the square of the gap is at hand before it. So a loop that asks many at once first leaves out whoever is **too far away for certain**. Everybody else is asked the question itself, in their turn, as it is written, and only that answer counts.

### Why comparing the squares is not enough

A gap of 0.79999995 to one side and 0.00025 to the other has a square that is less than the one of 0.8. But its length, rounded to the 32 bits that a number in Juke has, is exactly 0.8. So it is not less than 0.8, and whoever compared the squares would give somebody a turn who has none. An independent experiment for the review of this shortcut found 122,048 such gaps among a million right at the limit. `tests/near.c` counts them again.

So a square only says who is too far away. And that has to be certain, because whoever is left out is never asked again.

### Why nobody is left out who passes

What follows is in units of the last place of a number with 32 bits, one part in 16,777,216. It is the same for `<` and for `<=`.

1. **Whoever passes has a square that is at most 2 units more than the limit's.** The length is worked out in 64 bits and then rounded to 32. If it comes out as the limit or less, it was at most half a step above the limit, and that is 1 unit at most. In the square, it counts twice.
2. **Working the square out in 32 bits instead of 64 makes it at most 3 units larger.** There are three roundings one after the other, and each can add 1. That is enough for all numbers whose squares keep all of their digits. For smaller ones, no more than 2⁻¹⁴⁷ comes on top.
3. **The limit's square gets 16 units of room, and 2⁻¹²⁰.** Three roundings can take 3 of these units away again, so 13 are left at least. Together, 1 and 2 need no more than 6.

If the limit's square is too large for 32 bits, it is infinite, and nobody is left out. If something is no number at all, the comparison does not hold, so nobody is left out either, and the question decides.

**What has been checked:** the first and the third step depend on nothing but the limit, so they were tried for every limit that there is, all 2,139,095,040 of them (`cargo test --test near -- --ignored`). For the second one, three billion gaps right at the limit were tried with GCC, and one billion with clang. They needed 5.6 units at most, and the hardest of them are in `tests/near.c`.

### What it is taken for

- `gap.length() < room`, and with `<=`, from either side, whatever the limit is.
- Together with other questions, as in `foe.awake and gap.length() < room and foe != self`, if nothing else in it is much work.
- With a name for the length, as in `let far = gap.length()`, if nothing of it has changed until it is asked for.

Not for `>` and `>=`, where nearly everybody passes, and not within `or` and `not`. Then the loop asks as before. `juke steps FILE` says for every loop which way it goes.

| What could go wrong | Why it does not | Where that is made sure |
| --- | --- | --- |
| Somebody is left out who passes | See above | `v_near` |
| Somebody has a turn who does not pass | Whoever is not left out is asked the question itself, always | `C::sift`, `v_passes` |
| The gap has changed since its length was worked out | Then the length is used as it is | `whose_length` |
| The root is needed all the same, as in `far < 2m and far > 1m` | The quick question has to be less work than the real one, or it is not asked | `without_root` |
| A recorded game, or the number of a program, changes | Neither the number nor what the game does depends on it. It is not there for editing | `identity.rs` makes the number before there is anything to rewrite |

### What it brings

From 27 December 2026, as above. The first number is the median, and 95% of the ticks stay under the second one. "Before" asks 32 at once as well, with every root:

| | Before | Without the root | Times as fast with clang 18 | With GCC 14 |
| --- | --- | --- | --- | --- |
| Everybody looks at everybody, 100 enemies, nanoseconds for each look | 1.89, 2.19 | 1.14, 1.36 | **1.7** | **1.7** |
| The same with 1,000 enemies | 1.38, 1.42 | 0.60, 0.64 | **2.3** | **2.4** |
| 1,000, and one in ten is close enough | 2.10, 2.14 | 1.25, 1.30 | **1.7** | **1.8** |
| 1,000, and about half of them are | 2.72, 2.82 | 1.97, 2.08 | **1.4** | **1.3** |
| 1,000, and all of them are | 3.19, 3.25 | 3.00, 3.03 | 1.1 | 1.0 |
| 1,000, and each one is closer than all before | 2.99, 3.09 | 2.51, 2.57 | 1.2 | 1.2 |
| A part that 16 kinds have, for each look | 2.16, 2.56 | 1.42, 1.76 | **1.5** | **1.6** |
| The gem game as it is, with 3 wolves, microseconds for a whole tick | 0.36, 0.56 | 0.36, 0.56 | No difference | No difference |
| With 30 wolves | 2.16, 2.69 | 1.76, 2.19 | 1.2 | 1.2 |
| With 100 wolves | 17.5, 19.7 | 11.5, 12.7 | **1.5** | **1.5** |
| With 300 wolves | 137, 154 | 76, 92 | **1.8** | **1.8** |

**Small groups.** The quick question is so little work that it is worth asking from 16 on instead of 28. Nanoseconds for each look with clang:

| Enemies | 9 | 12 | 16 | 20 | 24 | 28 | 40 | 64 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Before | 4.60 | 3.86 | 3.63 | 3.49 | 3.19 | 3.13 | 2.53 | 2.30 |
| Without the root | 4.60 | 3.85 | 3.61 | 3.02 | 2.51 | 2.17 | 1.88 | 1.47 |

**One case got slower:** a tower that looks for the closest of 20, and finds each of them closer than all before. Then everybody after it is asked again after every single look, and that is worth it for 1,000 but not for 20. It takes 3.46 instead of 3.28 ns with clang, and 95% of the ticks stay under 4.07 instead of 3.68. With GCC it is 3% slower. Everything else got quicker, or stayed the same but for 1 or 2% in both directions. Groups of less than 16 go one by one, as before.

**Next to C and Rust,** in the same runs, everyone taking turns. How many times as long as the fastest native version Juke takes:

| | One by one | 32 at once | Without the root | The same with GCC |
| --- | --- | --- | --- | --- |
| 20 enemies | 1.3 | 1.3 | **1.2** | **1.1** |
| 100 enemies | 2.4 | 1.6 | **1.0** | **0.9** |
| 1,000 enemies | 4.7 | 2.7 | **1.2** | **1.1** |

The fastest ones are written by hand, with every value in an array of its own and 64 at a time, and they leave out whoever is too far away in the same way. With 20 enemies it is the simplest version, with structs. The fastest C does not get quick with GCC, which does not do several at once there, so with GCC it is Rust that Juke is compared with.

### What it costs

| | Milliseconds to compile for playing, clang | GCC | Bytes of machine code, clang | GCC |
| --- | --- | --- | --- | --- |
| The gem game | 933 → 942 (+1%) | 1,252 → 1,257 (+0.4%) | 51,456 → 51,408 | 60,097 → 60,273 (+0.3%) |
| The enemies | 196 → 196 | 201 → 202 | 7,834 → 7,811 | 8,157 → 8,165 |
| A small program with one such loop | 135 → 139 (+3%) | 120 → 125 (+4%) | 5,530 → 5,635 (+2%) | 5,893 → 6,057 (+3%) |

No program that was tried takes more than 5% longer to compile, or got more than 3% larger. Each such loop asks one question in advance, as before, only another one. Memory stays the same, and so does everything about editing, because these loops are not there then.

### Two decisions that rest on measurements

- **32 bits and room, instead of 64 bits without.** The experiment that found the wrong answers compared the squares in 64 bits. Then no room is needed, and the argument is shorter. But only half as many fit into one instruction, and converting them costs something, too. It made the crowds 1.1 and 1.2 times as fast, and the gem game with 300 wolves 1.1 times, instead of 1.7, 2.3 and 1.8 times.
- **Whoever may be near is always asked in the turn.** For the first half of a question it is worth asking all 32 the whole question if many pass. Here it is not, not even if half of them pass, because hardly anybody is asked in vain. So there is no second function for that, and less code.

With 64 at once, groups of 1,000 would be 5 to 20% quicker, but groups of 20 to 31 would take 15 to 55% longer. It stays at 32.

## Who checks it

1. **The model.** [tests/model](../tests/model/mod.rs) runs the form in between, and nothing else, as simply as it can be done. It runs a program before and after the shortcuts. At every shortcut it asks whether the link really leads to the row that the loop is at. And whoever was asked in advance is asked again in their turn, and has to get the same answer.
2. **The compiled code itself.** With `Speed::Check`, somebody looks after all at every shortcut. If it leads to another place, or if an answer is another one, the program ends at once.
3. **Random games** (`tests/busy.rs`, and `tests/many.rs` with loops that ask) are played in both of these ways, with and without shortcuts, and are the same after every tick in the last bit. `tests/near.rs` does so with distances right at the limit, few of them and many.
4. **Wrong shortcuts.** `tests/shortcuts.rs`, `tests/many.rs` and `tests/near.rs` plant some and make sure that the model notices.
5. **Mistakes in the compiler.** [tests/planted](../tests/planted) has a list of them, and names the test that has to notice each one. `cargo test --test planted -- --ignored --nocapture` plants them one after the other.

**This is testing, and no proof.** It covers the programs that were run. A mistake in a rare case that nobody has played can still be there.

## What Rattle does, and what of it fits Juke

[Rattle](https://github.com/anthropics/rattle) looks like Rust. Its programs can carry proofs, and its compiler is proved from the form in between down to the machine code. It is a research preview from December 2026. This is about the version `237c149`. We have taken ideas from it, and no code.

| | In Rattle | What Juke does with it |
| --- | --- | --- |
| **A form in between with an exact meaning** | Definitions in a proof assistant say what a program in this form does. Everything is proved about that. The step from the text to this form is not proved, and an audit found dozens of mistakes in what is not proved, and none in the proved step from this form to the program, as long as no foreign code takes part | The model is our definition, only as a program that can be run. It is worth keeping as simple as it is. Our weak spot is the same one: compiler and model share the checker, so neither can find a mistake in it. For that there are tests with results worked out by hand, and the reference from before Juke |
| **Contracts, and routine proofs that the compiler finds itself** | A function can say what it needs and what it promises. Whoever calls it relies on that and never looks inside. What finds the proofs is not trusted, because something small checks them | [Facts](facts.md) are contracts that nobody has to write: what a function reads, what it changes, whether it can fail. A shortcut needs a few facts, and they have names. Either the compiler finds them all, or it takes the long way. Nobody ever has to prove anything by hand |
| **Proved rewrites** | All of them keep to one relation between before and after, so any number of them can follow each other. Which rewrite is worth it is not trusted, and does not have to be. What is given up on stays as it was, with a note that says why | The same rules, tested instead of proved: from the form to the form, `may it` apart from `is it worth it`, the long way with a reason, and a check that does not trust the shortcut |
| **Doing little again after an edit** | Every step writes down what it has read, and runs again only if that has changed. What others can see of a crate is kept apart, so an edit inside of a function reaches nobody else | Not yet. Today the C compiler does everything again after every edit, also after a comment. Facts are what others can see of a function, so they are what a function has to be compared by. Rattle's list of dangers is worth heeding: old results that did not fit any more have made it accept wrong statements. Whatever decides a result belongs into the comparison: the compilers, their settings and the runtime too |
| **Meaning apart from machine code** | Three ways to make machine code keep to the same statement, so they can be mixed within one program | `check.rs` says what is meant, `facts.rs` says what is certain, `shortcuts.rs` rewrites, `c.rs` writes. What `c.rs` still decides is in [facts.md](facts.md), and none of it is about memory or the order of turns |

**What does not fit.** Types that depend on values, a proof assistant, and proofs next to the code. Rattle needs them because it wants to be certain about every program there can be. In Juke, everything that the compiler cannot find out by itself costs a little speed, and never a word in somebody's game. Our machine code comes from clang or GCC, and we trust them.
