# Architecture review, 28 December 2026

The five optimizations are done, and modules are next. This is the look in between. **It recommends, and changes nothing.** Every recommendation would be a pull request of its own, and which of them happen is not decided here.

All of `compiler/` and `runtime/` was read for it: `main` at `75ed5a2`, with the pull requests #32 to #35 on top. What was counted or timed says so. The rest is judgment. The review before this one, from 27 December, is in the history of this file.

## In short

**The way through the compiler is right and has held:** text, tree, a checked form in between, facts, shortcuts, C. Five optimizations went in, and none of them needed another form or a rewrite. Four of the eleven recommendations from last time are done, and a fifth is in #35.

**Five things have to come before modules.** With several files and other people's code, each of them would make a game break for reasons that nobody can see:

1. An object that has nothing to do with it can break code that was fine, because the checker goes by the bare names of functions.
2. The order in which functions are written down decides which of them count towards the limit of nested calls. **Done since then.**
3. A part is only checked where an object has it, so a library cannot be checked by itself. **Done since then.**
4. A position is a line and a column. No file is in there.
5. Names have no owner.

**Two more have to come before anybody compiles other people's code:** nested loops can keep the compiler busy for ever, and a long chain of functions makes it crash.

Everything else can wait: compiling only what has changed, another backend, builds for shipping, threads, and finer control over memory.

## How it is organized

| File | Lines | What it does | Verdict |
| --- | --- | --- | --- |
| `syntax.rs` | 559 | Text to tree | Good |
| `identity.rs`, in #35 | 257 | What a program is called | Good. It stands by itself |
| `check.rs` | 2,211 | Where values are kept, the library, names and types, who is certain to be there, and the form in between | Right in what it does, too much in one place |
| `ir.rs` | 475 | The form in between | Good, and still the most valuable file |
| `facts.rs` | 523 | What is certain about each function | Good. Whatever is new cannot be forgotten |
| `shortcuts.rs` | 722 | Rewrites of that form | Good. Each says what has to be certain, and gives a reason where it is not |
| `c.rs` | 1,722 | Writes C | Better: nothing about memory or order is decided here any more. What is left is in 6 |
| `toolchain.rs` | 187 | Runs the C compiler | Good |
| `world.rs` | 567 | Running it from Rust, live edits | Good. It always brings the whole compiler along |
| `juke_rt.h`, `juke_rt.c` | 2,129 | Objects, tasks, undoing, lists, movement, touching, live edits | Good, in clear parts. The library sits in the middle of it |

