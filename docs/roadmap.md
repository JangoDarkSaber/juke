# Roadmap

**Nothing on this page exists yet.** [specification.md](specification.md) describes what does.

**Where it is going:** Juke is to be capable of a whole game engine, and still approachable enough for everyday gameplay code. It stays a small, expressive language. What it can do grows through libraries.

## Next

1. **The next two optimizations.** [The baseline](../benchmarks/README.md) is measured: Juke took 1.4 to 7.4 times as long as the fastest native version. The first threshold is 1.5 times, and the longer aim is to be as fast. Five steps were decided on 26 December 2026, each as a change of its own. Reading objects by row, asking many at once, comparing distances without the root, and several objects at once with GCC are done. [shortcuts.md](../compiler/shortcuts.md) says what they brought. Still to come, in this order: keeping the compiled runtime, and quicker migration. [leads.md](../benchmarks/leads.md) has what each of them brought in experiments.
2. **More compiler optimization.** The layout of data, less copying, using memory again, leaving out checks that cannot fail, cheaper undoing, and compiling only what has changed, in the background. Also several objects at once with clang wherever GCC does that now: the loop for GCC was tried with clang, and [shortcuts.md](../compiler/shortcuts.md) says why it is not that easy. `juke_list` promises an array of its own for every field, so it has to be settled first how the two go together.
3. **Modules and libraries**, as below. This begins with one file in the compiler and one in the runtime for the library that is built in now.
4. **Finer control over memory and hardware**, step by step, where measurements show the need.

## Modules and libraries

| Planned | What has to be settled first |
| --- | --- |
| Multiple source files and modules | Who acts first is decided by the order in the file. Several files need an order that does not depend on their names or on the disk |
| Imports and namespaces | What happens if two modules use the same name, and how the world outside names what is in them |
| Public and private declarations | What a module promises to those who use it |
| Reusable local libraries, for several games | Where they are, and how a game names them |
| Hot reloading across modules that depend on each other | An edit in a library reaches everyone who uses it. It has to go in as a whole or not at all, as now |
| Calling external C libraries from Juke | What a failing step can put back, and whether the game stays the same on every machine, if foreign code takes part |
| A standard library, more and more of it written in Juke | Which parts of today's library need C at all. It is in the compiler and the runtime now: see [compiler/README.md](../compiler/README.md) |
| Package management and dependency resolution | Everything above |

## The language itself

- Handing a list, or a part that a list keeps, to a function. Who owns it, who may change it and how long it lasts has to be settled before. The same rules will say whether a name for a place in a list has to be refused once the list has been cleared and filled again. For now it means whatever is there.
- Lists that start with something in them, and taking one part out of the middle of a list.
- Live edits that rename a field, or turn one type into another.
- `needs` with a condition, such as "as long as I am not stunned".
- Text that is put together from other text and numbers.
- Updates on several threads, under rule 5: if nobody can tell the difference.
- Words for memory layout, and `raw` files with pointers.
- A type for numbers with more bits.

## The world outside

- Input that a host defines. Now it is a direction, a jump and a dash for each object.
- The old `volley_*` names in the C interface go when the runtime from before Juke does, and not earlier.

## Tools

- Compiling a live edit in the background, while the game goes on.
- Packing a game, so that players need no C compiler.
- Finding out faster who touches whom. Now everyone is compared with everyone, which is fine for some hundreds, and slow for many thousands.

## Known weaknesses

- Only effects that a task holds end by themselves. A plain `bool` that a task switches on stays on if the task does not get to the line that switches it off. For that, there is `Flag`.
