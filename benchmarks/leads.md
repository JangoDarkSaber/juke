# What could make Juke faster

Experiments from 26 December 2026, to choose the first optimization. **Decided since then:** leads 1 to 5, in this order, each as a change of its own. **None of this is in the compiler that these numbers are about.** The experiments with the painter used the one from before an independent review, when it did not look at layer and image separately. That makes up to 5% of its time. I tried smaller changes in a copy of the compiler or the runtime, and larger ones by hand, in the C that Juke really generates. Every result was compared with the original: the same values, the same state, and the same number of turns counted.

An independent study came first. It used models of the generated C, written by hand, with GCC 14.2 on an AMD processor. This page says what of it holds for the real thing, on an Intel processor, with clang 18 and GCC 14.2. [The baseline](README.md) is what all of it is measured against.

## The leads, the most useful first

| | What it does | What it brings | What it takes |
| --- | --- | --- | --- |
| **1. Reading by row** | A loop over `all(Foe)` knows where each of them is. Today, `foe.place` looks the link up again every time. A comparison like `gap.length() < room` also gets by without the root for everyone who is clearly too far away | The crowd: 1.6 to 1.7 times as fast with clang, 2.1 to 2.2 with GCC. A whole tick of the gems game with 30 to 300 wolves: 1.5 to 2.0, and 1.6 to 2.3 | About 50 lines in the compiler. It applies if the loop does not wait and does not change its own variable |
| **2. Testing 32 at a time** | Many loops begin with a test that most do not pass: is it close, can it be seen? The test is worked out for 32 of them at once, and only those who pass get their turn, in the same order | The crowd: 4 times as fast with 100 enemies, 7.7 times with 1,000, which is **as fast as the best native version there is in the baseline**. Compiled for editing: 9 times. The painter: 3.6 times with a tenth seen, 1.6 with half, 1.05 with all | The compiler has to be sure that the test cannot fail, and that the loop does not change what it reads. If a turn does change it, the rest is tested again. The loop is there twice in machine code: 6.0 instead of 3.3 KB for the crowd. For objects it builds on 1 |
| **3. Several objects at once with GCC** | `#pragma omp simd` in front of the loops that Juke marks already, instead of GCC's own word for it | Sparks: 4.8 times as fast with 10,000, 2.1 times with 100,000. Nothing changes with clang, which does this already | One line and one option |
| **4. Keeping the compiled runtime** | A world that opens after the last one was closed compiles the runtime again | 0.07 instead of 0.93 seconds with clang, 0.05 instead of 1.19 with GCC | Little, but the folder with the library has to be cleaned up another way. Ordinary edits gain nothing |
| **5. Quicker migration** | An edit that changes a part in a list looks up every field by name, for every single list. And it walks through all objects for fields that it leaves alone | 0.5 instead of 5.2 ms with 4,096 lists and 32 fields. 0.07 instead of 0.68 ms with 50,000 objects | A few lines each. But a whole edit takes 55 to 220 ms, and nearly all of it is the C compiler |
| **6. Not filling with zeros** | `instances.resize(n)` fills everything with zeros, and the loop after it writes over all of it | 1 to 9% for the painter | A proof that every item is written |

## What did not work, or cost more than it brought

| | What came out |
| --- | --- |
| Writing field by field, instead of all eight fields of a sprite | With clang up to 1.25 times as fast with 1,024 groups. With GCC up to 1.4 times **slower** |
| Writing into the same memory again, instead of new memory in each step | Up to 2.6 times **slower**, because every old value has to be written down for undoing. If the compiler could prove that nothing can fail any more, it would save 32 bytes for each sprite, but no time |
| Level 1 instead of 0 for editing | The crowd is 14 times as fast, but an edit takes 1.6 to 5.9 times as long: 1.3 instead of 0.2 seconds for 1,839 lines |
| Always writing small helpers into their callers, for editing | 6 to 16% faster loops, and edits take up to twice as long |
| Splitting a loop into groups of four for GCC | As good as lead 3 if the loop counts from zero, and useless if it does not. More code, for the same result |
| Comparing squares instead of lengths, without a second look | Wrong at the edge, in 122,048 of 1,028,562 cases that were chosen to be difficult. Leaving out only those who are clearly too far away was right in all of them |