That is 9,369 lines, where 8,000 were a sign to stop and look. It has grown by 1,806 since the last review: about 1,100 make games faster, 400 are the facts, and 260 the number of a program. Next to it stand 13,452 lines of tests. **I see no reason to make it smaller,** only to divide `check.rs`. That is done, and [compiler/README.md](../compiler/README.md#the-checker) says which file knows what now.

**What is strong:**

- Files depend on each other in one direction only, and Juke needs no crate from anybody else.
- The model plays every random game a second time, as simply as it can, and holds all facts and shortcuts against what really happens.
- 135 mistakes are planted on purpose, one at a time, and every one of them is noticed.
- A new statement does not compile before the facts, the walks through the form and the number of a program know it.

## What is weak

### 1. The checker goes by the bare names of functions

After `if other`, the checker knows that `other` is there. A call can change that. Which fields a function sets is noted in `all_sets`, by the name of the function alone. So everybody who has a function with that name counts:

```juke
object Door {
    other: Door?
    knocks = 0
    on update {
        if other {
            other.knock()
            other.knocks += 1
        }
    }
    function knock() { knocks += 1 }
}
```

This is fine. Then somebody writes an object that has nothing to do with it, and the last line of the `if` is refused, with `other may be missing. Check it first with "if other"`:

```
object Bell {
    other: Bell?
    function knock() { other = none }
}
```

It happens with a part that several objects share as well, and through a function that calls another one. If `Bell` calls it `ring`, everything is fine again. In a library, that would be a function that the author of the game has never seen.

**What to do, in two steps:**

- **By object and function.** A call asks everybody whom it can lead to: the parts or objects behind the link, and all of them if there are several. A part that many objects share counts once, because its code is the same for all of them. This is about 30 lines. I tried it: all tests pass, 478 programs come out the same, and what really can be lost is still refused. It does not help if a called function calls somebody through a link. There, everybody with that name still counts.
- **By what a function really changes.** When the checker comes to a call, it has checked that function already, and knows its types. So it can go by the fields themselves. Only a function that is still being checked, because it calls itself, needs the first way. This belongs to checking a part by itself.

**This is done, both steps at once.** A call asks the functions that it really reaches. Only a call back into a function that is still being checked looks ahead in the text, from there on and through everything it calls. A link that was not known to be there was also taken for certain in two cases, and is not any more: if another field of `self` had been checked, and if it was reached through what a call gives back.

### 2. The order of functions decides which calls count

At most 64 calls can be inside of each other, and only functions that call themselves count, over others or not. `that_call_themselves` looks for them in the order of their numbers, and misses some. The same three functions stop after 95 calls if they are written down as `a`, `b`, `c`, and after 63 as `b`, `c`, `a`.

Nobody notices that in a real game. But with several files, the order of the files would decide it. **Everybody in a circle should count.** That is about 25 lines, and gives the same answer for every order. It changes where a few programs stop, so the version of the numbers in #35 has to go up with it, or it goes in before anything is recorded with them.

**This is done.** Everybody in a circle counts, and `tests/circles.rs` tries every order.

### 3. Nested loops are checked again and again

What is certain at the beginning of a loop has to be certain in every turn. So if a turn takes something away, `again` checks the loop once more without it. If each loop is in an `if` that makes sure of a link, and takes that link away inside, then every loop doubles the work for all loops in it:

| Loops inside of each other | How often a loop's code is checked | Time |
| --- | --- | --- |
| 5 | 62 | 0.2 ms |
| 10 | 2,046 | 12 ms |
| 14 | 32,766 | 0.2 s |
| 17 | 262,142 | 2 s |
| 21 | 4,194,302 | 37 s |
| 49, the most that can be written | 10 to the 15th | for ever |

**It is not urgent for what people write.** The gem game has 15 loops, and one of them is checked twice. In six other programs no loop is. But a text of 150 lines can keep the compiler busy for ever, and in a live edit it does that inside of the game.

The way out is short: remember for each loop what it took away, and begin without that when it is checked again. That is safe, because a loop that begins with less can never keep more. I tried it with 14 lines: 21 loops take 1.9 ms, and 49 take 16. All tests pass, and 478 programs come out the same.

**This is done.** A test counts how often a loop is checked, instead of measuring time.

### 4. A long chain of functions makes the compiler crash

The checker goes into a function when it comes to a call of it, and into the next one from there. If 300 functions call each other in a row, a thread with 2 MB of memory for this is full. Then the program ends without a message, and the host with it. In the main thread, which has 8 MB, it takes 1,200. Blocks inside of each other have a limit of 100 and a message. Functions need the same.

**This is done, and it was closer than written here.** A compiler that is not optimized, as in a debug build of an engine, needs ten times as much. In a thread with 1 MB, which is all that the main thread has on Windows, 6 functions in a row were too many if they call from inside of an `if`. So a limit is not enough, and the compiler has a stack of its own now. `tests/deep.rs` also has the other ways to go deep.

### 5. A part is only checked where an object has it

A file with nothing but `part Health` is refused with `there is no object in this file`, and next to an object that has none, with `no object has a Health, so nothing can use it yet`. The other way round, a part is checked once for everybody who has it: the gem game has 32 functions, and 46 are checked.

**Less stands in the way than it looks.** Nothing in a part depends on who has it, so once is enough. I gave each of the five parts of the gem game to an object that nobody sees: three of them are fine by themselves, and the other two only need another part or the object `Game`, which they name. So the first step is small: check a part as if somebody had it. The second is to make its form once, and copy it for each owner with other columns.

**The first step is done.** A part that nobody has is checked as a kind of its own, and nothing of that stays in the form. Code can also have a link to such a part, which leads to nobody. That needed more than it says here: the compiler refused `hit(who: Health)`, and it crashed if somebody read a field through such a link. The second step only makes the compiler faster, and is open.

### 6. `c.rs` still decides a few things

| What | Where | Where it belongs |
| --- | --- | --- |
| Whether a loop goes through a copy of its list | `St::Each` | **In the form.** The copy counts as work, so this is about what a program does. The model has to work it out a second time today |
| Which list the code of a part belongs to | `list_of`, which takes the name of the function apart | **A field of the function,** which the checker fills. Another way to name functions would break this |
| Which numbers are whole | `whole` | It can stay. If there is a second backend some day, it wants this as well |
| Which lists and fields are asked for once, and handed over to functions | `hold`, `takes_fields` | **It stays.** This is about C, and it rests on the facts |
| Which functions are there a second time without jumps, and in groups for GCC | `is_smooth`, `in_groups` | **It stays,** for the same reason |

### 7. What a question needs is read from the C that was just written

A loop that asks many at once gets its question as a C function of its own. `answers` finds out what has to be handed over by dividing its own C into words. A word counts if it is the name of a local value, or if it is in `names`. There are two kinds of names, and **whatever replaces this has to know both:**

- **Values of the Juke function,** as in `gap_3`. The facts know which ones the code reads.
- **What the backend has made up while it was writing:** `h1_` is a list that is asked for once, `f2_` where a field is, `q3_` something asked for in advance, and `i4_`, `j4_`, `k4_` and `kind4_` where a loop is. Nobody but the writer knows these.

It is right today, because no other word looks like these. If one were missing, the C compiler would refuse the text, so it cannot go wrong in silence. The better way is to write down each name where it is used. That is about 40 lines in one file, and can wait.

### 8. The library is in every file

`Countdown` is known in seven places: the checker, the form, the facts, the shortcuts, the C, the runtime and the model. Of the form's 16 acts 7 belong to the library, and of 36 expressions 4. `Stopwatch` and `Countdown` could be parts written in Juke once there are modules, if code can ask which tick it is. `Boost`, `Flag` and `Body` need the runtime.

### 9. Compiler and runtime agree by hand

`c.rs` writes the kinds of values and the roles of fields as numbers, and `juke_rt.h` has the same numbers as names. `world.rs` repeats 5 structures and 25 functions of the runtime. Nothing checks that they are the same. This was recommended last time, and is still open. A few lines are enough: the C that is generated checks the numbers, and the runtime hands over its sizes when it is loaded.

**This is done, and shorter.** The C that is generated has the names now, so there are no numbers left to agree on. When the runtime is compiled, the C compiler also gets a line for each structure, field, number and limit that Rust takes for granted, and stops if one of them is not the same. Only the types of the functions are still written down twice.

One more of this kind: a kind's name has room for 63 letters in the runtime, and a longer one is cut off without a word. Names have 40 at most, so that is enough today. With the name of a module in front, it would not be. **So no file ever gets into such a name.** Who is meant is settled before that, in `names.rs`.

### 10. The host can change how a game goes

The same game is promised on every machine. But a processor can be told to round in another way, or to treat very small numbers as 0. Engines do the second to be faster, and it holds for everything in that thread. I tried it with a host in C:

| What the host has set | A number that gets a thousand times smaller in every tick | The gem game, 30 hashes in 6,000 ticks |
| --- | --- | --- |
| The usual | Is above 0 for 15 ticks | |
| Very small numbers are 0 | For 12 | The same |
| Round up | For all 40 that I tried | 26 differ |

**The runtime should set the host's settings aside for each tick, and put them back.** That costs less than 0.1 microseconds in each tick, where the gem game takes 0.6. It would also make Juke safe for hosts that stop at floating-point exceptions, which #32 can only do for its own part.

**This is done.** The compiler does the same while it loads or edits a game, because it works on the thread of the host as well. While that rounded down, 0.1 in the code became another number. The recorded evenings of the gem game come out in every setting.

### What else is there twice

| What | Judgment |
| --- | --- |
| What a function changes: in the checker, and `facts.rs` on the form | The checker needs it before there is a form, and only for links. `all_sets` on the tree is left for functions that call themselves |
| A million seconds, 16,777,216 items and four needs, in the compiler and in the runtime | Fine if something compares them, see 9 |
| Walks through the whole form: one in `facts.rs`, one in `shortcuts.rs`, and small ones in `c.rs` | Fine. One only reads and one rewrites, and all of them have to name every statement |
| Five of the eleven settings in `Options` are only for tests and measurements | Better in a struct of their own, when it is decided what the crate promises |

I found no abstraction that is not needed.

## The C is written several times, and that is fine

`c.rs` writes all functions again until nothing changes any more, because what has to be handed over to a function is only known once it is written.

| | How often | Time | Of that, the first time |
| --- | --- | --- | --- |
| The gem game, for editing | 3 | 1.0 ms | 0.3 ms |
| The gem game, for playing | 3 | 1.5 ms | 0.45 ms |
| The painter, for editing | 2 | 0.25 ms | 0.1 ms |
| The jump lab, the crowd, 40 times the guards | 1 | | |
| 100 functions in a row, called in a loop | 101 | 10 ms | 0.1 ms |

An edit of the gem game takes 140 ms, so this is half a percent of it. **I would leave it as it is.** Asking the writer is the only way that can never disagree with what is written. If chains of functions get long one day, the numbers above say when to come back.

## Is it ready for...

**...several files and modules?** Several files, yes, and each with names of its own. That came after this review, and hardly touched the checker. All four of these are there now, as far as a game needs them:

- **A position needs a file.** The smallest way: lines go on counting from one file to the next, and a table says where each file begins. Then only whoever shows a line has to look it up. That is the checker's messages, the runtime's, live edits and `#line`.
- **A name needs an owner.** `things` was one map for the whole game, and fields, tasks and live edits went by text. Two files with a `Health` each were a mistake. Now `names.rs` finds out whom every file means before the checker begins, and gives everybody a name that is there once. A live edit asks there first who is who, by the file, the name in it and everybody who was there before, and nothing of that is in the texts that the runtime compares.
- **The order of the files must decide nothing, or be written down.** The order of the objects decides who acts first, and [the main file](specification.md#several-files) says it.
- **A module has to say what it promises:** its names, their types, what its functions give back, and what they change. Now a file says what it [keeps to itself](specification.md#public-and-private), and everything else is the promise. The checker asks in one place (`may_use`) whether code may use something of another file. It goes by the type of what the code holds, and not by how the code has come to it. For a [library](specification.md#libraries), the promise is what is public in its `main.jk`, and the same place asks for that as well. What functions give back and change is still worked out from their code, with all files at hand. A library that is compiled by itself would have to write that down, and the facts are the start of it.

**...compiling only what has changed?** No, and it can wait. An edit of the gem game changes this many of its 71 C functions:

| Edit | Functions that stay the same, word for word |
| --- | --- |
| Another number in one function | 70 |
| A comment in a line of its own at the top | 47 |
| One more field, in the first or the last object | 40 or 61 |
| One more function, in the first or the last object | 14 or 59 |

The reasons are the same as last time: numbers of functions, lines and columns in the text. At most 60% of an edit can be saved, because the C compiler takes 55 of 140 ms for an empty file. Modules make this more worthwhile, because most of them stay as they are, so it should come after them.

**...another backend?** Nearly. Nothing before `c.rs` knows about C, and none of the shortcuts does. Three things are in the way: the copy of a list from 6, `world.rs`, which calls the C writer directly, and 75 small functions in `juke_rt.h`. These are a part of what Juke means, such as finding an item or counting a turn, and they only exist in C. Another backend would have to call them or write them again. Nothing needs to be done before somebody wants one.

**...shipping a game without the compiler?** Closer than I thought. I compiled the C of the gem game, the runtime and a host of 40 lines into one program. It has 121 KB, loads nothing, and plays the recorded game to the last bit. To make that official:

- `World` has to open compiled code as well, and not only text. Then `world.rs` divides into running and compiling, and a feature of the crate (`compiler`, on by default) leaves the second half out.
- One `#ifdef` in the runtime leaves out live edits and the number of a state, which are 23% and 14% of its machine code.
- `juke.h` needs a function that opens such a game.

**...memory, hardware and threads?** The direction is open, and nothing has been built that would have to go. But the runtime is not ready:

- **Memory:** everything comes from two functions, `get` and `more`, so an engine's own memory can go in there. If there is none left, the program ends. A host needs to hear of it instead. Where the fields of a part in a list are is decided in one place, so other layouts are possible.
- **Threads:** a world has room for one step at a time. What it has left, what it has to put back and which object has its turn are all in `VWorld`. Every thread would need its own, and messages, events, new objects and the limit of a tick would have to be put in order afterward.
- **How much there is to gain:** the facts say which updates cannot notice each other. In the gem game, these are 3 of 21 pairs. So doing different kinds of objects at the same time brings little. There is more in a single loop over many, and in work for the engine, such as preparing sprites.

## Recommendations

**Size** is a guess, and "tried" means that a version of it exists and passes all tests.

| | What | Size | Risk | Needs |
| --- | --- | --- | --- | --- |
| **Before modules** | | | | |
| 1 | **Effects by object and function,** both steps of 1 above | Done | | |
| 2 | **Everybody in a circle of calls counts** | Done | | |
| 3 | **Chains of functions have a limit,** and loops remember what they take away | Done | | |
| 4 | **Sizes and numbers of the runtime are checked** | Done | | |
| 5 | **Divide `check.rs`:** places, library, who is there, and writing the form. Only by moving | Done | | |
| 6 | **Check a part by itself** | Done | | |
| 7 | **Positions with a file** | Done | | |
| 8 | **Names with an owner** | Done | | |
| **Any time** | | | | |
| 9 | **The runtime sets the host's floating-point settings aside** | Done | | |
| 10 | **The copy of a list is in the form, and the list of a part is a field.** And `names_parts` goes, which was only kept for the old numbers | 40 lines | Low: the C has to stay the same | #35 |
| **With modules** | | | | |
| 11 | **The library in files of its own,** and what is possible in Juke | Medium | Low | 8 |
| **Later** | | | | |
| 12 | Names that stay in the C, and lines in a table. Then compiling only what has changed | Large | Medium | 8 |
| 13 | A build for shipping | Medium | Low | |
| 14 | One step for each thread | Large | High | Your decision on what threads are for |
| 15 | Names for a question are written down where they are used | 40 lines | Low | |

**The order that I would take:** 1 to 4 as four small pull requests, then 5 by itself, then 6 and 7, and then modules.

## What I would not do

- **Rewrite `c.rs`, or put another form between `ir.rs` and C.** What it still decides is either about C, or can leave one at a time.
- **Work out beforehand what is handed over to functions,** to write the C only once. It saves half a percent, and the two could disagree.
- **A framework for optimizations.** Three functions that are called one after the other are still easier to read.
- **A trait for backends.** There is one backend. A second one will show what it needs.
- **Move the strategies for GCC and clang out of `c.rs`.** They belong to the backend.
- **Several crates.** A feature is enough for shipping.
- **Threads or a new layout for objects now.** Nothing that we have measured needs them yet.

## What only you can decide

1. **Does the line count for the number of a program?** Decided on 28 December: no. #35 does that.
2. **Does everybody in a circle of calls count?** Decided on 28 December: yes. This is number 2 above.
3. **Who acts first if there are several files?** Decided on 30 December: the order in which the main file names them, and never the order of files on a disk. Files that only others name follow [breadth-first](specification.md#files-that-only-others-name).
4. **Should the runtime set the host's floating-point settings aside?** Decided on 29 December: yes. This is number 9 above. A host that wants its own settings does not get them inside of a tick.
5. **What if two files have the same name for something?** Decided on 30 December: a file that uses both [gives one of them another name](specification.md#two-files-one-name), and the main file decides what the host calls an object. In a running game, [who somebody is](specification.md#who-is-who) goes by the file and the name in it.
6. **What does a file promise to others?** Decided on 31 December: everything that it does not say to be [private](specification.md#public-and-private). The border is the file. The word is not in the number of a program, and a host sees everything.
7. **What does a library promise to games?** Decided on 1 January 2027: only what is public in its [`main.jk`](specification.md#libraries). It never names a file of the game, and libraries do not need each other in a circle. For the order, it is one file.
8. **Does something new in a library make another program?** Decided on 1 January 2027: only if the game [reaches](../compiler/identity.md#what-counts-in-a-library) it. In the files of a game, everything still counts.

## What became of the last review

| | |
| --- | --- |
| Facts in one place, and not a second time in `c.rs`. "Several objects at once" is decided before `c.rs`. Planted mistakes in the repository. Divide `check.rs`. Check a part by itself | Done |
| A number for the program that is defined | In #35 |
| Check that `world.rs` and the runtime have the same structures. Say which Rust modules are promises | Open. The first is number 4 now. The second is a few lines, and can come with 13 |
| The library in its own files. Names that stay in the C | Open, as planned: 11 and 12 |
