# The seven rules of Volley as one language

Volley becomes one language for gameplay and engine code. The plan with two tiers is dropped. These rules are proposed for it, and `native/` already follows them as far as it goes. Changing one later would break programs, so they have to be settled before anyone writes a real game in it.

## 1. There is one language

**Rule:** one syntax, one kind of function, one kind of part and one set of types, in every file.

**Preferred solution:** the same checker reads everything. More control is a word in ordinary code, such as `by field`. The only border is a file marked `raw`, where pointers are allowed and the checks end.

**Cost:** gameplay code gives up what cannot be made fast. A value never changes its type, and an object never gains a field while the game runs.

**Left out:** a strict and an easy version of the language. That is the two-tier plan again.

## 2. Everything has one home, and the rest are links

**Rule:** an object owns its parts, a part owns its lists, a task owns its locals. When the home goes, they go.

**Preferred solution:** a link remembers who it means, and is empty once that one is gone. After a wait, the compiler asks what should happen if someone has left.

**Cost:** nothing can belong to two owners. Structures that point into each other need links, and code has to answer the question.

**Left out:** a garbage collector, which causes pauses, and counting references, which costs a little everywhere.

## 3. Values are plain, and the same on every machine

**Rule:** a part is plain data. `number` has 32 bits. Units are checked while compiling and gone afterwards. The same inputs give the same game, to the last bit.

**Preferred solution:** the compiler may not reorder or merge calculations with numbers.

**Cost:** a little speed in heavy arithmetic. And 32 bits get coarse: about 8 kilometers from the center, the smallest step is a millimeter. Larger worlds have to be split.

**Left out:** 64 bits everywhere, which takes twice the memory and halves what the processor does at once.

## 4. What is lent cannot be kept

**Rule:** a list or a part that is handed to a function stays with its owner. It cannot be stored, changed without saying so, or used after a wait.

**Preferred solution:** the compiler refuses it. There is nothing to write about lifetimes, as Rust requires.

**Cost:** some useful structures are not possible, such as a reader that holds on to a text. They need a copy or a link.

**Left out:** Rust's lifetimes, which allow more, and unchecked references, which allow everything.

## 5. Speed never changes the game

**Rule:** no optimization, layout or number of threads may change what a player can observe.

**Preferred solution:** the compiler works out what each function reads and changes. If an update cannot safely run in parallel, it refuses and names the line.

**Cost:** you have to ask for parallel updates, and some that would be fast are refused. They have to be split into reading first and changing afterwards.

**Left out:** trusting the programmer, as C++ and Odin do.

## 6. The order is fixed

**Rule:** objects take their turn kind by kind, in the order of the file. Within a kind, they go by their place in the level. Tasks go in the order in which they were started. Whoever is made or destroyed during a tick arrives or leaves at its end.

**Preferred solution:** exactly what `runtime/` does with objects and tasks. Making and destroying from gameplay code is new.

**Cost:** a new object acts one tick later. A newcomer can take the place of someone who left, and then goes before older ones.

**Left out:** one order across all kinds. It is easier to picture, but it makes the processor jump around in memory.

## 7. An error ends one step, and never the game

**Rule:** a step is everything up to the next wait. If it fails, it has changed nothing. Its task ends, what the task held ends, and the message names the line. This holds in the shipped game too.

**Preferred solution:** old values are written down before they change, and put back after an error. Where the compiler can see that nothing can fail, it leaves this out.

**Cost:** time for every change that is written down. In the simplest update that was measured, that was about a billionth of a second for each object. And `raw` files are not covered: a wrong pointer there can still crash the game.

**Left out:** stopping the game at the first error, and keeping half of a failed step. The runtime in `runtime/` does the second.
