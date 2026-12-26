# The first experiment with engine work

> The report from 25 December 2026, unchanged. The programs have changed since then, so its numbers cannot be compared with those in [README.md](README.md). The commands measure the new ones.

Preparing sprites for the graphics card. Once per picture, an engine leaves out what nobody can see, puts the rest in order by layer and image, and writes down what the graphics card needs. [painter.jk](painter.jk) does that in Juke, and [src/in_rust.rs](src/in_rust.rs) does the same in Rust.

**The answer so far: yes, with a gap that is known.** Juke needs 1.1 to 2.3 times as long as the fastest Rust version. Compared with Rust that keeps its data in the same way as Juke, it is 1.1 to 1.5 times. When the experiment began, it was up to 4.6 times. No new word was needed for that.

```
cargo run --release -p engine_lab     # measures everything below. Needs clang or gcc, and a quiet computer
cargo test -p engine_lab              # makes sure that every version gives the same answer
```

## What is compared

| | |
| --- | --- |
| Rust, plain | The way most people would write it: pick, sort, write down |
| Rust, tuned | Counts how many there are of each group and puts everyone in its place. Structs, and memory that is kept |
| Rust, Juke's layout | The same with an array for each field, as Juke keeps things |
| Juke | The same three steps, through the C interface |

All of them use one thread, optimization level 2 and checks for reaching outside of a list. There is exactly one right answer: everyone who is seen, by layer, then image, then age, and one order for each image in each layer. Every picture of every version is compared with it, bit for bit, before it counts. Between two pictures a tenth of the sprites moves, one in a hundred goes, and as many come.

## Speed

100,000 sprites. A picture may take 16.67 ms at 60 pictures a second. In each cell: the median, what 95% of the pictures stay under, and the median's part of a picture. The middle of seven runs of 240 pictures, on two shared processors in the cloud with clang 18.

| | All seen | Half seen | A tenth seen | All seen, 1,024 images and layers |
| --- | --- | --- | --- | --- |
| Rust, plain | 3.22, 3.53, 19% | 2.13, 2.34, 13% | 1.22, 1.30, 7% | 3.88, 4.11, 23% |
| Rust, tuned | 1.04, 1.34, 6% | 0.98, 1.29, 6% | 1.03, 1.15, 6% | 1.11, 1.45, 7% |
| Rust, Juke's layout | 1.37, 1.69, 8% | 1.13, 1.33, 7% | 1.03, 1.08, 6% | 1.85, 2.20, 11% |
| Juke, at first | 5.04, 5.36, 30% | 3.49, 3.68, 21% | 2.02, 2.13, 12% | 5.64, 6.02, 34% |
| **Juke, now** | **2.03, 2.24, 12%** | **1.47, 1.64, 9%** | **1.14, 1.20, 7%** | **2.52, 2.67, 15%** |
| Against the fastest Rust | 1.9 (1.8 to 2.1) | 1.5 (1.4 to 1.5) | 1.1 (1.1 to 1.1) | 2.3 (2.1 to 2.4) |
| Against Rust in Juke's layout | 1.5 (1.4 to 1.6) | 1.3 (1.3 to 1.3) | 1.1 (1.1 to 1.1) | 1.4 (1.3 to 1.4) |

In all of these scenes, layer or image change from almost every sprite to the next. The last one has 1,024 different ones, the others 64. With 10,000 sprites Juke takes 0.10 to 0.15 ms, which is 1.2 to 2.9 times the fastest Rust.

Tuned Rust took between 0.92 and 1.27 ms for the first scene, from run to run on this shared computer, and the ratios vary with it.

## What each improvement brought

Milliseconds for one picture. On the left they are added one after the other, on the right each one is taken out of the final version by itself. The two sides come from different runs.

| | Added: all seen | Added: a tenth seen | Without it: all seen | Without it: a tenth seen |
| --- | --- | --- | --- | --- |
| Lists of parts, before any of this | 5.23 | 2.03 | | |
| A step owns the memory it gets for a list, so nothing has to be written down for undoing it | 2.99 | 1.60 | 4.66 | 1.30 |
| A loop asks once where a list is, and copies none that it does not change | 2.40 | 1.63 | 2.57 | 1.34 |
| A loop asks once where the object's fields are | 2.66, in a noisy run | 1.63 | 2.34 | 1.59 |
| Numbers that a loop counts stay whole | 2.13 | 1.16 | 2.16 | 1.61 |
| All of them | | | 2.01 | 1.13 |

