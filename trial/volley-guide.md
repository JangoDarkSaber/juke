# Volley on one page

Everything a player does is in `game/player.vol`. Save it and the running game changes. If a save has a mistake, the game says which line and carries on with the last good version.

## The parts of the file

| Part | What it is |
| --- | --- |
| `@tuning struct Tuning` | Numbers shared by every player. Changing one here changes it for everyone who has no value of their own. |
| `struct Player` | What each player remembers. Add a line to remember something new. Every player already in the game gets it straight away. |
| `@on(Update) fn` | Runs once for each player on every tick. There are 60 ticks a second. |
| `async fn` | Something that takes time, such as a dash. It can wait. |

## Values

| Kind | Examples |
| --- | --- |
| Number | `1.0`, `0.5` |
| Yes or no | `true`, `false` |
| Time | `2s`, `150ms` |
| Distance, speed, acceleration | `3m`, `7.5mps`, `20mps2` |
| Direction | `Vec3(1.0, 0.0, 0.0)`. Read or set one part with `.x`, `.y` or `.z`. `y` is up. |

Volley checks units. Speed times time gives a distance, and adding a time to a speed is an error.

```text
struct Player {
    tired: bool = false        // a name, a type and a starting value
    energy: f32 = 1.0
    since_meal: Stopwatch      // clocks and boosts start by themselves
}
```

The types are `f32` (number), `bool`, `Seconds`, `Distance`, `Speed`, `Acceleration`, `Vec3`, `Velocity3`, `Displacement3`, `Stopwatch`, `Countdown`, `Boost` and `Flag`.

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

Start one with `replace`, which stops the one already running under that name. It can fail, so check the result. Stop one with `stop`.

```text
if me.replace("rest", rest(me)).is_err() { log.warn("Too much going on") }
me.stop("rest")
```

`return` inside an `async fn` ends it. So does stopping or replacing itself.

A `Flag` or a `Boost` can be held. It lasts until the `async fn` that holds it ends, for whatever reason, so there is nothing to switch off. Two can hold the same one.

```text
async fn stun(me: Handle<Player>) {
    var p = me.get() else { return }
    p.stunned.hold()                      // stunned: Flag
    p.boost.hold("slow", 0.5)             // boost: Boost
    await sleep(2s)
}
```

What you start with `me.replace` ends when `me` is gone. If it cannot go on without someone else either, write `needs(someone)` in it. The terminal says why something ended early.

## What you can use

| From | You get |
| --- | --- |
| `input` | `direction`, `jump.pressed`, `dash.pressed`. `pressed` is true for the one tick when the button goes down |
| `body` | `on_ground`, `velocity`, `gravity`, `run(speed)`, `move(distance)`, and `await body.slide(distance, time)` in an `async fn` |
| `Stopwatch` | `restart()`, `clear()`, `within(time)` |
| `Countdown` | `start(time)`, `finished()` |
| `Boost` | `add(name, amount, time)`, `hold(name, amount)` in an `async fn`, and `amount()` to multiply by. Of those with the same name only the strongest counts |
| `Flag` | `hold()` in an `async fn`, and `is_on()` |
| A direction | `is_zero()`, `normalized()` for a length of 1 |
| Built in | `min`, `max`, `lerp`, `log.warn`, and `needs(someone)` in an `async fn` |
