# Can Juke do engine work?

Preparing sprites for the graphics card: once per picture, an engine leaves out what nobody can see, puts the rest in order by layer and image, and writes down what the graphics card needs. [painter.jk](painter.jk) does that in Juke, [painter.cpp](painter.cpp) in C++ and [src/in_rust.rs](src/in_rust.rs) in Rust.

**The answer so far: yes, but not fast enough yet.** Juke takes 2.4 to 5.3 times as long as the fastest native version if everyone takes turns, and 3.3 to 8.4 times if each of them runs alone. For the whole way from the engine's sprites to the graphics card it is 3 to 7 times. The first threshold is 1.5 times. No scene reaches it.

**Little of that is the language.** Compared with Rust that keeps its data in the same way, Juke takes 1.0 to 1.1 times as long, or 1.1 to 1.5 times if nothing else runs in between. The rest comes from the layout, where every field has an array of its own, and from testing sprites one at a time.

This is the baseline from 26 December 2026, for `main` at `d365840`, before anything is done about it. [first-experiment.md](first-experiment.md) has the report before this one.

**Corrected after an independent review.** Every version took image 256 of layer 0 for image 0 of layer 1, or drew it, because nobody looked at the two numbers separately. All of them do that now, and everything that this touches was measured again. Juke pays up to 5% for it if everything is seen, and the native versions less than can be told.

```
cargo run --release -p engine_lab             # measures everything below, in 9 minutes. Needs clang or gcc, and a quiet computer
cargo run --release -p engine_lab -- alone    # every version by itself, instead of taking turns
cargo run --release -p engine_lab -- edits    # only the changes to the code
cargo test -p engine_lab                      # makes sure that every version gives the same answer
```

## What is compared

| | How it works |
| --- | --- |
| Everyday | The way most people would write it: pick, sort with the standard library, write down. C++ has two of these, because sorting pointers is very slow there, and sorting small keys is just as common |
| Tuned | Counts how many there are of each group, and puts everyone in its place. Structs, and memory that is kept |
| Tuned, in blocks | The same, but it takes the numbers for the test out of 512 structs at a time, so that the processor tests several at once |
| Data-oriented | What is looked at together lies together. The sprites have to be handed over for that |
| Rust, Juke's layout | Tuned, with an array for each field, as Juke keeps things |
| Juke | [painter.jk](painter.jk), the simple version, through the C interface |
| Juke, data-oriented | [fast.jk](fast.jk), the same idea as the native ones, as far as Juke can say it |

**What is the same for everyone:**

- One thread, and the same row of pictures. Between two pictures a tenth of the sprites moves, one in a hundred goes, and as many come.
- Optimization level 2, with clang 18 for C++ and for the C that Juke makes. Only instructions that every processor of this kind has. Nobody may reorder calculations.
- One right answer: everyone who is seen, by layer, then image, then age, and one order for each image in each layer. Every picture of every version is compared with it, bit for bit, before it counts.
- Layer and image are looked at each by itself. If somebody who is seen has an image that is not there, the last picture stays as it was. Everybody looks for that before writing anything, the everyday versions too.

**What is not the same:** Rust and Juke check every place in a list, and C++ does not. Juke also puts everything back after any other error, and stops code that never ends. But no language notices by itself that an image is too large when the number of its group still fits into the list. That has to be written down in all three.

Everyone takes turns, another one goes first in each picture, and the program starts itself seven times. Each figure is the middle of these seven runs, on two shared Intel Xeon processors in the cloud.

## Preparing the picture

100,000 sprites, in milliseconds: the median, and what 95% of the pictures stay under. A picture may take 16.7 ms at 60 pictures a second.

| | All seen | Half seen | A tenth seen | All seen, 1,024 images and layers |
| --- | --- | --- | --- | --- |
| C++, everyday | 14.3, 14.9 | 6.99, 7.37 | 1.87, 1.92 | 14.4, 14.8 |
| C++, everyday, sorting keys | 6.36, 6.51 | 3.57, 3.66 | 1.46, 1.51 | 6.33, 6.49 |
| C++, tuned | 0.82, 0.87 | 0.84, 0.89 | 1.00, 1.02 | 0.83, 0.88 |
| C++, tuned, in blocks | 0.86, 0.93 | 0.47, 0.51 | 0.27, 0.33 | 0.91, 0.96 |
| C++, data-oriented | 0.79, 0.85 | 0.48, 0.53 | 0.22, 0.27 | 0.86, 0.92 |
| Rust, everyday | 3.26, 3.42 | 2.17, 2.27 | 1.20, 1.25 | 3.82, 3.94 |
| Rust, tuned | 0.84, 0.90 | 0.82, 0.88 | 0.96, 0.99 | 0.90, 0.95 |
| Rust, tuned, in blocks | 0.92, 0.98 | 0.49, 0.56 | 0.29, 0.34 | 0.92, 0.97 |
| Rust, data-oriented | 0.76, 0.83 | 0.49, 0.54 | 0.22, 0.27 | 0.81, 0.87 |
| Rust, Juke's layout | 1.75, 1.84 | 1.34, 1.42 | 1.04, 1.10 | 2.12, 2.30 |
| **Juke** | **1.79, 1.87** | **1.40, 1.46** | **1.15, 1.20** | **2.20, 2.31** |
| Juke, data-oriented | 1.72, 1.80 | 1.36, 1.42 | 1.06, 1.10 | 2.13, 2.24 |

