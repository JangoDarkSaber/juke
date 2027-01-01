# Roadmap

**Nothing on this page exists yet.** [specification.md](specification.md) describes what does.

**Where it is going:** Juke is to be capable of a whole game engine, and still approachable enough for everyday gameplay code. It stays a small, expressive language. What it can do grows through libraries.

## Next

1. **What is left of modules and libraries,** see below.
2. **More compiler optimization.** The steps that were decided on 26 December 2026 are done: reading objects by row, asking many at once, comparing distances without the root, several objects at once with GCC, keeping the compiled runtime, and quicker migration. [shortcuts.md](../compiler/shortcuts.md) and [compiler/README.md](../compiler/README.md) say what they brought. A crowd now takes 1.0 to 1.2 times as long as the fastest native version. Everyday gameplay takes 2.4 to 2.9 times as long as the same in C or Rust with the same guarantees. The first threshold is 1.5 times, and the longer aim is to be as fast. What is left is the layout of data, less copying, using memory again, leaving out checks that cannot fail, cheaper undoing, and compiling only what has changed, in the background. Also several objects at once with clang wherever GCC does that now: the loop for GCC was tried with clang, and [shortcuts.md](../compiler/shortcuts.md) says why it is not that easy. `juke_list` promises an array of its own for every field, so it has to be settled first how the two go together.
3. **Finer control over memory and hardware**, step by step, where measurements show the need.

## Modules and libraries

**Decided:** a module is one `.jk` file. There are no header files, and nothing is written down twice to declare it. What a file keeps to itself, it says in the file itself.

**The seven steps that were planned are done.** A program that goes too deep has a message, and the compiler and the runtime are compared. A game can be written in several files, and the main file decides who acts first: see [the specification](specification.md#several-files). The checker is in several files as well, so that the next steps have room. A part is checked even if no object has it, so a library can have more than a game uses. Two files can have [the same name](specification.md#two-files-one-name) for something, so a library does not have to know what else is in a game. A file can keep something [to itself](specification.md#public-and-private), so it can change without breaking the code of others. And several games can use the same [libraries](specification.md#libraries). Only one file of a library is open, so everything else in it can change. A library can get new parts, and the recordings of its games still fit. An edit in one goes into a running game like every other edit, as a whole or not at all. [The architecture review](architecture-review.md) has the reasons for these steps.

What comes after them has no order yet:

| Planned | What has to be settled first |
| --- | --- |
| Calling external C libraries from Juke | What a failing step can put back, and whether the game stays the same on every machine, if foreign code takes part |
| A standard library, more and more of it written in Juke | Which parts of today's library need C at all. It is in the compiler and the runtime now: see [compiler/README.md](../compiler/README.md) |
| Large libraries | Whether one open file is enough. A line that hands on what is in another file, or a word for single names, could come later without changing what is there |
| Package management and dependency resolution | Versions of a library, other places to look for one, and libraries that bring others along. Everything above |

## The language itself

- Handing a list, or a part that a list keeps, to a function. Who owns it, who may change it and how long it lasts has to be settled before. The same rules will say whether a name for a place in a list has to be refused once the list has been cleared and filled again. For now it means whatever is there.
- Lists that start with something in them, and taking one part out of the middle of a list.
- Fields that others can read and not change. Now they can do both, or neither if the field is [private](specification.md#public-and-private). This is only an idea so far, and nothing about it is decided. One number speaks for it: in the gem game, objects and parts use 19 fields of each other, and set only one of them.
- Live edits that rename a field, or turn one type into another.
- `needs` with a condition, such as "as long as I am not stunned".
- Text that is put together from other text and numbers.
- Updates on several threads, under rule 5: if nobody can tell the difference.
- Words for memory layout, and `raw` files with pointers.
- A type for numbers with more bits.

## The world outside

- Input that a host defines. Now it is a direction, a jump and a dash for each object.
- **Whole messages for hosts, before version 1.0.** `juke_diagnostic` has room for 255 bytes, and a longer message is cut. What gets lost is often what somebody can do, such as how to keep the order of a game with one more library. `juke check` says all of it, and the Bevy plugin says when something is missing. Hosts need a new function in `juke.h` for that, so it is a step of its own.
- The old `volley_*` names in the C interface go when the runtime from before Juke does, and not earlier.

## Tools

- Compiling a live edit in the background, while the game goes on.
- Packing a game, so that players need no C compiler.
- Finding out faster who touches whom. Now everyone is compared with everyone, which is fine for some hundreds, and slow for many thousands.

## Known weaknesses

- Only effects that a task holds end by themselves. A plain `bool` that a task switches on stays on if the task does not get to the line that switches it off. For that, there is `Flag`.
