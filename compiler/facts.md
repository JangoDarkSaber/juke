# Facts, and how nothing gets forgotten

Whoever writes a game writes what should happen. The compiler finds out by itself what it can leave out, and for that it has to be certain of something: that a function cannot fail, that a loop does not touch the list that it goes through, that nobody else is looking. These are the facts. [facts.rs](facts.rs) finds them for every function, and for any piece of code that somebody asks about.

**They are found in one place, and only from the form in between** (`ir.rs`), so it makes no difference how the text looked. Two things come from the checker, because that form does not say them: which three columns are one place or velocity, and which functions name a part of somebody else, as in `goal = foe.health`.

## What they say

All of them are about a function and everything that it calls.

| Fact | It says | Who goes by it | If it said too little |
| --- | --- | --- | --- |
| `uses` | Which fields it can read or change, whoever has them | An update that everybody of a kind has at once | The C compiler would refuse the code |
| `reads` | Which fields it looks at, one by one. `uses` says more, a whole place for one of its numbers | Loops that ask many at once: they ask again only if a turn can change one of these | Somebody would be left out, or have a turn, because of an old answer |
| `changes` | Which fields it can change | A loop over a list: it needs a copy only if the list can change. And loops that ask many at once | The loop would read memory that is not the list's any more |
| `reshapes` | Which lists it can make longer or shorter | Loops that ask only once where a list is | The same |
| `makes` | Which kinds of objects it can make. That can move the fields of everyone of that kind | Loops that ask only once where a field is | The loop would read and write memory that is not the field's any more |
| `reaches` | What it uses, and every task that it starts | A live edit: it waits for tasks that still need a field | A task would use a field that is gone |
| `can_fail` | It can end the step with an error, or needs the step to be over, as `destroy` does | An update: whether every object gets a step of its own | An error would leave half of a step behind |
| `undo` | A step that can fail gets here | Every change: whether the old value is written down first | The same |
| `ends` | It starts or stops tasks, and one may be the task that is running | Every call: whether to look if the task is over | A task would go on after its end |
| `alone` | It has to do with nobody but the object whose turn it is | An update that everybody of a kind has at once | Nothing today: whatever could go wrong there can also fail, or needs a loop, and is left out for that. This is for what comes next |
| `calls_itself` | Calls of it count as turns, and only 64 can be inside of each other | Every such call | Going round for ever would end the whole program |

**A fact may say too much, and never too little.** If it says too much, only speed is lost. Two of them also decide what is counted, and so they have to be exact:

- **`calls_itself`.** Every such call is a turn. It is said about everybody in a circle of calls, and about nobody else, so it makes no difference in which order the functions are written down.
- **`changes`, for a list that a loop goes through.** The copy that the loop makes counts, one turn for every eight items, also if nobody ever changes that list. So a step can stop at another place if this fact becomes more precise.

## What stays where it is in memory

A loop is faster if it asks only once where a field or a list is, and not in every turn. It may do that if nothing moves it on the way. Two facts decide about it, and `facts.rs` is the only place that draws the conclusion:

| Question | The answer | Why |
| --- | --- | --- |
| Do the fields of this kind stay where they are? `fields_stay` | Yes, unless somebody of that kind can be made (`makes`) | The runtime moves them only if it needs more room for somebody new, and otherwise only between two steps |
| Does this list stay where it is, and as long as it is? `list_stays` | Yes, unless it can get longer or shorter (`reshapes`) | Changing an item moves nothing |
| What is certain about this one loop? `during` | What it does, itself and through everybody that it calls. Nothing, if it goes on in a later step | By then, everything can be somewhere else |

If one of these answers were wrong, a game would read and write memory that is not its own any more. So the model checks them loop by loop: when somebody is made, or a list gets longer, it asks for every loop that is running whether that was said about it.

## How something new gets in

The form has 24 kinds of statements, 16 acts and 36 expressions, and it will get more. This is what happens to somebody who adds one:

1. **It does not compile.** The tables in `facts.rs` name everything that there is, and every field of it. There is no "and the rest".
2. **It has to answer three questions:** can it fail, has it to do with others, can it end the task that is running? No answer can be left out. And it has to say what it reads and changes.
3. **If nobody can say what it does,** as with code from somewhere else, there is an answer for that: `anything`. Then every function that has it, and everybody who calls one, is treated as if it could do whatever there is to do. The game is right, only slower.
4. **A test fails** until the model has played it, all by itself, so that a wrong answer cannot hide behind something else. The test (`what_each_statement_does`) reads the names from `ir.rs`.
5. **A wrong answer is noticed** then. The model compares everything that it does with the facts, and says for example: *wrong facts: Wolf.update can change Wolf.xs, and they do not say so*.

We tried this out with a new act that turns a list around. Leaving it out did not compile in five places. With an answer that was wrong on purpose, the test stopped with the message above.

Somebody who adds a new fact has to say in `join` what it means for whoever calls a function, and in `none` and `anything` what it is for code that does nothing, and for code that nobody knows. Neither compiles without it.

## Who checks them

**The model** ([tests/model](../tests/model/mod.rs)) does not believe them, neither about functions nor about single loops. Whenever it reads a field, changes one, makes somebody, starts a task or fails, it asks whether the facts of the function that is running allow that, and of everybody who has called it, and of everybody who led to this task. This happens in every test that uses the model, so in all random games too. Whether a loop has to make a copy of its list, and who calls itself, it works out by itself, and compares that with the compiler before anybody has a turn. So a wrong answer is noticed there even if the list is never changed, or the function never called.

**Results worked out by hand** ([tests/facts.rs](../tests/facts.rs)) say what the facts of about 90 small programs have to be, and which step has to stop at which turn. The compiler and the model share the checker, so neither of them would notice a mistake in it. These would. [tests/circles.rs](../tests/circles.rs) does the same for functions that call each other in circles of 14 shapes, in every order in which they can be written down.

**Random calls:** games of many small functions that call each other in circles, over objects, parts, lists and tasks. With the functions in another order, the same has to be certain about each of them, and the game has to go the same way.

**Games without facts.** `Options { facts: false, .. }` treats every function as if it did `anything`. The games go the same way. If a game is ever wrong only with facts, the mistake is in one of them.

**This is testing, and no proof.** A mistake that nobody has played can still be there.

## What is still open

- **What `c.rs` still decides by itself:** which numbers are whole, and what is worth it: which lists and fields it asks for only once, among those that stay where they are. The first one is about arithmetic, and can move out when somebody works on it. What a C compiler is told about memory and about the order of turns is not decided there any more.
- **Facts can become what a module shows to others.** Then a module can be compiled by itself, and compiled again only if its own code or a fact that it relies on has changed.
- **Contracts that somebody can write, and nobody has to.** They would use the same words, such as "changes nothing". The compiler already knows the answer, so it can say at once where that is not so. Long after modules, and only if games or systems code show the need.