Juke's time as a multiple, with the smallest and the largest of the seven runs:

| | All seen | Half seen | A tenth seen | All seen, 1,024 images and layers |
| --- | --- | --- | --- | --- |
| **Of the fastest native version** | **2.4** (2.3 to 2.4) | **3.0** (2.9 to 3.1) | **5.3** (4.9 to 6.3) | **2.7** (2.7 to 2.8) |
| The same, if everyone is alone | 3.3 (3.2 to 4.0) | 4.3 (4.2 to 4.3) | 8.4 (8.3 to 8.5) | 3.8 (3.6 to 4.2) |
| Of Rust with the same layout | 1.0 | 1.0 | 1.1 | 1.0 |
| The same, if everyone is alone | 1.5 | 1.3 | 1.1 | 1.3 |

**Both ways of measuring are right.** When everyone takes turns, the memory of the others is in the processor's cache, as it is in a game that does other things between two pictures. Alone, everything fits better, and that helps the versions with little memory the most: the fastest native one needs 0.44 instead of 0.76 ms for the first scene, and Juke 1.49 instead of 1.79.

## From the engine's sprites to the graphics card

Here the sprites belong to the engine, as an array of structs with 40 bytes each. They are handed over, the picture is prepared, and the instances are copied as rows of 32 bytes to where a graphics card would read them. The tuned versions read the engine's own array, so nothing has to be handed over.

| Handing over + preparing + packing, in milliseconds | All seen | Half seen | A tenth seen | All seen, 1,024 images and layers |
| --- | --- | --- | --- | --- |
| C++, tuned | 0 + 0.82 + 0.21 | 0 + 0.84 + 0.10 | 0 + 1.00 + 0.01 | 0 + 0.83 + 0.21 |
| C++, tuned, in blocks | 0 + 0.86 + 0.21 | 0 + 0.47 + 0.11 | 0 + 0.27 + 0.01 | 0 + 0.91 + 0.23 |
| C++, data-oriented | 0.41 + 0.79 + 0.20 | 0.37 + 0.48 + 0.10 | 0.33 + 0.22 + 0.01 | 0.39 + 0.86 + 0.20 |
| Rust, Juke's layout | 0.60 + 1.75 + 0.22 | 0.59 + 1.34 + 0.09 | 0.56 + 1.04 + 0.02 | 0.59 + 2.12 + 0.20 |
| **Juke** | 1.12 + 1.79 + 0.23 | 1.04 + 1.40 + 0.11 | 0.85 + 1.15 + 0.02 | 1.08 + 2.20 + 0.22 |

The whole way, and what 95% of the pictures stay under:

| | All seen | Half seen | A tenth seen | All seen, 1,024 images and layers |
| --- | --- | --- | --- | --- |
| The fastest native version | 1.03, 1.09 | 0.58, 0.62 | 0.29, 0.34 | 1.05, 1.11 |
| **Juke** | 3.13, 3.24 | 2.55, 2.66 | 2.03, 2.12 | 3.51, 3.67 |
| **As a multiple** | **3.0** (3.0 to 3.1) | **4.4** (4.3 to 4.5) | **7.0** (6.7 to 7.2) | **3.4** (3.3 to 3.5) |
| The same, if everyone is alone | 3.3 (3.3 to 3.7) | 3.9 (3.7 to 4.0) | 6.8 (6.5 to 7.4) | 3.6 (3.5 to 3.9) |

Handing the sprites to Juke is a third to nearly half of it. The host first makes an array for each field, and `juke_set_list` then copies each of them. A game that keeps its sprites in Juke does not need that. `juke_list` gives the address of a list, so nothing is copied on the way back.

## Memory and machine code

Bytes for each of 100,000 sprites, all of them seen. The same program counts every request for memory of all versions. "Handing over" is the copy of the sprites, and for Juke also the arrays that the host makes for it.

| | Handing over | Everything else | Most in use | Requests for memory in a picture | Machine code |
| --- | --- | --- | --- | --- | --- |
| C++, everyday | 0 | 42 | 116 | 48 | 7.4 KB |
| Rust, everyday | 0 | 32 | 75 | 27 | 6.9 KB |
| C++ or Rust, tuned | 0 | 37 | 37 | 0 | 1.1 to 1.3 KB |
| C++ or Rust, tuned, in blocks | 0 | 36 | 36 | 0 | 1.9 to 2.3 KB |
| C++ or Rust, data-oriented | 46 | 37 | 83 | 0 | 2.1 to 3.0 KB |
| Rust, Juke's layout | 40 | 37 | 77 | 0 | 2.4 KB |
| **Juke** | 40 + 40 | 88 | 168 | 0 | 5.7 KB, and a runtime of 49 KB that all code shares |

