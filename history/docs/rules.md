# The seven rules of Juke

> **Archived.** These are the rules as they were approved on 25 December 2026. They still hold. What they say stands in [the specification](../../docs/specification.md) now, and the reasons in [design.md](../../docs/design.md). The folders that this page names are those of that time.

Juke is one language for gameplay and engine code. The plan with two tiers is dropped. The direction of these rules was approved on 25 December 2026, and the refinements asked for then are worked in. Changing one later would break programs. `native/` follows them, and "Not yet" says where it does not reach that far.

## 1. There is one language

**Rule:** one syntax, one kind of function, one kind of part and one set of types, in every file.

**How:** the same checker reads everything. More control is a word in ordinary code. The only border is a file marked `raw`, where pointers are allowed and the checks end.

**The shape of an object:** code cannot add or remove a field while the game runs. A live edit can. It is checked first, gives everyone in the level the new fields with their first values, and keeps the rest of their state. An edit that does not fit is refused as a whole, and says why. A task that is running finishes in the code that it began in. After that, that code goes. One older version at most is kept, so that taking an edit back is quick.

**Cost:** gameplay code gives up what cannot be made fast. A value never changes its type.

**Not yet:** `raw`, and live edits that turn one type into another. Those are refused.

## 2. Everything has one home, and the rest are links

**Rule:** an object owns its parts, a part owns its lists, a list owns the parts in it, a task owns its locals. When the home goes, they go.

**How:** a link remembers who it means, and is empty once that one is gone. It never leads to a newcomer who got the same place in memory. A task says with `needs` whom it cannot go on without. Handing somebody to a task does not tie the two together. After a wait, the compiler asks what should happen if someone has left.

**In lists:** the word in front of the name decides, and it is the same everywhere.

| | `list of Coin`, a part | `list of Dog`, an object |
| --- | --- | --- |
| What is in it | The coins themselves | Links to dogs that live in the level |
| Put into two lists | Two coins. Changing one leaves the other alone | One dog. Whoever changes it, both lists show it |
| `clear()`, or the owner is destroyed | The coins are gone | The dogs stay |
| `destroy dog` | | The dog is gone from every list |
| `dogs[3]` | Works, as `coins[3]` | Refused. Whoever is gone leaves the list, so no place in it stays the same |

A field works in the same way: `health: Health` owns a part, and `target: Dog?` is a link.

**Cost:** nothing can belong to two owners. Structures that point into each other need links, and code has to answer the question.

**Left out:** a garbage collector, which causes pauses, and counting references, which costs a little everywhere.

## 3. Values are plain, and the same on every machine

**Rule:** a part is plain data. `number` has 32 bits, and always will. Units are checked while compiling and gone afterwards. The same inputs give the same game, to the last bit.

**How:** the C compiler may not reorder or merge calculations with numbers. A world has a hash: two worlds with the same hash go on in the same way, given the same inputs and edits. So the hash covers everything that can make a difference later, including which tuning is an object's own, which code is running, what every waiting task needs, remembers and is in the middle of, and limits that a later step can run into, such as how many objects there may be. It leaves out what makes no difference, such as names and places in memory. A recorded game is replayed on Linux, Mac and Windows, and has to give the recorded hashes.

**Cost:** a little speed in heavy arithmetic. And 32 bits get coarse: about 8 kilometers from the center, the smallest step is a millimeter. Larger worlds have to be split.

**Left open:** a type of its own for numbers with more bits. It would get a new name, so nothing that exists would change.

## 4. What is lent cannot be kept

**Rule:** a list or a part that is handed to a function stays with its owner. It cannot be stored, or used after a wait.

**How:** the compiler refuses it. There is nothing to write about lifetimes, as Rust requires. 

**A borrowed part:** `let coin = coins[1]` is a name for that place in the list, and not a copy. So is `coin` in `for each coin in coins`.