## The study and the real thing

| | The study, AMD | The same models here, Intel | The C that Juke generates, here |
| --- | --- | --- | --- |
| 100,000 sparks, several at once | 323 → 99 µs | 232 → 111 µs | GCC: 246 → 116 µs. clang: 114 µs from the start |
| Looking at 1,024 enemies by row | 7.4 → 2.8 ns each | 5.9 → 2.2 ns | GCC: 5.1 → 2.4 ns. clang: 3.8 → 2.4 ns. This is the crowd |
| The same, leaving out who is too far away | 1.9 ns | 1.8 ns | GCC: 2.3 ns. clang: 2.2 ns |
| Testing 32 at a time, half of 100,000 sprites seen | 1.02 → 0.29 ms | 0.70 → 0.22 ms | The whole picture, and not only this step: 1.39 → 0.86 ms |
| 1,024 groups, with everything checked first | 3.47 → 1.93 ms | 1.99 → 1.79 ms | The best that I could write by hand: 2.09 → 1.57 ms with clang. With GCC only 2.28 → 2.07 |
| The same, with all memory used again | 2.54 ms | 1.49 ms | 1.60 ms with clang |
| A live edit with 4,096 lists and 32 fields | 8.4 → 0.52 ms | 5.0 → 0.33 ms | 5.2 → 0.46 ms, out of 65 ms |
| A live edit with 50,000 objects | 1.24 → 0.09 ms | 0.48 → 0.06 ms | 0.68 → 0.07 ms, out of 55 ms |
| Compiling the runtime | 1.6 s | 1.1 s | 0.86 s with clang, 1.13 s with GCC |

**Whatever is about the cache can turn around on another processor.** These are from the models, on both of them:

| | AMD | Intel, here |
| --- | --- | --- |
| Using all memory again, instead of new output, 1,024 groups | 1.3 times slower | 1.2 times as fast |
| Clearing that memory first, 1,024 groups | Saves 12% | Costs 5% |
| Asking for memory in advance | Slower in all scenes | Slower in two scenes, and 9% faster with 1,024 groups |
| Keeping a list of the living for several loops, if nobody has left | 1.4 to 1.6 times as fast | 3 to 9% slower |

So nothing of that kind should go in before it has been measured on both.

## How far the painter can get with an array for each field

`juke_list` promises an array of its own for every field, so I kept that. This is the best that I could write by hand, with clang, as a multiple of the fastest native version. The first number is for everyone taking turns, and the second one for everyone being alone:

| | All seen | Half seen | A tenth seen | All seen, 1,024 groups |
| --- | --- | --- | --- | --- |
| Today | 2.1, 3.0 | 2.9, 4.1 | 4.8, 8.0 | 2.4, 3.5 |
| Testing 32 at a time | 2.0, 2.7 | 1.8, 2.4 | **1.3**, 2.1 | 2.4, 3.3 |
| Everything that helps | 1.8, 2.7 | 1.52, 2.2 | **1.3**, 2.1 | 1.8, 2.9 |

So testing many at once brings one scene under the threshold of 1.5 times when everyone takes turns, and everything together brings a second one to the edge of it. Alone, no scene gets there. The rest needs another layout for what goes to the graphics card.

## Recommendation

**Leads 1 and 2, as two steps.** They speed up the loops that grow fastest in a full game, for playing and for editing, and the part of engine work that is furthest behind. Reading by row comes first: it is small, it helps every loop over objects, and the second step needs it. With 1,000 enemies, a tick of the crowd would go from 4.5 to 2.6 and then to 0.6 ms.

Lead 3 is one line, and can go in at any time. Leads 4 and 5 are small and safe, but few people would notice them. The layout of what goes to the graphics card is the next large question after that.