Juke holds 88 instead of 37 bytes besides the sprites, because the last picture has to stay while the next one is made. The native versions know that nothing can go wrong any more once they begin to write, so they write over it.

## Changing the code

From a change in the text to the next right picture, in milliseconds, with 100,000 sprites in the world:

| | A comment | A number | Logic | A new field, for every sprite and every instance |
| --- | --- | --- | --- | --- |
| Juke, for editing | 78 | 78 | 77 | 79 |
| Of that, taking the code into the world | 0.01 | 0.02 | 0.02 | 0.6 |
| Juke, for playing | 169 | 169 | 169 | 173 |
| Of that, taking the code into the world | 0.01 | 0.01 | 0.01 | 0.6 |

**It makes no difference what is changed.** The C compiler always compiles everything again, and that is nearly all of the time. A comment changes nothing that runs, so the first column is what the tools cost by themselves. Before the review, only that kind was measured here.

C++ takes 730 milliseconds without optimizing and 1,186 at level 2, whatever is changed, and Rust 2,000 with `cargo build`. Juke keeps the sprites and everything else in the world. C++ is only compiled as a library here and loaded, and then the sprites have to be handed over again. An engine that keeps its state while C++ code is replaced has to do that by itself.

## With other settings

Juke's time for preparing the picture, as a multiple of the fastest native version, with the smallest and the largest of seven runs:

| | All seen | Half seen | A tenth seen | All seen, 1,024 images and layers |
| --- | --- | --- | --- | --- |
| clang 18, as above | 2.4 (2.3 to 2.4) | 3.0 (2.9 to 3.1) | 5.3 (4.9 to 6.3) | 2.7 (2.7 to 2.8) |
| GCC 14 for C++ and for Juke | 2.3 (2.3 to 2.8) | 2.9 (2.7 to 3.0) | 4.8 (4.3 to 4.9) | 2.5 (2.2 to 2.7) |
| All instructions of this processor, for everyone | 2.5 (2.4 to 2.7) | 3.1 (3.1 to 3.2) | 5.7 (5.1 to 6.1) | 2.5 (2.5 to 2.7) |

For the whole way it is 2.9 to 7.3 times with any of them. With GCC, Juke itself takes up to 8% longer than with clang. More instructions save the data-oriented versions up to 8%, and cost them up to 17% in the last scene. Juke's time changes by 4% at most.

If C++ checks every place in a vector as well (`-D_GLIBCXX_ASSERTIONS`), its tuned version takes 1 to 27% longer, and the data-oriented one 13 to 42%. The figures for Rust and Juke always include such checks.

```
JUKE_CC=gcc-14 JUKE_CXX=g++-14 cargo run --release -p engine_lab
CXX_MORE=-D_GLIBCXX_ASSERTIONS cargo run --release -p engine_lab
```

On Windows, C++ is compiled by the Clang that Visual Studio brings, if it is installed. Microsoft's C++ headers refuse a Clang that is older than they expect, and one from elsewhere can be. Whoever measures there should give `JUKE_CC` the same Clang, so that Juke and C++ are compiled by the same compiler.

## Where the rest of the time goes

| | What shows it | How much |
| --- | --- | --- |
| **Every field has an array of its own** | Rust, tuned against Rust with Juke's layout | 1.1 to 2.4 times as long. Writing eight numbers to eight places for every sprite is what costs, so it is the worst if everything is seen |
| **Sprites are tested one at a time** | Tuned against tuned in blocks | 1.7 to 1.8 times as long if half of them are seen, 3.3 to 3.7 times with a tenth. The processor has to guess who is seen, and it is often wrong |
| **Undoing, checks and whole numbers** | Juke against Rust with the same layout | 1.0 to 1.1 times as long, or 1.1 to 1.5 if everyone is alone |
| **Handing over** | The table above | 0.9 to 1.1 ms, if the sprites belong to the engine |

The data-oriented version in Juke is only 3 to 8% faster than the simple one. Laying out the data by hand does not help much as long as the loop goes from sprite to sprite.

`juke_list` promises an array of its own for every field. Whatever the compiler does about the layout has to keep that promise.

## The C interface

| | |
| --- | --- |
| One tick in which nothing happens | 18 ns |
| Asking where a list is | 84 ns |
| Setting the four edges of the view, by name | 190 ns |

## What this does not show

One thread, one kind of work, one kind of processor, and no real graphics card. "Packing" copies into ordinary memory. The C++ and Rust versions were written for this benchmark, and somebody else may write faster ones.
