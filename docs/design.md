# Why Juke is the way it is

[specification.md](specification.md) says what holds. This page says why, what each decision costs, and what was left out on purpose. It defines nothing.

**The aim:** Juke is to be capable of a whole game engine, and still approachable enough for everyday gameplay code.

## How decisions are made

- **Easy to read comes first.** What makes code harder to read needs a better reason than saving a line.
- **A library before syntax.** The language stays small. What it can do grows through libraries, and a new word has to show that a library cannot do the same.
- **Gameplay code says what should happen.** If the runtime can keep track of something, the programmer should not have to.
- **Speed is the compiler's job.** Simple code should be fast without being written in a special way.
- **More control only where it is needed.** It is added when measurements show the need, and stays out of ordinary gameplay code.
- **Parts instead of inheritance.** What several objects have in common is a part that each of them has. So there is one place to look for a function, and no question of who overrides whom.

## The seven rules, and what they cost

### 1. There is one language

An earlier plan had two tiers, one for gameplay and one for engines. It was dropped, because everything between the two would have needed a border. What remains of a border is planned to be a file marked `raw`, where pointers are allowed and the checks end.

**Cost:** gameplay code gives up what cannot be made fast. A value never changes its type, and code cannot add a field to an object while the game runs. A live edit can.

### 2. Everything has one home, and the rest are links

Nobody has to decide when memory is freed, and nothing has to look for what is not needed any more.

**Cost:** nothing can belong to two owners. Structures that point into each other need links, and code has to answer the question what happens if somebody has left.

**Left out:** a garbage collector, which causes pauses, and counting references, which costs a little everywhere.

### 3. Values are plain, and the same on every machine

A recorded game can be replayed, which makes mistakes easy to find again, and tests can compare whole games.

**Cost:** a little speed in heavy arithmetic, because the C compiler may not reorder or merge calculations. And 32 bits get coarse: about 8 kilometers from the center, the smallest step is a millimeter. Larger worlds have to be split.

**Left open:** a type of its own for numbers with more bits. It would get a new name, so nothing that exists would change.

### 4. What is lent cannot be kept

There is nothing to write about lifetimes, as Rust requires. The compiler refuses what could go wrong.

**Cost:** some useful structures are not possible, such as a reader that holds on to a text. They need a copy or a link.

**When to look at it again:** when engine code that we actually write needs more. Whatever is added then stays out of ordinary gameplay code.

### 5. Speed never changes the game

This is a promise of the language, not a setting. The compiler works out what each function reads and changes, and does several objects at once only where nobody can tell.

**Cost:** some updates that would be fast in parallel will be refused once there are threads. They will have to be split into reading first and changing afterwards.

### 6. The order is fixed

**Cost:** a new object acts one tick later.

**Left out:** one order across all kinds. It is easier to picture, but it makes the processor jump around in memory.

### 7. An error ends one step, and never the game

Half of what a step does must not stay behind: a gem that has left one bag has to be in the other. Old values are written down before they change, and put back after an error. A list that is cleared and filled again gets other memory for it. Where the compiler can see that nothing can fail, it leaves all of this out.

**Cost:** time for every change that is written down, which was about 5% in everyday gameplay. And memory: a list that is filled again in every tick is kept twice. `raw` files will not be covered, because a wrong pointer there can still crash the game.

**Left out:** stopping the game at the first error, and keeping half of a failed step.

## Why a file is a module

`use hero` at the top of a file, and what is in `hero.jk` is known there. That is all there is to learn.

