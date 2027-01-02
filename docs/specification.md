# The Juke language

Version 0.1, 26 December 2026

**This is the one document that says what Juke is.** It describes what the compiler does today, and nothing else. Where another document disagrees with it, this one counts. Where the compiler disagrees with it, one of the two has a mistake.

[design.md](design.md) has the reasons, and [roadmap.md](roadmap.md) what is planned. Earlier plans, from when Juke was called Volley, are in [history/docs](../history/docs) and no longer count.

`tests/documents.rs` compiles every Juke example on this page. The tests of the language are in [tests](../tests).

1. [What always holds](#1-what-always-holds)
2. [How a file is written](#2-how-a-file-is-written)
3. [Types and units](#3-types-and-units)
4. [Objects](#4-objects)
5. [Parts](#5-parts)
6. [Links](#6-links)
7. [Functions](#7-functions)
8. [Statements](#8-statements)
9. [Expressions](#9-expressions)
10. [Time and order](#10-time-and-order)
11. [Tasks](#11-tasks)
12. [Making and destroying](#12-making-and-destroying)
13. [Lists](#13-lists)
14. [The library](#14-the-library)
15. [Errors and limits](#15-errors-and-limits)
16. [Live edits and tuning](#16-live-edits-and-tuning)
17. [The same on every machine](#17-the-same-on-every-machine)
18. [The world outside](#18-the-world-outside)
19. [Grammar](#19-grammar)
20. [What is not in the language](#20-what-is-not-in-the-language)

## 1. What always holds

Seven rules. Everything else on this page fills them in, and a change to the language has to keep them.

1. **There is one language.** One syntax, one kind of function, one kind of part and one set of types, for gameplay and for engine code.
2. **Everything has one home, and the rest are links.** An object owns its parts, a part owns its lists, a list owns the parts in it, and a task owns its locals. When the home goes, they go. A link is empty once the one it led to is gone.
3. **Values are plain, and the same on every machine.** A part is plain data. The same inputs give the same game, to the last bit.
4. **What is lent cannot be kept.** A list or a part that is handed out stays with its owner. It cannot be stored, or used after a wait.
5. **Speed never changes the game.** No optimization, layout or number of threads may change what a player can observe.
6. **The order is fixed.** Who acts when depends on the order in the files and on age, and never on where something is kept in memory.
7. **An error ends one step, and never the game.** A step that fails has changed nothing. This holds in the shipped game too.

A **step** is what happens in one piece: the update of one object, one touch, or one turn of a task, up to its next wait.

## 2. How a file is written

A game is one file of UTF-8 text, or [several](#several-files), and their names end in `.jk`. A file holds [objects](#4-objects) and [parts](#5-parts) in any order. A game has at least one object.

**Lines.** Every field and every statement ends with its line. An expression goes on in the next line after an operator or `(`, and in front of `)`, `and` and `or`. Between the things in round brackets stands a comma, a new line, or both.

**Comments** begin with `//` and end with the line.

**Names** consist of the letters from a to z, digits and `_`, and do not begin with a digit. They have 40 characters at most. Small and capital letters are different. By custom, objects and parts begin with a capital letter.

**Reserved words:** `part` `object` `tuning` `task` `function` `let` `if` `else` `return` `wait` `start` `stop` `needs` `and` `or` `not` `while` `for` `in` `break` `continue` `make` `destroy`

**Names that always mean the same:** `self` `true` `false` `none` `dt`, and `owner`, which is kept free. No field, function or local can have them. The names of the [built-in functions](#built-in-functions) cannot be given to a function, and those of types not to an object or a part.

Inside of an object or a part, a name has one meaning. A local cannot have the name of a field, a tuning value or a function next to it, or of another local that is still known.

### Several files

The world outside opens the main file. A file says at the top which others it needs:

```juke
// arena.jk
use hero
use enemies/wolf

object Arena {
    on update { }
}
```

```juke
// hero.jk
object Hero {
    left = 3
    body: Body(radius: 0.4m)
}
```

```juke
// enemies/wolf.jk
use hero

object Wolf {
    body: Body(radius: 0.5m)
    on touch(hero: Hero) { hero.left -= 1 }
}
```

- **`use hero` makes the objects and parts in `hero.jk` known in this file,** and in no other. So every file names what it needs itself, and a reader sees where a name comes from. What `hero.jk` uses is its own business. Two files can use each other.
- **There is nothing else to write.** No file repeats what is in another one, and nothing has to be exported. A file can keep something to itself, and says so with [`private`](#public-and-private).
- **Files are looked for in the folder of the main file,** whoever names them: `use enemies/wolf` is `enemies/wolf.jk`. The names of files and folders have letters, digits and `_` in them and do not begin with a digit, and small and capital letters differ on every machine. A file that nobody names is not part of the game.
- **The main file decides the order.** Whatever goes [by the order of the files](#10-time-and-order) goes through the main file from top to bottom, and through each file that it names at the place where it names it. What other files name changes nothing about that. Files that only others name come [after everything in the main file](#files-that-only-others-name).
- **Two files can have the same name for something.** Whoever needs both [gives one of them another name](#two-files-one-name).
- **Files that several games use are a [library](#libraries).**

A game can be divided without changing it: if every name still means who it did and the order stays the same, it is the same program, with the same [number](#17-the-same-on-every-machine). A recorded game goes the same way. What a file calls others is only known in there, so a new file repeats the `use` lines that its things need, with [the same names](#two-files-one-name) behind `with`. For what has stayed in the old file, it uses that one as well. The order stays the same if the things that go into a file have been next to each other, and its `use` stands where they were. What is in one file stays together, so a file with things from different places changes the order.

`use` stands between objects and parts, in a line of its own. Everywhere else it is a name like any other, so a door can have a `function use()`.

#### Files that only others name

The main file does not have to name every file. Those that it leaves out come after everything in the main file, and they follow each other **breadth-first**:

1. **The first round** has the files that are named in the files that the main file names. Juke looks through those in the order in which the main file names them, and through each of them from top to bottom.
2. **The second round** has the files that are named in the files of the first round. Juke looks through these in the order of the first round, and again from top to bottom. So it goes on, round by round, until there is no new file.
3. **A file is there once.** If the main file names it, its place is there, whoever else names it. Every other one has its place where it is named first in these rounds. Naming it again changes nothing, so files that use each other have a clear order too.

In all of this, a [library](#libraries) is one file.

| File | What it names, from top to bottom |
| --- | --- |
| `arena.jk`, the main file | `level`, `hero` |
| `level.jk` | `wolf`, `gem` |
| `hero.jk` | `sword`, `gem` |
| `wolf.jk` | `pack`, `level` |

Here `level` and `hero` have their places in the main file. After everything in there come `wolf`, `gem` and `sword`, and then `pack`. The gem is before the sword, because `level.jk` names it first. The pack is last, although `wolf.jk` names it, because all others are nearer to the main file.

**If the main file names every file, it says the whole order by itself.** If it leaves some out, a `use` in another file can decide about these. Somebody who adds, moves or takes out such a line can change who acts first among them. Then it is [another program](#17-the-same-on-every-machine), and old recordings do not fit it. The same can happen if the main file names one of them after all. Even at the end of the main file, that one comes before the others that it leaves out. The order stays the same if the main file first names those that have come before it, in the same order.

#### Two files, one name

Health is how much a pumpkin can take, and also how long its water lasts. Both files have a good reason to call it that. A file that needs both gives one of them another name, behind `with` in its `use`:

```juke
// farm.jk
use combat
use crops with Health as PlantHealth

object Pumpkin {
    health: Health
    growth: PlantHealth
    on update { growth.dry_out() }
}
object Rain {
    on update {
        for each plant in all(PlantHealth) { plant.water = 20s }
    }
}
```

```juke
// combat.jk
part Health {
    left = 100
    function hurt(damage: number) { left -= damage }
}
```

```juke
// crops.jk
part Health {
    water = 20s
    function dry_out() { water -= dt }
}
```

- **What the file says itself comes first:** its own objects and parts, and the names that it gives. After that comes what is public in the files that it uses.
- **Juke does not choose.** If two of those files have the name, it is an error to write it, and only then: `Health is in combat.jk and in crops.jk. Give one of them another name, as in "use crops with Health as CropsHealth". Then Health in this file means the one in combat.jk`.
- **The new name takes the place of the old one, in this file and in no other.** It is still the same part or object, so whoever calls it something else can be handed a link to it. The order stays as it was, too.
- **Several names** follow each other: `use crops with Health as PlantHealth, Seed as Corn`.
- **A new name has to be free:** it cannot be the name of something in this file, of something else that this file gives a name, or of a type that Juke brings with it.

**The main file also decides what the [world outside](#18-the-world-outside) calls an object.** That is the name that it gives, or else the name of the object itself. No two objects can be called the same there. So if there is a `Door` in two files, the main file says `use dungeon with Door as DungeonDoor`, and otherwise the game does not compile. Messages from a running game call it that as well. What other files call an object is their own business, and nobody outside asks for a part.

#### Public and private

Everything in a file is public: whoever uses the file can use all of it. What has `private` in front can only be used by the code in the file itself.

```juke
// garden.jk
use crops

object Pumpkin {
    plant: Plant
    ripe: bool

    on update {
        plant.grow()
        if plant.height > 3 { ripe = true }
    }
}
```

```juke
// crops.jk
part Plant {
    tuning { private thirst = 0.5 }
    height = 0
    private water = 10
    roots: Roots

    function pour(liters: number) { water += liters }
    function grow() {
        if drink() { height += dt / 1s }
    }
    private function drink() {
        if water <= 0 { return false }
        water -= thirst * dt / 1s
        return true
    }
}
private part Roots { depth = 1 }
```

If `garden.jk` said `plant.water = 5`, the game would not compile: `water is private in crops.jk, so only that file can use it`.

- **It can stand in front of an object, a part, a field, a tuning value, a function or a task,** in the same line. An event has no name that anybody could use, so it cannot be private.
- **Only code in the same file can use it.** That is reading and changing, calling, starting and stopping, making one, and giving it a value by its name, as in `Plant(thirst: 1)`. It does not matter which object the code belongs to, or whether the file is the main file.
- **What is in something private is private too.** Nobody else can use `plant.roots.depth`, although `roots` is public.
- **Others can have the same name for something.** A private name is not known to them, so it never makes one unclear.
- **By itself, it never changes what a game does.** As long as every name still means who it did, the game is the same program with it or without it, with the same [number](#17-the-same-on-every-machine). So it can come and go while the game runs. But if one file hides a name and another one shows it, that name can mean somebody else from then on. That is another program, and a running game treats it [like any other edit](#16-live-edits-and-tuning).
- **The [world outside](#18-the-world-outside) sees everything,** also what is private.

**Something private can come into the hands of others:** out of a public field, a link, a list, or as what a function gives back. That is allowed, and it opens nothing. What code can do with it depends on what it is, and not on how the code has come to it:

| With something of a private type, another file can | It cannot |
| --- | --- |
| Keep it in a local, as in `let some = plant.roots` | Write the type. So it has no field, no parameter and no list for it |
| Ask whether somebody is there, with `if` and `needs`, and compare it with `==` | Use anything in it: fields, tuning, functions and tasks |
| Hand it back: to a function of that file, or into a public field that is a link | Make, change, copy or destroy one |
| Count a list of them, and go through it. In a list of private objects are only links, so it can also be changed | Change a list of private parts. They belong to their list, so that would make them or throw them away |

**A public part is found wherever it is.** `all(Health)`, `on touch(prey: Health)` and a link to a `Health` go by the part, and not by the name of a field. So they find a `Health` in a private field too, and that of a private object. Whoever finds it can use it like every other one, and that includes destroying who has it. If nobody else should find a part, the part itself has to be private. So it is never a secret which public parts somebody has: if an object has [the same one twice](#5-parts), code that asks for that part is unclear, also if both are in private fields.

**The world outside needs a name for a private object as well.** If two objects would be called the same there, the main file gives one of them [another name](#two-files-one-name), also if that one is private: `use dungeon with Door as DungeonDoor`. Then this name is only for the world outside. Code cannot use it, not in the main file either, and the main file cannot call anything else that. No other file can give a private object another name, and nobody can give one to a private part.

`private` is no reserved word. Wherever it does not stand in front of one of these names, it is a name itself, so a field can be called `private`.

#### Libraries

A **library** is a folder with files that several games can use. It is in the folder `libraries`, next to the main file of the game, and has a `main.jk` in it. That can also be a link to a folder somewhere else, so games can share one. Whoever needs it says `use library`:

```juke
// farm.jk
use library weather

object Pumpkin {
    wet: Wet
    size = 1

    on update {
        if wet.water > 3 {
            size += 1
            wet.dry()
        }
    }
}
```

```juke
// libraries/weather/main.jk
use clouds

object Weather {
    sky: Sky

    on update { sky.drift() }
}
part Wet {
    water = 0
    function dry() { water = 0 }
}
```

```juke
// libraries/weather/clouds.jk
use main

part Sky {
    next = 5s
    function drift() {
        next -= dt
        if next <= 0s {
            next = 30s
            make Cloud
        }
    }
}
object Cloud {
    left = 10s
    on update {
        for each plant in all(Wet) { plant.water += dt / 1s }
        left -= dt
        if left <= 0s { destroy self }
    }
}
```

If `farm.jk` said `make Cloud`, the game would not compile: `Cloud is inside of the library weather, so only that library can use it`.

- **From outside, a library is one file.** Whoever uses it can use what is public in its `main.jk`. What is in its other files is for the library alone, and for everybody else it is as if it were private there. So it can come [into the hands of others](#public-and-private) in the same ways, and that opens nothing either. `private` itself still ends at the file, also inside of a library.
- **`use library weather` is always `libraries/weather/main.jk`,** whoever says it. A library is named with one word. With `with`, something in it gets another name as in every file: `use library weather with Wet as Damp`.
- **In a library, paths begin in its own folder.** There, `use clouds` is the file next door, `use more/rain` is one in a folder of the library, and `use main` is its `main.jk`. Its files can use each other, as in a game.
- **A library can use other libraries, and never a file of the game.** So nothing in the files of a game can change what a library means. Libraries cannot use each other in a circle, because those that need each other are one.
- **What is in the folder `libraries` can only be used as a library.** `use libraries/weather/clouds` is an error, in a game and in a library. A game that keeps files of its own in a folder of that name has to give the folder another one.
- **`library` is no reserved word.** It only means this with one more name behind it in the same line. So `use library` is the file `library.jk`, and `use library with Foo as Bar` is, too.

**For the order, a library is one file as well.** Its place is where the main file of the game names it. If only others do, it is [behind everything in the main file](#files-that-only-others-name), and a library that several others need is there once. Inside of it, its `main.jk` decides in the same way: it goes from top to bottom, with each file that it names at that place, and then come those that only others in the library name. Where these files name other libraries, that counts in this order too. So nothing is ever between two objects of one library, and it can be divided without changing any game, as long as its own order stays.

**The [world outside](#18-the-world-outside) hears of every object in a library,** also of those that are inside, and calls it by its own name. So no two can have the same one:

| Who would be called the same | Who gives one of them another name |
| --- | --- |
| Two objects in one library, or an object inside and a public part in `main.jk` | The `main.jk` of that library, as in `use clouds with Cloud as RainCloud`. This is what everybody outside calls it from then on |
| Two objects from different libraries, or one from a library and one of the game | The main file of the game, as in `use library weather with Cloud as RainCloud` |

The main file of a game can name every object of a library like that. If code cannot use it, the name is only for the world outside, as for something [private](#public-and-private). No other file can do that. It does not work for parts that are inside, because the world outside never hears of parts.

**A library can have more in it than a game needs.** Parts that the game does not reach are checked like everything else, but they [do not count](#17-the-same-on-every-machine). So a library can get new ones, and the recordings of its games still fit.

**It can also be looked at by itself,** with `juke check libraries/weather/main.jk`. Then it finds the same other libraries as in a game. The folder decides that: a main file in `libraries/weather` is a file of this library, also if it is a small game that shows what the library can do. So do not keep a game in a folder that happens to be called `libraries`. It would be taken for a library, and would look for others next to itself.

**If the folder is a link, it counts where the link is,** and not where it leads to. The library is called what the link is called, and the others that it uses are next to the link. So games that share `weather` can each have a `wind` of their own. Nothing that lies around the shared folder gets into a game. This is so for everybody who looks for files, also if somebody only looks at the library by itself.

What counts then is the last library that the path names, if the path ends there. So `libraries/weather/clouds/../main.jk` is the same file of the same `weather`. Behind a link, `..` goes where the system goes. If that is out of the library, the file counts where it is.

What Juke brings with it, such as `Body` and `Countdown`, is [known everywhere](#14-the-library), without `use`.

## 3. Types and units

| Type | What it is | Written as |
| --- | --- | --- |
| `number` | A plain number | `5` `0.25` |
| `time` | | `0.5s` `250ms` |
| `distance` | | `3m` |
| `speed` | | `6m/s` |
| `acceleration` | | `20m/s^2` |
| `bool` | Yes or no | `true` `false` |
| `Place` | Three distances | `vec(1m, 0m, 2m)` |
| `Direction` | Three plain numbers | `vec(0, 0, 1)` |
| `Velocity` | Three speeds | `vec(3m/s, 0m/s, 0m/s)` |
| `Dog?` | A link to an object of this kind, or to nobody | `none` |
| `Health?` | A link to whoever has this part, or to nobody | `none` |
| `list of Coin` | See [Lists](#13-lists) | |
| `Body` `Input` `Stopwatch` `Countdown` `Boost` `Flag` | See [The library](#14-the-library) | |

**Numbers** have 32 bits, as IEEE 754 defines them, and always will. Whole numbers are exact up to 16,777,216. Dividing by zero gives infinity, or something that is not a number. That is no error by itself. It becomes one as a time, as a place in a list or as the length of a list.

**Units** stand right behind the digits. They are checked while compiling and are gone afterwards. Adding and comparing needs the same unit. Multiplying and dividing makes a new one: `6m / 2s` is a speed, and `2m * 3m` is a number in m^2, which can be kept in a field or a local although it has no name.

**Vectors** have `x`, `y` and `z`. Up is `y`.

**Text** stands between two `"` in one line, and there is no way to write a `"` inside of it. A text can be kept in a local, compared, given back by a function, and handed to `say` and `cue`. It has no type name, so it cannot be a field or a parameter.

A value never changes its type.

## 4. Objects

An object is something in the level that acts by itself.

```juke
object Door {
    tuning {
        open_time = 0.4s                // can be changed while the game runs
        height = 2.5m
        half_way = height / 2
    }
    body: Body(radius: 1m)
    lift = 0m                           // a distance, because of its first value
    is_open: bool
    last_visitor: Visitor?              // nobody yet
    pause: Countdown

    on update {
        if is_open and pause.finished() { is_open = false }
        if is_open { lift = height } else { lift = 0m }
    }
    on touch(visitor: Visitor) {
        last_visitor = visitor
        is_open = true
        pause.start(open_time)
    }
}
object Visitor {
    body: Body(radius: 0.4m)
}
```

**Fields** are written `name = value`, `name: Type` or `name: Type = value`. A first value has to be known before the game runs: a number, `true`, `false`, a tuning value from further up, and what `+`, `-`, `*` and `/` make of them. Without one, a field begins with zero, `false`, nobody, or an empty list. Vectors, links and lists always begin like that.

**Tuning** values are numbers with any unit. Code can read them, but not change them. Everyone uses the value in the file, until somebody gets a value of its own: from the [world outside](#18-the-world-outside), or when it is [made](#12-making-and-destroying). See [Live edits and tuning](#16-live-edits-and-tuning).

An object also has [events](#10-time-and-order), [tasks](#11-tasks) and [functions](#7-functions). Its own fields are read by name, and `self` is a link to itself.

## 5. Parts

A part is what several objects have in common: fields, tuning, functions and tasks. There is no inheritance.

```juke
part Health {
    tuning { most = 100 }
    left = most
    poisoned: Flag

    function hurt(damage: number) {
        left -= damage
        if left <= 0 { destroy self }   // the object that has this part
    }
    task poison(length: time) {
        poisoned.hold()
        wait length
        hurt(5)
    }
}
object Wolf {
    health: Health(most: 60)            // its own tuning for this use
    on update { }
}
object Mage {
    health: Health
    enemy: Health?                      // a wolf, a mage, or whoever else has a Health
    on update {
        if enemy and enemy.left > 50 {
            enemy.hurt(1)
            start enemy.poison(2s)
        }
    }
}
```

- A field of a part's type **is** the part. It begins, lives and goes with its object, and cannot be replaced. `Health(most: 60)` gives values to its tuning, and to nothing else.
- Inside of a part, its own fields are read by name. `self` is the part, and where a link is wanted, a link to whoever has it.
- A part can have parts, up to 8 inside of each other, but not itself. It cannot have events.
- **Nobody has to have a part.** It is checked all the same, as if an object had it, so a file can have more parts than a game uses. A link to a part that nobody has leads to nobody, and `all(Health)` goes through nobody. An edit can still give it to an object later.
- An object can have the same part twice, under two names. Then no link can lead to one of them, because it would not be clear to which. The compiler says so where the code asks whether somebody is there.
- A part in a [list](#lists-of-parts) follows the rules there.

## 6. Links

`target: Dog?` leads to a dog, or to nobody. A link remembers who it means. It is empty as soon as that one is gone, and never leads to a newcomer.

**Before a link is used, it has to be certain that somebody is there.** The compiler asks for it:

| In the code | From then on |
| --- | --- |
| `if target { ... }`, also with `and` | Certain inside of the braces |
| `if not target { return }` | Certain after it |
| `needs target`, in a [task](#11-tasks) | Certain. For a parameter or a local also after a wait, because the task ends if that one goes |
| `make Dog` | What it gives back is certain |
| A parameter of type `Dog`, without `?` | Certain. Whoever calls has to be certain |

What was certain is not any more after a wait, after the link is set, and after calling something that can change a field which leads there. The compiler looks into what is called.

`==` and `!=` say whether two links mean the same one. All links to nobody are equal. `target == none` asks whether there is nobody, but only `if target` makes the compiler certain that there is somebody.

Where a part is wanted, an object does not do: `hit(wolf.health)`, and not `hit(wolf)`.

## 7. Functions

```juke
object Archer {
    aim: Direction
    target: Archer?
    range = 0m

    on update {
        if target { aim = way_to(target.range, 3m) }
    }
    function way_to(near: distance, far: distance) {
        if near > far { return vec(0, 0, 0) }
        return vec(near / far, 0, 1)
    }
}
```

Parameters have a type: a number with its unit, `bool`, a vector, or a link. Lists and the library's types cannot be handed over, and neither can a part that a list keeps. A parameter can be changed inside of the function, which changes nothing outside.

What a function gives back is worked out from its `return`. All of them have to give the same type, and if one does, then every way through has to end with one. A link that may lead to nobody has to be kept with `let` and checked.

A function can call itself, directly or over others. If it gives something back, a `return` further up has to have said what. At most 64 calls of such functions can be inside of each other. If several call each other in a circle, every one of them counts, in whatever order they are written down. Whoever only leads to a circle does not.

A function belongs to the step that calls it, so it cannot wait.

## 8. Statements

| | |
| --- | --- |
| `let way = target - place` | A new local. It can be changed later, and is known until the end of its block. `none` alone does not say to what kind it leads, so a local cannot begin with it |
| `x = 1`, `x += 1`, `-=`, `*=`, `/=` | Changes a local, a field, a field of somebody else, one axis of a vector, or something in a list. Nothing else can be changed, such as what a call gives back |
| `if a { ... } else if b { ... } else { ... }` | `else` can stand on the next line |
| `while a { ... }` | Asks before every turn. `while true` needs a `wait`, a `break` or a `return` inside |
| `for each i in 1 to 5 { ... }` | 1, 2, 3, 4, 5. Both ends are worked out once. If the first is larger, there is no turn. Changing `i` does not change the next turn |
| `for each coin in coins { ... }` | Everything in a [list](#13-lists) |
| `for each dog in all(Dog) { ... }` | Everyone of this kind, or everyone who has this part, in the [fixed order](#10-time-and-order). It goes through those who were there when the loop began |
| `break`, `continue` | Leaves the innermost loop, or goes on with its next turn |
| `return`, `return x` | Ends a function, an event or a task. Only a function can give something back |
| `wait`, `start`, `stop`, `needs` | See [Tasks](#11-tasks) |
| `make`, `destroy` | See [Making and destroying](#12-making-and-destroying) |
| `hurt(5)` | Calls a function. What it gives back can be left alone |

A loop over a list or over `all(...)` cannot wait. The other loops can, in a task. The compiler refuses a line that can never run, and one that does nothing, such as `1 + 1`.

## 9. Expressions

From the strongest binding to the weakest:

| | |
| --- | --- |
| `a.b` `a[i]` `f(x)` | |
| `-a` | |
| `*` `/` | |
| `+` `-` | |
| `==` `!=` `<` `>` `<=` `>=` | Two things at a time. Write `0 < a and a < 5` |
| `not` | `not a == b` is `not (a == b)` |
| `and` | The right side is only worked out if the left one is true |
| `or` | The right side is only worked out if the left one is false |

Everything is worked out from left to right, and a value is read when its turn comes. What was read keeps its value, even if something further right changes the field.

**What works with what:** numbers with `+` and `-` if they have the same unit, and with `*` and `/` always. Vectors with `+` and `-` if they have the same unit, and with `*` and `/` by a number. `<` and the like compare numbers of the same unit. `==` and `!=` compare numbers, vectors, `bool`, texts and links with their own kind.

### Built-in functions

| | |
| --- | --- |
| `min(a, b)`, `max(a, b)` | Of two numbers with the same unit |
| `lerp(a, b, t)` | `a + (b - a) * t`, for numbers or vectors. `t` can be outside of 0 to 1 |
| `vec(x, y, z)` | A vector of three numbers with the same unit |
| `v.length()` | How long a vector is |
| `v.normalized()` | The same direction with length 1, or zero if it has no length |
| `v.is_zero()` | Whether all three are zero |
| `all(Dog).count` | How many there are |
| `say("...")`, `cue("...")` | See [The world outside](#18-the-world-outside) |
| `dt` | The length of a tick, a time |

## 10. Time and order

The world outside lets the game run in ticks of equal length. There are 60 in a second, unless it asks for another number from 1 to 1000. In every tick:

1. The input for this tick arrives.
2. **Updates.** Everyone with `on update` has a turn: kind by kind, in the order of the [files](#several-files), and within a kind the oldest first.
3. **Tasks** whose time has come have a turn, in the order in which they were started.
4. **Movement.** Every [Body](#body) that gameplay code moves is moved.
5. **Touches.** All pairs that have begun to touch are found first. Then `on touch` runs for each of them: by who is told, in the order of point 2, and then by whom it touches, in the same order.
6. The memory of those who are gone is cleared up. Nobody can notice when.

**Touching:** a body is a ball. Two bodies touch when their middles are not further apart than both radii together. A body without a radius touches nobody. Only an object with a Body can have `on touch`. `on touch(gem: Gem)` runs once, when the two begin to touch, and again only after they were apart. The type can be a part, for whoever has it. An object can have one for each type, and one `on update`.

**Newcomers** can be linked to and changed at once. Their own first turn, movement and touch are in the next tick.

**Whoever is destroyed** is gone for everyone when the step is over. Turns that were still to come are left out. If two destroy each other, the first one does it.

## 11. Tasks

A task is something that takes time. It belongs to the object it is started on.

```juke
object Guard {
    tuning {
        wind_up = 0.5s
        rest = 1s
    }
    target: Hero?
    busy: Flag

    on update {
        if target and not busy.is_on() { start attack(target) }
        if not target { stop attack }
    }
    task attack(hero: Hero) {
        needs hero                      // if the hero goes, this ends
        busy.hold()                     // for as long as this task runs
        cue("growl")
        wait wind_up
        hero.health -= 10
        wait rest
    }
}
object Hero { health = 100 }
```

| | |
| --- | --- |
| `start attack(target)`, `start foe.stun(2s)` | Begins a task, and goes on with the next line. From an update, its first turn is in the same tick. From a touch or a task, or for somebody who has just been made, it is in the next |
| `stop attack`, `stop hero.dash` | Ends it. If it does not run, nothing happens |
| `wait 0.5s` | Goes on later. A time is rounded up to whole ticks, and is one tick at least |
| `wait body.slide(way, time)` | Moves its own [Body](#body), and goes on when it is there |
| `needs hero` | Ends this task when that one goes, or on this line if that one is gone already. For four others at most |

An object runs one task of each name at a time. Starting it again ends the first one.

A task ends with its owner. Any other tie has to be written down: handing somebody to a task does not tie the two together. After a wait, the compiler asks what should happen if that one has left: write `needs`, or check with `if`.

**What a task holds lasts as long as it runs**, however it ends. There is no cleanup to write or to forget.

| What happens to the task | What it holds | What is noted |
| --- | --- | --- |
| It reaches its end, or a `return` | Ends | Nothing |
| It is stopped | Ends | "it was told to" |
| It is started again | Goes on until the new one has had its first turn. So an effect that is renewed has no gap | "it was started again" |
| It stops itself | Ends, and no further line runs | Nothing |
| It starts itself again | Goes on until the new one has had its first turn. No further line of the old one runs | Nothing |
| Its owner is destroyed | Ends | Who is gone |
| Someone it needs is destroyed | Ends | Who is gone |
| Someone is gone already when it says `needs` | Ends on that line | "what it needs is gone" |
| An error | Ends | The line and the message |
| An edit goes in | Goes on, with the code that it began with. The next one uses the new code. If only comments or spaces have changed, it is the same code | Nothing |

The notes are for whoever makes the game, as in "attack on Guard stopped: Ada is gone".

## 12. Making and destroying

```juke
object Nest {
    body: Body
    birds: list of Bird

    on update {
        if birds.count < 3 {
            let bird = make Bird(speed: 4m/s, nest: self) at body.place + vec(0m, 1m, 0m)
            bird.age = 1
            birds.add(bird)
        }
        for each bird in birds {
            if bird.age > 100 { destroy bird }
        }
    }
}
object Bird {
    tuning { speed = 3m/s }
    body: Body(radius: 0.2m)
    nest: Nest?
    age = 0
    on update { age += 1 }
}
```

`make Bird(name: value)` makes an object. In brackets stand first values for its own fields, and tuning values that belong to this one from then on. Fields of its parts, lists and the library's types cannot be given. Here, and wherever else values are given by name, each name stands once. `at` says where, and needs a [Body](#body). It gives back a link, and can stand alone.

`destroy bird` destroys an object. A link to a part destroys the object that has it. Until the step is over, everyone is still there.

## 13. Lists

| What is in it | |
| --- | --- |
| `list of number`, and the other numbers | The numbers |
| `list of Place`, `Direction`, `Velocity` | The vectors |
| `list of Dog`, where `Dog` is an object | Links to dogs that live in the level |
| `list of Coin`, where `Coin` is a part | The coins themselves |

There are no lists of `bool`, of lists, or of what is in the [library](#14-the-library).

| | Numbers and vectors | Objects | Parts |
| --- | --- | --- | --- |
| `coins.count` | Yes | Without those who are gone | Yes |
| `coins.add(x)`, at the end | Yes | Yes | `coins.add(Coin(worth: 5))` |
| `coins.clear()` | Yes | Yes | Yes |
| `coins.has(x)` | Yes | Yes | |
| `coins.remove(x)`, the first one that is equal, if there is one | Yes | Yes | |
| `coins[3]`, to read or change | Yes | | Yes |
| `coins.resize(10)` | What is new is zero | | What is new has the first values of the part |

The first item is `coins[0]`. The number in brackets has to be a whole one, and has to be in the list. Otherwise the step ends with an error. A list of objects has no `dogs[3]`: whoever is gone leaves the list, so no place in it stays the same.

**Loops:** `for each` goes through what was in the list when the loop began, whatever happens to the list in the meantime. What is added waits for the next loop. A list of parts is different in one way: its loop goes from place to place. It finds what is there when its turn comes, and ends early if the list gets shorter.

**A list keeps its memory** when it is cleared.

### Lists of parts

The word in the type decides, and it is the same everywhere: a part belongs to the list, and an object lives in the level.

| | `list of Coin`, a part | `list of Dog`, an object |
| --- | --- | --- |
| Put into two lists | Two coins. Changing one leaves the other alone | One dog. Whoever changes it, both lists show it |
| `clear()`, or the owner is destroyed | The coins are gone | The dogs stay |
| `destroy dog` | | The dog is gone from every list |

```juke
part Offer {
    what = 0
    price = 3
    buyer: Shop?

    function cost(some: number) { return price * some }
}
object Shop {
    offers: list of Offer

    on update {
        offers.add(Offer(what: 7, buyer: self))
        let first = offers[0]           // a name for this place in the list, and not a copy
        first.price += 1
        for each offer in offers {
            if offer.cost(10) > 90 { offer.price = 9 }
        }
        offers[0] = offers[offers.count - 1]    // this one copies
    }
}
```

A part in a list is plain data: numbers, vectors, `bool`, and links such as `Shop?`, at least one of them. It can have functions, but no tuning, tasks, lists, parts or library types of its own. No link can lead to it, and it cannot be compared as a whole.

**A borrowed part:** `let coin = coins[1]` is a name for that place in the list. So is `coin` in `for each coin in coins`.

| What happens to the list | What `coin` means after that |
| --- | --- |
| It gets longer | The same coin, although the list may have moved in memory |
| It gets shorter, and the place is still in it | The same coin |
| It gets shorter or is cleared, and the place is gone | Nothing. The next use is an error, so the step ends and changes nothing |
| `coins[1] = Coin(worth: 5)` | The new coin |
| It is cleared and filled again | Whatever is in that place now. The old coin never comes back |
| The function ends, or there is a `wait` | The name is gone. The compiler refuses it after a wait |

`coin.worth = 5` changes the coin in the list. `coin = Coin()` is refused: write `coins[1] = Coin()`. A function cannot give a borrowed part back.

## 14. The library

Six types that every game needs. `add`, `hold`, `run` and the like are functions of the type that they stand under.

### Body

Something with a place in the level. An object has one at most.

| | |
| --- | --- |
| `Body(radius: 0.5m, gravity: 20m/s^2)` | Both can be left out, and are zero then |
| `place`, `velocity`, `gravity`, `radius` | Can be read and changed |
| `on_ground` | Comes from the world outside, and can only be read. It begins as `true` |
| `run(velocity)` | Sets `velocity.x` and `velocity.z`, and leaves falling and jumping alone |
| `wait body.slide(way, time)` | Moves it by `way` in this time, on top of its velocity. It begins fast and ends slowly. Only a task of the same object can do this |

Juke moves a body as soon as code has set its velocity or its gravity, or when it slides. Before that, it stays where it is put. `gravity` pulls down, along `y`. On the ground, falling begins anew in every tick, so it gets no faster. The place is worked out with the average of the speeds at the beginning and at the end of a tick, so the number of ticks in a second does not change how high a jump goes. There is no floor and there are no walls: the world outside puts a body back where it can be. The radius goes from the middle to the edge, and is also what the world outside gets for drawing, so that what is seen to touch does touch. If its velocity or its gravity is not a number, both become zero, and a message says so.

### Input

What the player does with this object. An object has one at most.

| | |
| --- | --- |
| `input.direction` | A `Direction` along `x` and `z` |
| `input.jump.pressed`, `input.dash.pressed` | `true` in one tick for each press |

### Stopwatch and Countdown

| | |
| --- | --- |
| `clock: Stopwatch` | |
| `clock.restart()` | Begins to count from now |
| `clock.within(0.1s)` | Whether that was no longer ago than this. `false` if it was never started |
| `clock.clear()` | As if it was never started |
| `pause: Countdown` | |
| `pause.start(0.5s)` | Begins to count down. A time is rounded up to whole ticks |
| `pause.finished()` | Whether it is over. `true` if it was never started |

### Boost and Flag

Effects from several sides that do not get into each other's way.

| | |
| --- | --- |
| `speed: Boost` | |
| `speed.add("potion", 2, 5s)` | Counts for this time |
| `speed.hold("mud", 0.5)` | Counts for as long as this task runs |
| `speed.amount()` | All effects multiplied, or 1 without any |
| `stunned: Flag` | |
| `stunned.hold()` | Is on for as long as this task runs |
| `stunned.is_on()` | Whether anybody holds it |

Of effects with the same name only the strongest counts, for as long as it lasts. Half and double are equally strong. A short or weak effect never cuts off a long or strong one. The name has to be written right there, as a text. `hold` only works in a task.

```juke
object Runner {
    body: Body(radius: 0.4m)
    input: Input
    pace: Boost
    tired: Flag
    last_step: Stopwatch
    pause: Countdown

    on update {
        if input.dash.pressed and pause.finished() {
            pause.start(1s)
            start sprint()
        }
        if input.jump.pressed { last_step.restart() }
        if last_step.within(0.2s) and not tired.is_on() { body.velocity.y = 4m/s }
        body.run(input.direction * 5m/s * pace.amount())
    }
    task sprint() {
        pace.hold("sprint", 2)
        wait 0.5s
        tired.hold()
        pace.add("tired", 0.5, 2s)
        wait 2s
    }
}
```

## 15. Errors and limits

**An error ends the step that it happens in, and that step has changed nothing:** no field, no task, no effect, nobody made or destroyed, and no cue. If it was a task, the task ends, and with it what it held. Everyone else has their turns as always.

A message says who, where and why, as in "Wolf.update stopped at line 12: This duration is too long". An error that keeps happening is one message, until it has stayed away for a second or an edit goes in.

| What goes wrong while the game runs | |
| --- | --- |
| An item that is not in the list, or a place that is not a whole number from 0 on | |
| A list that is to have a negative length, a broken one, or more than 16,777,216 items | |
| A time that is not a number, or 1,000,000 seconds and more | In `wait`, `start`, `add` and `slide` |
| More than 64 calls inside of each other | Only of functions that call themselves, directly or over others. No other calls can go on for ever |
| A step with more than 1,000,000 turns, or a tick with more than 4,000,000 | See below |
| A step that changes fields of objects about 11 million times | The old values have to be kept until it is over, and there are 256 MB for them. What it changes in lists does not count |
| Too many tasks or objects | 1024 and 65,536, unless the world outside asks for other numbers |
| A task that needs more than four others | |

**Code that never ends** is stopped, so neither the game nor the editor can freeze. Turns are counted and not timed, so a step stops at the same point on every machine.

| What counts | Turns |
| --- | --- |
| Every turn of a loop, and every call of a function that calls itself, directly or over others | 1 |
| `has`, `remove`, `dogs.count` for a list of objects, and the copy that a loop makes of a list that it can change | 1 for every 8 items in the list |
| `resize` | 1 for every 8 items that the list is to have |
| `add` and `hold` of a Boost or a Flag, and `amount` | 1 for each effect on it that is not over |

A loop over `all(Dog)` also passes those who have left in this tick, and those who were made after it began. Each of them is a turn.

**Only what the game can see counts.** How much room a list has in memory, who is gone from it, and effects that are over never decide where a step stops.

Everything else is found before the game runs. The compiler names the line and says what to do.

## 16. Live edits and tuning

New code can replace the old one between two ticks. It is checked first, and goes in as a whole or not at all, all files together.

| In the new code | What happens |
| --- | --- |
| Other code | Everything that begins from now on uses it. Tasks that are running finish with the code that they began with |
| Only other comments, spaces or blank lines | It is the same program. Everything goes on, running tasks too, and messages name the lines as they are now |
| Something [is in another file now](#who-is-who), or a file or a library has another name | The same, if the order has stayed. Messages name the files as they are now |
| A part of a library that the game [does not reach](#17-the-same-on-every-machine) is new, gone, or has something else in it | The same |
| Something else is [private](#public-and-private) | The same, if every name still means who it did. If another file uses what is private now, the edit does not compile. If one file hides a name and another one shows it, the name can mean [somebody else](#who-is-who) from then on, and that is other code |
| Another name that a file [gives](#two-files-one-name) to a part or an object | The same. But the world outside goes by the names that the main file gives to objects, so another one there is refused as long as one of them is in the level |
| An object under a name that the world outside knew for another one | Refused |
| Another tuning value | Counts at once, for everyone without a value of their own |
| A new field or part | Everyone in the level gets it, with its first value |
| Another first value of a field, or another radius or gravity in `Body(...)` | Only counts for those who are made from now on |
| A field that is gone | It goes, if no running task uses it |
| Another type for a field, also one with the same name in another file | Refused |
| Tuning becomes a field, or the other way round | Refused |
| A new kind of object | Works at once |
| A kind that is gone | Refused, as long as one of them is in the level |
| Another order of the objects | Counts from the next tick on |

If only a running task is in the way, the message says so, and the same edit goes in once that task has ended. A field with another name is a new field: it does not keep its value.

### Who is who

An object or a part is the same one as before if it has the same name in the same file, whatever is written in it now. With another name there, it is somebody else.

It can also move to another file, or its file can get another name. Then only its own name is left to go by, and that has to be certain: one had this name before, one has it now, and everything in it is as it was. Spaces and comments do not count. Neither does what another file calls somebody, or whether something is private. If something else has changed in it, the edit is refused. Save the move by itself first, and the change after that.

The name of a file includes its folder. So if the folder of a library gets another name, everybody in there moves at once, and for each of them it has to be certain. The names of all files count for that, also those of parts that the game [does not reach](#17-the-same-on-every-machine). But nobody has to know who such a part itself is. Nothing in the world belongs to it, so it can move and change at the same time.

**This is another question than whether a recording still fits.** A recording goes by what a game does. A part that the game does not reach does nothing, so it is not in the number of the program. Who is who goes by names, and somebody can be mixed up with a part that does nothing as well. So such a part can be the reason why a folder cannot get another name while the game runs, and still no recording ever depends on it.

It can be taken out as well, and come back to the same file later. If nobody else has had its name since the game began, it is the same one. Otherwise everything in it has to be as it was, because another one could be in its place.

The world outside can also hand over the whole game as one text without the name of a file. If another such text comes right after it, whoever is still in there is the same one. Otherwise, nobody can say where somebody in there comes from. It does not help if everything is as it was, because another one can look the same. So the own name has to do, and only if nobody else has had it since the game began. Whoever was in a file before is still known by that.

In all other cases, the old one counts as gone, and the one in the new code as somebody else. **Nobody is ever taken for somebody else because of a name.** So the edit is refused if a field would change over to somebody else of the same name, or if the world outside would find another object under a name that it knows.

**Such a name belongs to whoever had it first,** until the game starts again. It goes with them if they move, and stays theirs if they get another name or are taken out, also if nobody of that kind is in the level. The world outside can keep a name and come back to it later.

## 17. The same on every machine

The same code, inputs and edits give the same game, to the last bit: on Linux, macOS and Windows, on x86-64 and Arm processors, and however the code was compiled. So a recorded game can be replayed.

The compiler does not reorder or merge calculations with numbers. Where something is kept in memory decides nothing.

When Juke loads or edits a game, works out the length of a tick, or runs one, it rounds to the nearest value, with ties to even. It keeps subnormal numbers and masks floating-point traps. It restores the host thread's settings and exception flags on return, including after a refused input or a gameplay error. If the system cannot set up the calculation, the game cannot start or the tick is refused. If it cannot restore the settings after a tick, the host gets a fault message. A completed tick still counts.

A world has a **hash**. Two worlds with the same hash go on in the same way, given the same inputs and edits, whatever they have been through before. It covers every field, which tuning is an object's own, what every waiting task needs and remembers, which code runs, who touches whom, and the limits. It leaves out names and places in memory.

For the code, there is a **number** in it that every program has. The same program has the same number on every machine, with every compiler, and with every version of Juke that keeps its meaning. Everything that says something makes a difference to it: names, values and order. Comments, spaces, blank lines, and the line and the file in which something stands do not, and neither does a name that a file [gives to somebody else](#two-files-one-name), unless the main file gives it to an object. Whether something is [private](#public-and-private) does not either. But whom a name means does: if the same text means somebody else because of that, it is another program. [identity.md](../compiler/identity.md) says exactly what counts, and how the number is made.

**From a library, only that counts which the game reaches.** In the files of the game itself, everything does. So does every object of a library, because the world outside can make one at any time. And so does every part that is named anywhere in something that counts: as a type, in a list, in the code of a function, or for all of them. Whoever counts does so with everything in there, also with a function that nobody calls. Other parts make no difference, whatever is in them and whatever they are called. Only [who is who](#who-is-who) in a live edit goes by their names too. A line with `use` is no part, so it still brings in what is in that file, and [can change the order](#files-that-only-others-name), wherever it stands.

**So a file of a game can become a library and the number stays,** if `use library` stands where its `use` was. There is one exception: in the file, parts that nobody names have counted, and in the library they do not. Then the game has another number from there on, and its old recordings do not fit.

## 18. The world outside

Juke runs inside of a host, such as an engine. The host hands over the text of all files, makes the first object, and lets the game run tick by tick. [juke.h](../c_api/include/juke.h) has everything that it can do.

| | For whom | If the step fails |
| --- | --- | --- |
| `cue("coin")` | The player: a sound, some sparks, or whatever the host makes of it | It has not happened |
| Objects that are made or destroyed, and where everyone is | The player | It has not happened |
| `say("...")`, errors, and why a task ended | Whoever makes the game | They stay, because they help to find the mistake. What was said is marked as undone |

The host hears of a step only when it is over. Juke never calls the host.

A message names the line, and the file if the game has several: `Wolf.update stopped at line 9 of enemies/wolf.jk`.

The files of a [library](#libraries) are handed over like all others, as `libraries/weather/main.jk` and `libraries/weather/clouds.jk`. Where a host keeps them is its own business, so several games can share them. Besides the main file, which comes first, it does not matter in which order the files are handed over. If the main file is itself in a library, it is called `libraries/weather/main.jk` as well, and the host looks for the others from the folder around `libraries`. It gets there by taking two names off the path. With `..` behind them, it would get to somewhere else if the library is a link. If there is a `..` in the path already, [the last library that it names](#libraries) is the one.

From outside, an object has the name that [the main file](#two-files-one-name) has for it, and a value is named as in the code of its object: `health.left`, `body.place.x`. In a list of parts, every field has an array of its own: `offers.price`. It does not matter whether something is [private](#public-and-private). That is between files, and from outside, everything can be read, changed, tuned and made as if the word were not there.

## 19. Grammar

`LINE` is the end of a line. `SEP` is a comma, one or more ends of a line, or both. The words `use`, `library`, `with`, `as`, `private`, `on`, `each`, `to`, `at`, `list` and `of` only mean something in these places, and can be names elsewhere. `private` and what it stands in front of are in the same line. After a dot or `use`, every word is only a name, as in `pause.start(1s)`. After `use`, `library` is one as well, unless another name than `with` comes behind it in the same line.

```
file       = { use | [ "private" ] ( object | part ) } .
use        = "use" ( "library" name | name { "/" name } ) [ "with" other { "," other } ] LINE .
other      = name "as" name .
object     = "object" name "{" { member } "}" .
part       = "part" name "{" { member } "}" .
member     = tuning | event | [ "private" ] ( field | task | function ) .
tuning     = "tuning" "{" { [ "private" ] name "=" expression LINE } "}" .
field      = name ":" type [ values ] [ "=" expression ] LINE
           | name "=" expression LINE .
type       = [ "list" "of" ] name [ "?" ] .
values     = "(" [ name ":" expression { SEP name ":" expression } ] ")" .
event      = "on" name [ parameters ] block .
task       = "task" name [ parameters ] block .
function   = "function" name [ parameters ] block .
parameters = "(" [ name ":" type { SEP name ":" type } ] ")" .

block      = "{" { statement LINE } "}" .
statement  = "let" name "=" expression
           | expression ( "=" | "+=" | "-=" | "*=" | "/=" ) expression
           | if
           | "while" expression block
           | "for" "each" name "in" ( expression "to" expression | expression ) block
           | "break" | "continue"
           | "return" [ expression ]
           | "wait" expression
           | "start" expression | "stop" expression
           | "needs" expression
           | "destroy" expression
           | expression .
if         = "if" expression block [ "else" ( if | block ) ] .

expression = both { "or" both } .
both       = test { "and" test } .
test       = "not" test | sum [ ( "==" | "!=" | "<" | ">" | "<=" | ">=" ) sum ] .
sum        = product { ( "+" | "-" ) product } .
product    = sign { ( "*" | "/" ) sign } .
sign       = "-" sign | value { "." name | "[" expression "]" | arguments } .
arguments  = "(" [ expression { SEP expression } ] ")" .
value      = number | text | name | name values | make | "(" expression ")" .
make       = "make" name [ values ] [ "at" expression ] .

number     = digit { digit } [ "." digit { digit } ] [ "m/s^2" | "m/s" | "ms" | "s" | "m" ] .
text       = '"' { any character but '"' and the end of the line } '"' .
name       = letter { letter | digit } .        a letter is a to z, A to Z or _
```

The last thing in a block needs no `LINE` before `}`. Code can be nested 100 deep, and at most 101 things can stand in a row with `+` and `-`, with `*` and `/`, with `and` or with `or` between them. Functions that call each other, with their blocks and brackets on the way, can go 500 deep. The same limits hold on every machine. The whole name of a field, such as `health.left`, has 80 characters at most.

## 20. What is not in the language

So that nobody looks for it here: a word for what is public, fields that others can read and not change, versions of a library, a library inside of another one, a line that hands on what is in another file, calling C from Juke, a list or a part of a list as a parameter, lists that start with something in them, words for memory layout, threads, `raw` files with pointers, and text that is put together. [roadmap.md](roadmap.md) says which of these are planned.
