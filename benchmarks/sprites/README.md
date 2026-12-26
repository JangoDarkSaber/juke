# Can Juke do engine work?

Preparing sprites for the graphics card: once per picture, an engine leaves out what nobody can see, puts the rest in order by layer and image, and writes down what the graphics card needs. [painter.jk](painter.jk) does that in Juke, [painter.cpp](painter.cpp) in C++ and [src/in_rust.rs](src/in_rust.rs) in Rust.

**The answer so far: yes, but not fast enough yet.** Juke takes 2.1 to 4.7 times as long as the fastest native version if everyone takes turns, and 3.1 to 8.3 times if each of them runs alone. For the whole way from the engine's sprites to the graphics card it is 3 to 7 times. The first threshold is 1.5 times. No scene reaches it.

**Little of that is the language.** Compared with Rust that keeps its data in the same way, Juke takes 1.0 to 1.1 times as long, or 1.1 to 1.4 times if nothing else runs in between. The rest comes from the layout, where every field has an array of its own, and from testing sprites one at a time.

This is the baseline from 26 December 2026, for `main` at `d365840`, before anything is done about it. [first-experiment.md](first-experiment.md) has the report before this one.

```
cargo run --release -p engine_lab             # measures everything below, in 7 minutes. Needs clang or gcc, and a quiet computer
cargo run --release -p engine_lab -- alone    # every version by itself, instead of taking turns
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
- If a sprite has an image that does not exist, the last picture stays as it was. The native versions look for that before they write anything. In Juke nobody has to think of it, because it undoes a step after any error. The everyday versions do not check, and draw such a sprite.

**What is not the same:** Rust and Juke check every place in a list, and C++ does not. Juke also stops code that never ends.

Everyone takes turns, another one goes first in each picture, and the program starts itself seven times. Each figure is the middle of these seven runs, on two shared Intel Xeon processors in the cloud.

## Preparing the picture

100,000 sprites, in milliseconds: the median, and what 95% of the pictures stay under. A picture may take 16.7 ms at 60 pictures a second.

| | All seen | Half seen | A tenth seen | All seen, 1,024 images and layers |
| --- | --- | --- | --- | --- |
| C++, everyday | 14.5, 15.1 | 7.12, 7.52 | 1.90, 1.97 | 14.6, 15.5 |
| C++, everyday, sorting keys | 6.36, 6.57 | 3.63, 3.73 | 1.46, 1.51 | 6.45, 6.66 |
| C++, tuned | 0.84, 0.89 | 0.84, 0.89 | 0.98, 1.01 | 0.91, 0.97 |
| C++, tuned, in blocks | 0.89, 0.94 | 0.49, 0.54 | 0.28, 0.33 | 0.92, 0.99 |
| C++, data-oriented | 0.81, 0.86 | 0.53, 0.59 | 0.26, 0.31 | 0.88, 0.95 |
| Rust, everyday | 3.06, 3.23 | 2.11, 2.22 | 1.19, 1.25 | 3.71, 3.89 |
| Rust, tuned | 0.86, 0.91 | 0.82, 0.90 | 0.96, 0.99 | 0.89, 0.94 |
| Rust, tuned, in blocks | 0.92, 0.97 | 0.50, 0.57 | 0.30, 0.34 | 0.98, 1.05 |
| Rust, data-oriented | 0.79, 0.86 | 0.53, 0.60 | 0.25, 0.31 | 0.91, 0.96 |
| Rust, Juke's layout | 1.74, 1.85 | 1.37, 1.44 | 1.08, 1.15 | 2.19, 2.33 |
| **Juke** | **1.70, 1.80** | **1.42, 1.49** | **1.17, 1.22** | **2.16, 2.31** |
| Juke, data-oriented | 1.72, 1.82 | 1.36, 1.42 | 1.06, 1.11 | 2.19, 2.32 |

Juke's time as a multiple, with the smallest and the largest of the seven runs:

| | All seen | Half seen | A tenth seen | All seen, 1,024 images and layers |
| --- | --- | --- | --- | --- |
| **Of the fastest native version** | **2.1** (2.1 to 2.2) | **2.9** (2.8 to 3.0) | **4.7** (4.5 to 4.9) | **2.5** (2.5 to 2.6) |
| The same, if everyone is alone | 3.1 (3.0 to 3.4) | 4.0 (3.0 to 4.2) | 8.3 (8.2 to 8.4) | 3.5 (3.2 to 4.5) |
| Of Rust with the same layout | 1.0 | 1.0 | 1.1 | 1.0 |
| The same, if everyone is alone | 1.4 | 1.3 | 1.1 | 1.3 |

**Both ways of measuring are right.** When everyone takes turns, the memory of the others is in the processor's cache, as it is in a game that does other things between two pictures. Alone, everything fits better, and that helps the versions with little memory the most: the fastest native one needs 0.46 instead of 0.79 ms for the first scene, and Juke 1.50 instead of 1.70.

## From the engine's sprites to the graphics card

Here the sprites belong to the engine, as an array of structs with 40 bytes each. They are handed over, the picture is prepared, and the instances are copied as rows of 32 bytes to where a graphics card would read them. The tuned versions read the engine's own array, so nothing has to be handed over.

| Handing over + preparing + packing, in milliseconds | All seen | Half seen | A tenth seen | All seen, 1,024 images and layers |
| --- | --- | --- | --- | --- |
| C++, tuned | 0 + 0.84 + 0.21 | 0 + 0.84 + 0.11 | 0 + 0.98 + 0.01 | 0 + 0.91 + 0.23 |
| C++, tuned, in blocks | 0 + 0.89 + 0.21 | 0 + 0.49 + 0.11 | 0 + 0.28 + 0.01 | 0 + 0.92 + 0.21 |
| C++, data-oriented | 0.41 + 0.81 + 0.20 | 0.40 + 0.53 + 0.10 | 0.37 + 0.26 + 0.01 | 0.41 + 0.88 + 0.20 |
| Rust, Juke's layout | 0.60 + 1.74 + 0.22 | 0.60 + 1.37 + 0.11 | 0.57 + 1.08 + 0.02 | 0.60 + 2.19 + 0.20 |
| **Juke** | 1.11 + 1.70 + 0.23 | 1.10 + 1.42 + 0.12 | 0.95 + 1.17 + 0.02 | 1.12 + 2.16 + 0.22 |

The whole way, and what 95% of the pictures stay under:

| | All seen | Half seen | A tenth seen | All seen, 1,024 images and layers |
| --- | --- | --- | --- | --- |
| The fastest native version | 1.05, 1.12 | 0.60, 0.66 | 0.30, 0.34 | 1.11, 1.18 |
| **Juke** | 3.07, 3.20 | 2.65, 2.76 | 2.15, 2.30 | 3.52, 3.69 |
| **As a multiple** | **2.9** (2.9 to 2.9) | **4.4** (4.3 to 4.5) | **7.2** (6.8 to 7.5) | **3.2** (3.1 to 3.2) |
| The same, if everyone is alone | 3.3 (3.2 to 3.4) | 3.9 (3.5 to 4.0) | 6.9 (6.6 to 7.4) | 3.8 (3.6 to 4.6) |

Handing the sprites to Juke is a third to nearly half of it. The host first makes an array for each field, and `juke_set_list` then copies each of them. A game that keeps its sprites in Juke does not need that. `juke_list` gives the address of a list, so nothing is copied on the way back.

## Memory and machine code

Bytes for each of 100,000 sprites, all of them seen. The same program counts every request for memory of all versions. "Handing over" is the copy of the sprites, and for Juke also the arrays that the host makes for it.

| | Handing over | Everything else | Most in use | Requests for memory in a picture | Machine code |
| --- | --- | --- | --- | --- | --- |
| C++, everyday | 0 | 42 | 116 | 48 | 7.3 KB |
| Rust, everyday | 0 | 32 | 75 | 27 | 6.8 KB |
| C++ or Rust, tuned | 0 | 37 | 37 | 0 | 1.1 to 1.3 KB |
| C++ or Rust, tuned, in blocks | 0 | 36 | 36 | 0 | 1.9 to 2.3 KB |
| C++ or Rust, data-oriented | 46 | 37 | 83 | 0 | 2.1 to 3.0 KB |
| Rust, Juke's layout | 40 | 37 | 77 | 0 | 2.4 KB |
| **Juke** | 40 + 40 | 88 | 168 | 0 | 5.5 KB, and a runtime of 49 KB that all code shares |

Juke holds 88 instead of 37 bytes besides the sprites, because the last picture has to stay while the next one is made. The native versions know that nothing can go wrong any more once they begin to write, so they write over it.

## Changing the code

From a change in the text to the next right picture, in milliseconds:

| | |
| --- | --- |
| Juke, for editing | 79 |
| Juke, for playing | 164 |
| C++, not optimized | 744, and it begins anew |
| C++, level 2 | 1,223, and it begins anew |
| Rust, level 2, with `cargo build` | 2,000, and the program starts again |

Juke keeps the sprites and everything else in the world. C++ is only compiled as a library here and loaded, and then the sprites have to be handed over again. An engine that keeps its state while C++ code is replaced has to do that by itself.

## With other settings

Juke's time for preparing the picture, as a multiple of the fastest native version, with the smallest and the largest of seven runs:

| | All seen | Half seen | A tenth seen | All seen, 1,024 images and layers |
| --- | --- | --- | --- | --- |
| clang 18, as above | 2.1 (2.1 to 2.2) | 2.9 (2.8 to 3.0) | 4.7 (4.5 to 4.9) | 2.5 (2.5 to 2.6) |
| GCC 14 for C++ and for Juke | 2.3 (2.1 to 2.4) | 3.3 (3.0 to 3.4) | 4.6 (4.1 to 4.7) | 2.5 (2.3 to 2.7) |
| All instructions of this processor, for everyone | 2.5 (2.4 to 2.6) | 3.0 (2.9 to 3.5) | 6.3 (5.7 to 7.3) | 2.7 (2.6 to 2.9) |

For the whole way it is 2.9 to 7.3 times with any of them. With GCC, Juke itself takes up to 15% longer than with clang. The data-oriented versions gain up to 20% from more instructions, and Juke at most 4%.

The last line, and the next paragraph, are from before #18 and #19 were merged. That made no difference for the sprites.

If C++ checks every place in a vector as well (`-D_GLIBCXX_ASSERTIONS`), its tuned version takes 7 to 23% longer, and the data-oriented one 7 to 43%. The figures for Rust and Juke always include such checks.

```
JUKE_CC=gcc-14 JUKE_CXX=g++-14 cargo run --release -p engine_lab
CXX_MORE=-D_GLIBCXX_ASSERTIONS cargo run --release -p engine_lab
```

## Where the rest of the time goes

| | What shows it | How much |
| --- | --- | --- |
| **Every field has an array of its own** | Rust, tuned against Rust with Juke's layout | 1.1 to 2.5 times as long. Writing eight numbers to eight places for every sprite is what costs, so it is the worst if everything is seen |
| **Sprites are tested one at a time** | Tuned against tuned in blocks | 1.7 times as long if half of them are seen, 3.4 times with a tenth. The processor has to guess who is seen, and it is often wrong |
| **Undoing, checks and whole numbers** | Juke against Rust with the same layout | 1.0 to 1.1 times as long, or 1.1 to 1.4 if everyone is alone |
| **Handing over** | The table above | 0.9 to 1.1 ms, if the sprites belong to the engine |

The data-oriented version in Juke is at most 9% faster than the simple one, and not at all if everything is seen. Laying out the data by hand does not help much as long as the loop goes from sprite to sprite.

`juke_list` promises an array of its own for every field. Whatever the compiler does about the layout has to keep that promise.

## The C interface

| | |
| --- | --- |
| One tick in which nothing happens | 18 ns |
| Asking where a list is | 80 ns |
| Setting the four edges of the view, by name | 191 ns |

## What this does not show

One thread, one kind of work, one kind of processor, and no real graphics card. "Packing" copies into ordinary memory. The C++ and Rust versions were written for this benchmark, and somebody else may write faster ones.
