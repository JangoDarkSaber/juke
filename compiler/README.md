# The compiler

From the text of a game to native code, and a way to run it from Rust. [docs/specification.md](../docs/specification.md) says what the language means. This page is about how it is done.

## The way through it

| Step | File | Knows about C |
| --- | --- | --- |
| Text to tree | `syntax.rs` | No |
| Several files to one list of objects and parts. Lines go on counting from one file to the next, and `Lines` says which file a line is in | `files.rs` | No |
| Which library a file is in, which file `use` means, whether one file can use another one at all, and in which order everything counts | `libraries.rs` | No |
| Whom every name means, what a file knows of the others, what the host calls an object, and who is who in a live edit. After that, only the borders depend on files: what is private, and what is inside of a library | `names.rs`, and `names/advice.rs` for what a message proposes if a name is in the way | No |
| Which parts of a library the game reaches. The others come last, and are not in the number | `names/reached.rs` | No |
| What the program is called, for recorded games. [identity.md](identity.md) says what makes another program of it | `identity.rs` | No |
| Names, types, units, who may have left. [The checker](#the-checker) says which file knows what | `check.rs` and the folder `check/` | No |
| The form in between: every name found, every step in order | `ir.rs` | No |
| What is certain about each function: what it reads and changes, whether it can fail. [facts.md](facts.md) says who goes by it, and how something new gets in | `facts.rs` | No |
| Making that form faster, where it is certain that nobody can notice. [shortcuts.md](shortcuts.md) says how it becomes certain | `shortcuts.rs` | No |
| That form to C | `c.rs` | Yes |
| Finding and running the C compiler, and loading what comes out | `toolchain.rs` | Yes |
| Objects, tasks, effects, errors, tuning, live edits | `../runtime/juke_rt.c`, `juke_rt.h` | Written in it |
| Using it from Rust | `world.rs` | No |
| Using it from anything else, through C | `../c_api/` | Only the interface |

Another backend would replace `c.rs` and `toolchain.rs`, and leave everything before them alone.

The checker looks into a function while it is still at the call, so how much of the stack it needs depends on the program. Hosts call from threads with very different stacks, and one that is too small ends the whole engine. So the compiler brings its own, and `room.rs` says how deep a program can go in it.

The runtime is not a library of its own. The compiler contains its text, compiles it once in each process, and loads it next to the game. So `juke` is a single program, and needs nothing but a C compiler. `JUKE_CC` says which one. Otherwise it is `clang`, `cc` or `gcc`, whatever is there.

All worlds share the compiled runtime. When the last one closes, the library is unloaded and its folder deleted, so a program without a world has nothing on the disk. What the C compiler made of the runtime stays in memory, about 0.2 MB, and the next world loads that instead of compiling it again.

Inside of the C that is generated, names still begin with `v` or `V`, as in `v_keep`, from when Juke was called Volley. Nobody who writes a game or a host sees them.

## The checker

`check.rs` has the way through a game: first a look at all objects and parts, and then one function after the other, for everybody who has it. What it keeps in mind while it does that is there as well, for all files to use. The rest is in the folder `check/`:

| File | What it knows |
| --- | --- |
| `types.rs` | What a value is, with its unit. What a message calls it, and what fits where. And whether the code in a line may use something of somebody else, or if that is private in another file or inside of a library: `may_use` is the one place that every way to a field, a function or a task goes through |
| `places.rs` | Where the values of an object and its parts are kept, and what is in there first |
| `library.rs` | What Juke brings with it: the fields and functions of `Body` and the others, what vectors and lists can do, and functions such as `min` |
| `here.rs` | Who is certain to be there, and what a call or another turn of a loop takes away |
| `statements.rs` | One statement after the other to the form |
| `expressions.rs` | Expressions to the form, and calls of the functions that a game has written |
| `alone.rs` | How a part is checked that no object has, and how everything about it is taken out of the form again |

## What it makes of a game

- **Memory.** Every field has an array of its own, for all objects of a kind, the oldest first. A list of parts is laid out in the same way: one piece of memory, with an array for each field.
- **Undoing.** In a step that can fail, an old value is written down before it changes, and after an error everything is put back from the end. A list that a step fills again gets other memory, so there is nothing to write down for it. If very many values in lists change, the runtime keeps a copy of the whole list instead of every single value. If the compiler can see that nothing can fail, it leaves all of this out.
- **Many at once.** If an update only calculates with its own object, the C compiler can do several objects at a time. Nobody has to ask for it, and it changes no result.
- **Loops over everyone read by row.** `foe.place` in a loop over `all(Foe)` does not have to look up where `foe` leads to, because the loop knows its row.
- **Loops ask many at once.** If a loop begins with a question that few pass, such as whether somebody is close, it asks 32 of them at once and leaves out all others, if the compiler can see that nobody will notice. Only for playing.
- **Loops ask once.** Where a list or a field is, how long the list is, and whether a number is whole is asked once for a loop, if the compiler can see that the loop does not change it.
- **Lists keep their memory.** After a few turns, a list that is cleared and filled again asks for none.
- **What a game cannot see decides nothing.** Room that a list has in memory, links to whoever is gone, and effects that are over never count for the limits of a step. Such links are taken out once after somebody has left, so that no loop has to go past them again and again.
- **Two speeds.** For editing, the C compiler does not optimize, which is quicker to compile. For playing, it does. The game goes the same way with both, to the last bit.
- **Live edits.** A new version of the code goes in next to the old one, which stays for as long as a task runs in it. If only comments, spaces or lines have changed, the tasks go over into the new one at once. The runtime matches kinds and fields by their names, and does not know in which file somebody is. So `names.rs` looks first whether each name still means who it did, and says no before anything is touched. One spare version is kept, so that taking an edit back is quick. Only what an edit changes is gone through: a field that stays as it is costs nothing, however many objects there are.
- **Debugging.** A debugger such as `gdb` stops at lines of the `.jk` file and shows Juke's own names.

## Where the library is

`Body`, `Input`, `Stopwatch`, `Countdown`, `Boost` and `Flag` are part of the compiler and the runtime, about 350 lines together. `check/library.rs` knows their fields and their functions, `c.rs` writes them down, and `juke_rt.c` has effects (`add_effect`, `amount`) and movement (`move_bodies`).

Now that games can use [libraries](../docs/specification.md#libraries), a standard library can be written in Juke. It would get a folder `library/` next to this one, and the compiler would contain its text, as it contains the runtime now. Then only what needs C stays here.

## Testing it

`cargo test` in the root of the repository. The tests in `tests/` only use what the crate offers to everyone.

- `tests/model` is a second implementation that is as simple as it can be, and copies the whole world before every step. `tests/busy.rs` writes random games and holds the compiled code against it after every tick, bit for bit. `GAMES=1000` plays more.
- `tests/identity.rs` has programs whose bytes and numbers never change, and reads the bytes back. It also changes programs in thousands of small ways, to see that whatever makes a difference makes another number. `tests/lines.rs` puts comments, blank lines and spaces wherever they can be, also while tasks are running, to see that nobody notices and that messages name the right lines.
- `tests/files.rs` divides games at random into several files, and gives things in different files the same name. Everything about the game has to stay the same. `tests/names.rs` edits running games in every way that could take one for the other. `tests/who.rs` makes thousands of random edits, one after the other, and knows by itself who is who.
- `tests/private.rs` tries everything that code can do with something private of another file. It also hides names in real games and in random ones, where it is known from somewhere else who uses them, and while a game runs. The recorded games are played with hidden names as well.
- `tests/libraries.rs` makes random games with libraries that use each other, and holds each against the specification and against the same game without any library. It also tries to get over the border in every way that there is, and edits libraries while a game runs. `tests/reached.rs` does everything that it can to parts that a game does not reach, and nobody may notice.
- `tests/command.rs` runs `juke` as somebody types it, also for libraries that are links, and from every folder from which somebody could look at one. Some of these ways go straight there, and others go further in, or out, and come back. Wherever a wrong turn leads to, there are other libraries of the same names. That is in `tests/linked`, and the tests of the Bevy plugin use it too: the plugin finds files on its own, and both have to find the same.
- `tests/advice.rs` does what the messages about names propose, also in thousands of random games, with libraries and without. After each step, every name has to mean who it did, and everybody has to act in the same order, unless the message has said what changes. Whatever it says about that has to be true.
- `tests/facts.rs` says what the facts of small programs have to be, and plays random functions that call each other. The model holds everything that it does against the facts, here and in every other test that uses it.
- `tests/shortcuts.rs`, `tests/many.rs` and `tests/near.rs` play games with the shortcuts and without, and try everything that could make one wrong. With `Speed::Check`, compiled code looks at every shortcut whether it leads to the right place, and ends the program if not.
- `tests/planted.rs` makes mistakes in the compiler on purpose, one at a time, and says which of them no test has noticed. The mistakes are in `tests/planted`.
- `history/runtime/src/vm/native.rs` does the same with the runtime from before Juke, for everything that it knows.
- `tests/replay.rs` and `tests/gems.rs` hold two games against recordings, on Linux, macOS and Windows.
- `tests/at_once.rs` is about the two things that a C compiler is told: that everybody of a kind can have a turn at once, and that something stays where it is in memory while a loop runs. It also asks clang or GCC whether they really do several objects at once then, and asks the processor whether GCC does something in vain that is worth a note. GCC gets other code for that, so run the tests with `JUKE_CC=gcc` as well after a change there.
