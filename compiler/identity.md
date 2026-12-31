# What a program is called

Every program has a number of 64 bits. It is in the compiled code, and the runtime puts it into the hash of a world: once for the newest code, and once for each task, for the code that the task began in. So every recorded game rests on it.

`identity.rs` makes this number from what somebody has written, before the compiler does anything else with it. It is a promise: **the same program has the same number, whatever happens inside of the compiler.**

## What makes another program of it

| Another program | The same program |
| --- | --- |
| Another name, also of something that only one function knows | Comments and blank lines, wherever they can be |
| Another type, value, operator or text | Spaces, Windows' line ends, and a new line wherever that ends nothing |
| Another order: of objects, parts, fields, tuning, functions, statements, or values such as in `Gem(worth: 5, size: 2)` | Brackets that change nothing, as in `(a * b) + c` |
| Another name that [the main file gives](../docs/specification.md#two-files-one-name) to an object | Every other name that a file gives to somebody from another file |
| A name that means somebody else, also if the text is the same | Whether something is [private](../docs/specification.md#public-and-private), if every name still means who it did |
| | Another spelling of the same number: `1` and `1.0`, or `100ms` and `0.1s` |
| | The name of the file, the machine, the C compiler, and how it optimizes |

Everything that the compiler reads counts, also if it makes no difference to the game. That is easier to rely on than a list of exceptions, which would have to stay right for ever. So a part that no object has counts as well: if a file that a game uses gets one more of them, the game has another number.

**Order** always counts, because it often decides something: which objects act first, which of two `on touch` events comes first, and what is worked out first. The order of functions decides nothing, and counts all the same.

**Lines and columns do not count,** although the compiler knows them for everything that is written. Messages name them, as in `Pod.touch stopped at line 17`, and debuggers go by them. So they are in the compiled code, and nowhere in what a game remembers:

- An edit that only changes comments, spaces or lines leaves the same program, and the hash of the world stays as it is.
- The new text is compiled all the same, so messages name the lines as they are now.
- Running tasks go over into the new code. It is the same program, so they go on at the same point and with everything that they remember, and messages about them name the new lines as well. After any other edit, a task ends in the code that it began with, and names the lines from there.

## What it does not go by

Before there was this page, the number was made from the text that Rust prints for the compiler's own structures. That had to stay as it was, or no recorded game would have been right any more. All of this was in it:

| What | What it decides | Who can notice |
| --- | --- | --- |
| The line of everything | Which line a message names | Whoever reads it |
| `calls_itself` | Which calls count: at most 64 inside of each other, and each is a turn | A game that reaches a limit |
| `changes` | Whether a loop goes through a copy of its list, which counts as work | A game that reaches a limit |
| `can_fail`, `undo` | Whether a step writes down what it changes, so that it can be put back | Nobody, as long as it is not missing. It costs time, and more than 256 MB in one step are an error |
| `uses`, `reaches` | Whether an edit has to wait for a task | Whoever edits: the message names the task |
| `ends`, `alone` | Where the compiled code has to look again, and who can have a turn at once | Nobody. It only costs time |
| The numbers of functions, texts and columns, and the names of hidden values | Nothing | Nobody |
| `ANY`, which stands for a kind as a whole | Nothing | Nobody. But it is the largest number that a machine can count to, so the same program would have been called something else on a machine with 32 bits |

**None of it is in the number now, and nothing is lost:** all of it follows from the text, and from the rules of this version of Juke. Two programs that had different numbers before have different ones now, unless only their lines were different. `tests/identity.rs` checks that for thousands of small changes.

**Files are not in it either.** A game that is divided into several files is still the same list of objects and parts. The number goes by their order, and not by the file they stand in, the names of the files, or who uses whom. `tests/files.rs` divides all games in the repository at random, and they keep their numbers.

**Two files can have the same name for something.** Here, everybody has a name that is there once, and that stands wherever somebody is meant. An object has the one that the host knows: its own, or the one that the main file gives it. After all objects, the parts get theirs, in the order of the game. A part has its own name if nobody has that yet. If somebody does, a space and a number follow, the first that is free from 2 on: `Health`, `Health 2`, `Health 3`. Nobody can write such a name. So the number tells two of them apart, and what a file calls them is not in it.

**The word `private` is not in it.** As long as every name means who it did, it only decides which code compiles, and never what a game does. But whom a name means can depend on it. If `a.jk` and `b.jk` both have a `Health`, and `b.jk` hides its own, then `Health` in another file is the one in `a.jk`. If they change places in that, the same text means the other one, and that is another number: `Health 2` stands where `Health` was. It is the number that the program would have if that file had said which one it means. `tests/private.rs` hides names in real games and in random ones, and holds that against each other.

`Coin()` can be a new part in one file, and the call of a function in another one that does not know that part. Both are written down in the same way. That is enough, because nothing takes both: a new part can only go into a list, and no function can give one back.

**The version stands for the rules.** If the same text begins to mean something else, for example because the compiler finds a loop that needs no copy, then a step can stop at another place than before. Then `VERSION` has to go up, and every game has to be recorded again. That is for a person to decide. The tests have the exact place where each limit is reached, so nobody can change a rule by accident.

**Version 1** has the rules of 28 December 2026. Every function in a circle of calls counts towards the 64 that can be inside of each other.

## How it is written down

Whole numbers have four bytes, the lowest first. Nothing depends on how wide the machine's own numbers are or in which order it keeps their bytes.

| | |
| --- | --- |
| **program** | the four letters `juke`, the version, a list of things |
| **list** | how many, and then each of them |
| **text** | how many bytes, and then these bytes in UTF-8. So `("ab", "c")` and `("a", "bc")` differ |
| **maybe** | one byte, 0 or 1. After a 1 comes what is there |
| **yes or no** | one byte, 0 or 1 |
| **thing** | 1 object or 2 part, its name as said above, a list of tuning, a list of fields, a list of functions |
| **tuning**, **field** | its name, maybe a type, maybe an expression, a list of given values |
| **given value** | a name and an expression |
| **type** | its name, whether it can be missing (`?`), whether it is a list |
| **function** | 1 `on`, 2 `task` or 3 `function`, its name, a list of parameters, a list of statements |
| **parameter** | a name and a type |

A **statement** begins with one byte that says which one it is:

| | | |
| --- | --- | --- |
| 1 | `let` | name, expression |
| 2 | `=`, `+=`, `-=`, `*=`, `/=` | what is changed, the sign as text, expression |
| 3 | `if` | expression, list of statements, list of statements after `else` |
| 4 | `return` | maybe an expression |
| 5, 6, 7, 8 | `wait`, `start`, `stop`, `needs` | expression |
| 9 | `while` | expression, list of statements |
| 10 | `for each` | name, then 1 and two expressions for `1 to 5`, 2 and a type for `all(Gem)`, or 3 and an expression for a list, then a list of statements |
| 11, 12 | `break`, `continue` | |
| 13 | `destroy` | expression |
| 14 | a call by itself | expression |

An **expression** does as well:

| | | |
| --- | --- | --- |
| 1 | a number | its value in metres and seconds as a 32-bit float, then one byte each for the power of metres and of seconds, as in 1 and -2 for `m/s^2` |
| 2, 3 | a text, a name | text |
| 4 | `a.b` | expression, name |
| 5 | `a(b, c)` | expression, list of expressions |
| 6, 7 | `-a`, `not a` | expression |
| 8 | `a + b` and all others with two sides, also `and` and `or` | the sign as text, two expressions |
| 9 | `make Gem(worth: 5) at place` | name, list of given values, maybe an expression |
| 10 | `a[b]` | two expressions |
| 11 | `Sprite(image: 3)` | name, list of given values |

**Floats** are the 32 bits of IEEE 754, the lowest byte first. Everything that is not a number becomes `7fc00000`. Infinity is `7f800000`, and with a minus `ff800000`. 0 and -0 differ, as they do in a game: `1 / 0` and `1 / -0` are not the same.

## The number itself

FNV-1a with 64 bits: begin with `cbf29ce484222325`, and for each byte, xor it in and multiply by `100000001b3`. The runtime makes the hash of a world in the same way.

It needs no library, and it is good enough for this. Among a million programs, two have the same number with a chance of 3 in 100 million, and programs that differ in one byte never have. It does not keep out somebody who looks for two programs with the same number on purpose, and nothing here needs that. If compiled code or packages are to be found by a number some day, the same bytes can go into a stronger one.

## Something new in the language

- It gets a number that nothing has had yet. What was there before keeps its bytes, so all other programs keep their numbers.
- `identity.rs` does not compile before it says how something new in the tree is written down. The test that reads the bytes back fails if anything is left out.
- `tests/identity.txt` has programs with their bytes and their numbers. **New ones can come in, and those that are there never change.**

## Games that were recorded before

`tests/replay.txt` and `examples/gems/recorded.txt` are from before these numbers. Nothing records them again, and both still come out, byte for byte, because the tests tell the world what each of these programs was called then (`Options::called`). `replay-ids-1.txt` and `recorded-ids-1.txt` have the same games with these numbers. Everything but the hashes is the same.

Whoever has a recording of that kind can do the same. **This has limits:**

- **Somebody has to know the old number of every text that was in the game,** also of those that came in as edits. It cannot be worked out any more. The version of Juke that recorded the game prints it for the text from then: `juke c game.jk` has it near the end, in the line with `VGame game`, and it begins with `0x`. Lines counted, so with one more comment it prints another one.
- **The rules have to be the same.** Before 28 December 2026, some functions in a circle of calls were not counted. If a step came to one of the limits with such a function in it, it can stop at another place now, and then the game goes another way. Neither of the two recordings has such a function.
- **Only a host in Rust can do it.** `juke.h` has nothing for this.
- **It is all or nothing.** The number is in the hash of the whole world, so without the old one, every hash is another one, and nobody can tell from them whether the game is still the same. The values in it can still be compared.
