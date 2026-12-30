# Roadmap

**Nothing on this page exists yet.** [specification.md](specification.md) describes what does.

**Where it is going:** Juke is to be capable of a whole game engine, and still approachable enough for everyday gameplay code. It stays a small, expressive language. What it can do grows through libraries.

## Next

1. **Modules and libraries,** in the steps below.
2. **More compiler optimization.** The steps that were decided on 26 December 2026 are done: reading objects by row, asking many at once, comparing distances without the root, several objects at once with GCC, keeping the compiled runtime, and quicker migration. [shortcuts.md](../compiler/shortcuts.md) and [compiler/README.md](../compiler/README.md) say what they brought. A crowd now takes 1.0 to 1.2 times as long as the fastest native version. Everyday gameplay takes 2.4 to 2.9 times as long as the same in C or Rust with the same guarantees. The first threshold is 1.5 times, and the longer aim is to be as fast. What is left is the layout of data, less copying, using memory again, leaving out checks that cannot fail, cheaper undoing, and compiling only what has changed, in the background. Also several objects at once with clang wherever GCC does that now: the loop for GCC was tried with clang, and [shortcuts.md](../compiler/shortcuts.md) says why it is not that easy. `juke_list` promises an array of its own for every field, so it has to be settled first how the two go together.
3. **Finer control over memory and hardware**, step by step, where measurements show the need.

## Modules and libraries

**Decided:** a module is one `.jk` file. There are no header files, and nothing is written down twice to declare it. What a file keeps to itself, it says in the file itself.

In this order. Each step is at least one change of its own, and [the architecture review](architecture-review.md) has the reasons.

| Step | What it brings | What has to be settled first |
| --- | --- | --- |
| **1. Two small steps** | Long chains of functions get a limit, because they make the compiler crash. The compiler and the runtime check that they agree on their sizes and numbers | |
| **2. Several files** | One game in several files, and messages that say which file they mean | Who acts first. The plan is that the main file decides it, by the order in which it names the others. It must not depend on names or on the disk |
| **3. The checker in several files** | Nothing that anybody notices, because this only moves code. `check.rs` has about 2,400 lines, and the next steps change much of it | Nothing else may be open |
| **4. Parts by themselves** | A part is checked even if no object has it. So a library can have more than a game uses | |
| **5. Namespaces** | Two files can have the same name for a thing | How such a name is written, and how the world outside names what is in a file |
| **6. Public and private** | A file can keep something to itself | What a file promises to those who use it |
| **7. Reusable local libraries** | Several games can use the same files | Where they are, and how a game names them |

After these, and without an order yet:

| Planned | What has to be settled first |
| --- | --- |
| Hot reloading across libraries that depend on each other | An edit in a library reaches everyone who uses it. It has to go in as a whole or not at all, as now |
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