For the second one, the right side only leaves out the first half. Keeping the memory of lists, which is part of the first one, saves about 0.16 ms and four requests for memory in every picture.

Tried and left out, because it brought 4% or less: counting the turns of loops in a register, conditions without jumps, a shorter check for whole numbers, and adding to a list without going through memory.

## Memory

Bytes for each of 100,000 sprites, all of them seen. For Rust and Juke, the same program counts every request for memory.

| | The sprites | Everything else | Most in use | Requests for memory in each picture, from the 11th on |
| --- | --- | --- | --- | --- |
| Rust, plain | 40 | 32 | 115 | 27 |
| Rust, tuned | 40 | 37 | 77 | 0 |
| Juke, at first | 40 | 373 | 460 | 36 |
| **Juke, now** | 40 | 88 | 128 | **0** |

Juke has 1.7 times as much in use as tuned Rust, and the limit was 1.25 times. While a list is filled again, the old one has to stay, in case the step fails. That is what the second half is for.

## Layout and copying

| | |
| --- | --- |
| Juke's layout | Every field has an array of its own. That is good for finding who is seen, and bad for writing many fields to many places |
| What the layout costs in Rust | 1.3 times as long with all seen, 1.6 times with 1,024 images and layers, nothing with a tenth seen |
| Eight arrays into rows of 32 bytes, if the host wants those | 0.35 ms with all seen, on top of the figures above |
| Handing 100,000 sprites to Juke through C | 1.7 ms, for collecting and copying ten numbers each. A game that keeps its sprites in Juke does not need this |
| Reading a list through C | Nothing is copied. `juke_list` gives the address |

## The C interface

| | |
| --- | --- |
| One tick in which nothing happens | 18 ns |
| Asking where a list is | 76 ns |
| Setting the four edges of the view, by name | 190 ns |

For a picture with eight lists to read, that is less than a thousandth of a millisecond.

## Reading it

| | Juke | Rust, tuned |
| --- | --- | --- |
| Lines, with the data and without comments | 96 | 101 |
| Lines that are also about types, borrowing or memory | 11 | 29 |
| Conversions between kinds of numbers | None | 7 |

The two have the same shape, so put them side by side and judge for yourself. In my judgment, Juke is easier to read in the loops, and Rust is better in two places:

- Rust writes `view.sees(s)`. Juke has to write `view.sees(sprite.x, sprite.y, sprite.half_width, sprite.half_height)`, because a part of a list cannot be handed to a function yet.
- Rust has `s.instance()`. In Juke, a function cannot give back a part, so eight lines stand in the loop.

Neither needs new syntax.

## What it added to Juke

1,118 lines in the compiler and its runtime: 749 for lists of parts, and 369 for speed. Another 40 are in the C interface. There are 6,693 now, and at 8,000 we look at the architecture again. The two new forms are `list[3]` and `Part(field: value)`, and the new function is `resize`. Everyday gameplay runs as fast as before, within 1%, and the recorded games are the same to the last bit. A live edit takes 73 ms instead of 71 for the jump lab, and 244 instead of 224 for 1,839 lines.

The shortcuts for loops are where mistakes can hide. The compiler has to be right about what a loop can change. The tests found one such mistake of mine: a loop that changed its own number.

## Where the rest of the time goes

| | Is it the language? |
| --- | --- |
| The layout of what is written | **No, the compiler.** Nothing in the language says how a list is kept. I tried rows for `Instance` in a copy: 1.52 ms instead of 2.24 with all seen, 2.21 instead of 2.55 with 1,024 images and layers, and the 0.35 ms for turning arrays into rows are gone too |
| A second copy of what is filled again | **Yes, the promise that an error undoes a step.** Without it, memory goes from 88 to 43 bytes for each sprite, and the time down by 0 to 15% |
| Numbers with fractions as places in a list | **Yes.** Each one is checked for being whole. A cheaper check saved 3% |
| Checking that something is in the list, and counting turns | **Yes, but it costs next to nothing:** 2% at most for the turns |
| What is left with the same layout, 1.1 to 1.5 times | **Mostly the compiler:** lengths that go through memory, and a check in front of every change |

One limit is part of the language: a step may have a million turns of loops. The painter takes two for each sprite that is seen, so it stops at about 499,000.

## What this does not show

One thread, one kind of work, and no real picture yet. All of it was measured on one kind of processor.