- **No header files, and nothing to export.** The compiler reads the file itself. Whoever writes the same thing down twice, once to declare it and once to define it, sooner or later changes only one of them.
- **Every file names what it needs.** The compiler could look through the whole game instead, and nobody would have to write a line. But then a reader has to look through the whole game as well, and a file that is used in two games would take its names from whatever is there.
- **Files can use each other.** A wolf hunts the hero, and the hero runs from the wolf. In a game that is the usual case and not a sign of bad order, so nobody has to invent a third file for it.
- **The main file decides who acts first.** Something has to, because rule 6 wants a fixed order. The names of files would change the game whenever somebody renames one, and what files say among themselves can go round in circles. The main file is one place that can say it in full. What it leaves out follows breadth-first, so a file that is far away from the main file never comes before one that is nearer.
- **`use` is not a reserved word.** Doors, levers and potions have a `function use()`. The word only means something between objects and parts, where nothing else could begin with it. `with` and `as` only mean something in the same line.
- **Two files can have the same name for something, and whoever needs both says which is which:** `use crops with Health as PlantHealth`. The usual ways put the file in front of the name every time, as `crops.Health` or `crops::Health`. But in Juke, a dot leads from somebody to what they have, as in `foe.health.left`. And a host knows an object by one word, with room for 40 letters. With a name of its own, everything stays one word: in the code, in C, in Bevy and in the runtime.
- **Juke does not choose between two of them.** If the first or the last one counted, a new part in one file could change what another file means, and nobody would hear of it. It is an error now, but only where somebody writes the name. So two libraries can have the same name for something that a game never mentions.
- **What a message proposes changes nothing else, or it says what.** Two objects can look so much alike that code for one of them also compiles for the other. So whoever a name means now keeps it, and the other one gets a new one. If several could have been meant, the message says whom the name means as soon as only one is left. And if the main file has to name one more file, it says whether somebody else acts first then, and how to keep the order. Whom the world outside means by a name, the compiler cannot see. But a running game refuses an edit that would give such a name to somebody else.
- **One more `use` brings everything that is public in a file.** So a message that proposes one names everything else that it settles, and not only what looks doubtful. Code that has come from another file can have meant somebody whom only that file called so, and nobody can see that any more.
- **What somebody is called is not who they are.** Three things are kept apart: the file and the name there, what another file calls them, and what the host calls an object. A live edit goes by the first one, and types are never compared by what they are called alone. So another name can neither lose a field nor give it to somebody else.
- **Moving has to be certain.** Somebody who puts a part into another file, or gives a file another name, should not lose a running game for it. But then nothing is left to go by but the name in the file, and that can be a coincidence. So nobody else may have it, and nothing else may have changed. The other way would be to guess, and a wrong guess puts one thing in the place of another without a word.
- **Several edits must not do what one may not.** Each of them can be fine: a door gets another name for the host, moves to another file, and then somebody writes a new door with the old name. So it is not enough to hold the new version against the last one. Everybody gets a number when they are first there and keeps it for as long as the game runs, and the names that the host has heard belong to these numbers. Whoever cannot be told for certain gets a new one. Sometimes that refuses an edit that would have been fine, and somebody has to save in two steps or start the game again.
- **A file can have more than a game needs.** A part is checked even if no object has it, and nothing of it is left in the game. It never depends on what the objects of a game are like, so a part that nobody uses cannot stop a game. And a file with nothing but parts can be checked by itself.

**Cost:** a line at the top for every file that is needed. If somebody forgets to give a part to an object, a loop over everybody who has it goes through nobody, and the compiler does not say so, because in a library that is as it should be. The same happens if somebody copies a part into a second file and forgets it: that is another part now. And where a name comes from is only said at the top of the file. Whoever looks for every use of a part has to look for its other names as well.

**Left out:** a list of single names to take from a file, a short name for a whole file as in `use crops as plants`, and files that hand on what they use themselves. A file for a game is short enough to know as a whole. If that turns out to be wrong, each of them can come later without changing what is there.

## Why a file says what is private, and not what is public

`private water = 10`, and no other file can use it. Everything without that word is public.

- **The files of a game use each other all the time.** The gem game, divided into four files by topic, uses 35 of its 101 names from another file. With a word for what is public, nobody could divide a game any more without changing it, and every file would begin with a mistake.
- **The border is the file, and not the object.** Whoever writes a file knows all of it, and things in one file often belong together, as a plant and its roots do. So there is one rule, for a whole part and for a single field. `use` already goes by files.
- **It goes by what something is, and never by the way there.** Code can come to a private part in many ways: a public field, a call, a list, a local. If each of them had a rule of its own, one would be missing. So there is only one question, whether this code may use this thing, and `may_use` in `compiler/check/types.rs` answers it. Others may still hold such a thing and hand it back. Many languages refuse a public field with a private type. But then hiding a part would take a second word, in front of every field that has it.
- **By itself, it never changes what a game does.** If it did, a wolf would survive a blast because of a word in front of its `Health`. So a public part is found by its type also in a private field, the word is not in the number of a program, and it can come and go while a game runs. The same text can only come to mean somebody else if, in the same edit, one file hides a name and another one shows it. Then it is another program, exactly as if the text had been changed.
- **A host sees everything.** It asks for `gems` as text while the game runs, so no compiler could warn it. And it needs what is private: the two hosts of the gem game read nine values that no other object or part uses.
- **A private object can have a name for the host, and that is all the name is for.** The host has to tell two of them apart, and only the main file can see to that. If its code could use the name, `private` would end where the main file begins. And nothing else in the main file can have that name, or it would come to mean somebody else as soon as the object is public.

