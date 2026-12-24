# Volley on one page

Everything a player does is in `game/player.vol`. Save it and the running game changes. If a save has a mistake, the game says which line and carries on with the last good version.

## The parts of the file

| Part | What it is |
| --- | --- |
| `@tuning struct Tuning` | Numbers shared by every player. Changing one here changes it for everyone who has no value of their own. |
| `struct Player` | What each player remembers. Add a line to remember something new. Every player already in the game gets it straight away. |
| `@on(Update) fn` | Runs once for each player on every tick. There are 60 ticks a second. |
| `async fn` | Something that takes time, such as a dash. It can wait. |
| `@on(Move) fn` | Runs last on every tick, and moves the player. |

## Values

| Kind | Examples |
| --- | --- |
| Number | `1.0`, `0.5` |
| Yes or no | `true`, `false` |
| Time | `2s`, `150ms` |
| Distance, speed, acceleration | `3m`, `7.5mps`, `20mps2` |
| Direction | `Vec3(1.0, 0.0, 0.0)`. Read or set one part with `.x`, `.y` or `.z`. `y` is up. |

Volley checks units. Speed times time gives a distance, and adding a time to a speed is an error.

To remember something, give it a name, a type and a starting value:

```text
struct Player {
    tired: bool = false
    energy: f32 = 1.0
    resting: Seconds = 0s
}
```

The types are `f32` (number), `bool`, `Seconds`, `Distance`, `Speed`, `Acceleration`, `Vec3`, `Velocity3` and `Displacement3`.

## Doing things

```text
let limit = 5mps                          // a value that stays the same
var total = 0m                            // a value that can change
total += 2m                               // also -= *= /=
p.energy = 0.5                            // change what the player remembers

if p.energy <= 0.0 && !p.tired {          // && and, || or, ! not
    p.tired = true
} else if body.on_ground {
    p.tired = false
}
let speed = if p.tired { 1mps } else { 6mps }
```

## Players and time

```text
var p = me.get() else { return }          // reach the player, or stop if they are gone
```

An `async fn` can wait. After any wait, call `me.get()` again, because the player may have changed or gone.

```text
async fn rest(me: Handle<Player>) {
    await sleep(3s)
    var p = me.get() else { return }
    p.tired = false
}
```

Start one with `spawn` or `replace`. `replace` stops the one already running under that name. Both can fail, so check the result:

```text
if me.replace("rest", rest(me)).is_err() { log.warn("Too much going on") }
```

`return` inside an `async fn` ends it. `for await t in tween(0.5s) { ... }` runs once per tick for half a second, with `t` going from 0 to 1.

## What you can use

| From | You get |
| --- | --- |
| `input` | `move.x`, `move.y` (from -1 to 1), `jump.pressed`, `dash.pressed` |
| `body` | `on_ground`, and `move(...)` in the Move function |
| Built in | `min`, `max`, `lerp`, `ease_out_quad`, `ease_in_quad` |

`pressed` is true for the one tick when the button goes down.
