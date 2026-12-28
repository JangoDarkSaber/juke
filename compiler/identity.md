# What a program is called

Every program has a number of 64 bits. It is in the compiled code, and the runtime puts it into the hash of a world: once for the newest code, and once for each task, for the code that the task began in. So every recorded game rests on it.

`identity.rs` makes this number from what somebody has written, before the compiler does anything else with it. It is a promise: **the same program has the same number, whatever happens inside of the compiler.**

## What makes another program of it

| Another program | The same program |
| --- | --- |
| Another name, also of something that only one function knows | Comments and spaces, as long as nothing moves to another line |
| Another type, value, operator or text | Brackets that change nothing, as in `(a * b) + c` |
| Another order: of objects, parts, fields, tuning, functions, statements, or values such as in `Gem(worth: 5, size: 2)` | Another spelling of the same number: `1` and `1.0`, or `100ms` and `0.1s` |
| Something stands in another line | The column that it stands in, and Windows' line ends |
| | The name of the file, the machine, the C compiler, and how it optimizes |

Everything that is written counts, also if it makes no difference to the game. That is easier to rely on than a list of exceptions, which would have to stay right for ever.

**Order** always counts, because it often decides something: which objects act first, which of two `on touch` events comes first, and what is worked out first. Even the order of functions does. If several call each other in a circle, it decides which of their calls count towards the 64 that can be inside of each other.

**Lines** count because messages name them, as in `Pod.touch stopped at line 17`. So a comment in a line of its own makes another program of everything below it. It has always been like that. Lines are written down last, apart from the rest, so that this is easy to tell from a real change, and easy to change.

## What it does not go by

Before there was this page, the number was made from the text that Rust prints for the compiler's own structures. That had to stay as it was, or no recorded game would have been right any more. All of this was in it:

| What | What it decides | Who can notice |
| --- | --- | --- |
| `calls_itself` | Which calls count: at most 64 inside of each other, and each is a turn | A game that reaches a limit |
| `changes` | Whether a loop goes through a copy of its list, which counts as work | A game that reaches a limit |
| `can_fail`, `undo` | Whether a step writes down what it changes, so that it can be put back | Nobody, as long as it is not missing. It costs time, and more than 256 MB in one step are an error |
| `uses`, `reaches` | Whether an edit has to wait for a task | Whoever edits: the message names the task |
| `ends`, `alone` | Where the compiled code has to look again, and who can have a turn at once | Nobody. It only costs time |
| The numbers of functions, texts and columns, and the names of hidden values | Nothing | Nobody |
| `ANY`, which stands for a kind as a whole | Nothing | Nobody. But it is the largest number that a machine can count to, so the same program would have been called something else on a machine with 32 bits |

**None of it is in the number now, and nothing is lost:** all of it follows from the text, and from the rules of this version of Juke. Two programs that had different numbers before have different ones now. `tests/identity.rs` checks that for thousands of small changes.

**The version stands for the rules.** If the same text begins to mean something else, for example because the compiler finds a loop that needs no copy, then a step can stop at another place than before. Then `VERSION` has to go up, and every game has to be recorded again. That is for a person to decide. `what_this_version_counts` in the tests has the exact place where each limit is reached, so nobody can change a rule by accident.

## How it is written down

Whole numbers have four bytes, the lowest first. Nothing depends on how wide the machine's own numbers are or in which order it keeps their bytes.

| | |
| --- | --- |
| **program** | the four letters `juke`, the version, a list of things, and then all lines |
| **list** | how many, and then each of them |
| **text** | how many bytes, and then these bytes in UTF-8. So `("ab", "c")` and `("a", "bc")` differ |
| **maybe** | one byte, 0 or 1. After a 1 comes what is there |
| **yes or no** | one byte, 0 or 1 |
| **thing** | 1 object or 2 part, its name, a list of tuning, a list of fields, a list of functions |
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

**The lines** are one whole number each: for every thing, tuning value, field, type, function, statement and expression, in the order in which they are written down above. There is no count in front, because it is certain how many there are.

## The number itself

FNV-1a with 64 bits: begin with `cbf29ce484222325`, and for each byte, xor it in and multiply by `100000001b3`. The runtime makes the hash of a world in the same way.

It needs no library, and it is good enough for this. Among a million programs, two have the same number with a chance of 3 in 100 million, and programs that differ in one byte never have. It does not keep out somebody who looks for two programs with the same number on purpose, and nothing here needs that. If compiled code or packages are to be found by a number some day, the same bytes can go into a stronger one.

## Something new in the language

- It gets a number that nothing has had yet. What was there before keeps its bytes, so all other programs keep their numbers.
- `identity.rs` does not compile before it says how something new in the tree is written down. The test that reads the bytes back fails if anything is left out.
- `tests/identity.txt` has programs with their bytes and their numbers. **New ones can come in, and those that are there never change.**

## Games that were recorded before

`tests/replay.txt` and `examples/gems/recorded.txt` are from before these numbers. Both still come out, byte for byte, because the tests tell the world what these programs were called then (`Options::called`). Whoever has a recording of that kind can do the same. The old number begins with `0x`, in the line with `VGame game` near the end of what `juke c game.jk` prints. It has to be the version of Juke that recorded the game.

`replay-ids-1.txt` and `recorded-ids-1.txt` have the same games with these numbers. Everything but the hashes is the same.