| What happens to the list | What `coin` means after that |
| --- | --- |
| It gets longer | The same coin, although the list may have moved in memory |
| It gets shorter, and the place is still in it | The same coin |
| It gets shorter or is cleared, and the place is gone | Nothing. The next use is an error, so the step ends and changes nothing |
| `coins[1] = Coin(worth: 5)` | The new coin |
| It is cleared and filled again | Whatever is in that place now. The old coin never comes back |
| The function ends, or there is a `wait` | The name is gone. The compiler refuses it after a wait |

`coin.worth = 5` changes the coin in the list. `coin = Coin()` is refused: write `coins[1] = Coin()`. A loop goes on for as long as the list was when it began, or for as long as it still is.

**Cost:** some useful structures are not possible, such as a reader that holds on to a text. They need a copy or a link.

**Not yet:** handing a list, or a part that a list keeps, to a function. The part of an object can be handed over.

**When to look at it again:** when engine code that we actually write needs more. Whatever is added then stays out of ordinary gameplay code.

## 5. Speed never changes the game

**Rule:** no optimization, layout or number of threads may change what a player can observe. This is a promise of the language, not a setting.

**How:** the compiler works out what each function reads and changes. It does many objects at once only where nobody can tell. If an update that is marked as parallel cannot safely run that way, it refuses and names the line.

**Cost:** some updates that would be fast in parallel are refused. They have to be split into reading first and changing afterwards.

**Not yet:** threads.

## 6. The order is fixed

**Rule:** objects take their turn kind by kind, in the order of the file. Within a kind, the oldest goes first. Tasks go in the order in which they were started. Where something is kept in memory decides nothing.

**Making:** a new object can be linked to and changed at once. Its own first turn is in the next tick.

**Destroying:** as soon as the step that destroys someone is over, that one is gone. Links are empty, turns that were still to come are left out, and tasks that belong to it or need it end. Its memory is cleared up at the end of the tick, and nobody can notice when.

**Touching:** a body is a ball, and its `radius` goes from the middle to the edge. Two bodies touch when their middles are not further apart than both radii together. The same radius is what a host draws, what keeps a body inside the level, and what `juke_radii` hands over in C. After everyone has moved, all who have begun to touch are found first. Then they have their turns, in the same order as everyone else. If two destroy each other, the first one does it, and the other has no turn anymore.

**Loops over objects:** they go through those who were there when the loop began, in this order, and leave out whoever has left since.

**Cost:** a new object acts one tick later.

**Left out:** one order across all kinds. It is easier to picture, but it makes the processor jump around in memory.

## 7. An error ends one step, and never the game

**Rule:** a step is everything up to the next wait. If it fails, it has changed nothing. Its task ends, what the task held ends, and the message names the line. This holds in the shipped game too.

**How:** old values are written down before they change, and put back after an error. A list that is cleared and filled again gets other memory for it, and an error puts the old memory back as a whole. Where the compiler can see that nothing can fail, it leaves all of this out.

**Two kinds of output:**

| | For whom | If the step fails |
| --- | --- | --- |
| Messages: `say`, errors, why a task ended with an error | Whoever makes the game | They stay, because they help to find the mistake. What an undone step has said is marked as undone |
| Everything that belongs to the game: fields, tasks, effects, objects that are made or destroyed, cues for sounds and the like | The player | None of it has happened. The world outside hears of it only after the step |

**Code that never ends:** a step has a budget of a million turns of loops and calls, and all steps of a tick together have four million. When it is used up, that is an error like any other, so neither the game nor the editor can freeze. Turns are counted and not timed, so the same thing happens on every machine. `while true` without a `wait`, `break` or `return` is refused before the game runs.

**Cost:** time for every change that is written down. In everyday gameplay that was about 5%. And `raw` files are not covered: a wrong pointer there can still crash the game.

**Left out:** stopping the game at the first error, and keeping half of a failed step. The runtime in `runtime/` does the second.