**What a file promises** is everything that it does not hide. That is more than what stands in it: what a function gives back is worked out from its code, and so is which public fields it can change. If a function begins to change `target`, whoever has asked for `target` before a call has to ask again. And which public parts somebody has is part of the promise too. Within a game, nobody has to think of that, because the compiler reads all files every time. For a library, it is a reason to hide what others do not need.

**Cost:** whoever forgets the word has promised something without knowing it, and nobody says so. Within a file, nothing is protected. Somebody who divides a file can find that the two halves need something of each other that is private. And everything or nothing is a coarse choice: others can read and change a field, or neither.

**Left out:** a word for what is public. It would break every game that has several files, and [a library](#why-only-one-file-of-a-library-is-open) does without one. An underscore in front of a name, because hiding something would then change its name, and with it the program and what the host calls it. A list of names at the top of a file, because everything would be written down twice. And fields that others can read and not change: that may come one day, and [roadmap.md](roadmap.md#the-language-itself) has it.

## Why only one file of a library is open

`use library weather`, and a game can use what is public in its `main.jk`. That is all there is to learn.

- **A promise has to be in one place.** In a game, every file is open, because whoever changes one can look through the others. Whoever changes a library cannot look into all games that use it. With one open file, they see what they have promised. Everything else can be divided, renamed and thrown away.
- **It needs no third word.** `private` is about a file, and `main.jk` is about a library. A word between the two would stand in front of most things in a library, and forgetting it would be a promise by accident, in any of its files.
- **A library is built like a game.** Its files name each other in the same way, and its `main.jk` decides the order in there as a main file does. So a file can go from a game into a library as it is.
- **The border goes by what something is,** as the one around a file does, and the same place in the compiler asks for both. What is inside can still come into the hands of a game, and be kept and handed back.
- **A library never names the game.** If it could, a new file in a game might change what the library means, and it would not work in any other game. A cloud still finds the pumpkins, because they have a `Wet`, and that is a part of the library.
- **Files can need each other, and libraries cannot.** Two that need each other can only be used, changed and understood together. So they are one library in two folders.
- **`use library weather` says where something comes from.** If `use weather` were enough, a new file `weather.jk` in a game would take the place of the library without a word.
- **For the order, a library is one file.** Otherwise, dividing it would change who acts first in every game that uses it. And no game could do anything about that, because it cannot name the files inside.
- **The host hears the own name of an object.** With the library in front, as in `weather/Cloud`, no two could ever be in the way of each other. But then a file that becomes a library would be another program, and a host would have two kinds of names. So names can clash, and whoever knows both of them settles it. In a library, that is its `main.jk`, because nobody else should know what is inside. Between libraries, it is the main file of the game.
- **What a game does not reach does not count.** If it did, nothing could come into a library without making the recordings of all its games useless. That only works if nothing else depends on such a part. So it comes behind everybody who counts, takes no name away from them, and gives no other meaning to what their code says. An object always counts, because a host can make one at any time. And whoever counts does so as a whole. If functions that nobody calls were left out, a single new call could bring in everything that somebody has changed in there long before.
- **It does not make anybody more certain.** Who is who in a live edit goes by all names, also by those of parts that do not count. So such a part can be the reason why the folder of another library cannot get a new name while a game runs. Refusing that is a nuisance. Taking one part for the other would be a mistake that nobody sees. Whether a recording fits and who is who are two questions, and each has [its own rule](../compiler/identity.md#what-counts-in-a-library). That is meant to stay, until there is something more certain than a name.
- **A link counts where it is.** Games can share a library by links, and the path says which game somebody is in. If the place counted where the link leads to, a library would find other libraries there, which the game has never heard of, and nobody would be told.

**Cost:** everything that a library shows is in one file, and in a large library that file is long. A field that only the library should use needs a part of its own. Every object of a library is in the game, also if nobody ever makes one. And a new version of a library can have an object whose name is taken, so that a game needs one more line. The compiler says which one.

**Left out:** versions, downloading, libraries inside of libraries, libraries without their source, and a line that hands on what is in another file. All of these can come later without changing what is there. The other direction is the hard one: whatever is open gets used, and closing it breaks games.

## Why through C

C compilers exist for every machine that games run on, they are good at making code fast, and debuggers understand what comes out of them. The part of the compiler that knows about C is kept apart, so another way can take its place. Nobody has to read the C.
