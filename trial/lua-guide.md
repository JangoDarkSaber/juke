# Lua on one page

Everything a player does is in `game/player.lua`. Save it and the running game changes. If a save has a mistake, the game says which line and carries on with the last good version. Some mistakes only show when the line runs.

## The parts of the file

| Part | What it is |
| --- | --- |
| `define("Player", { ... })` | Numbers shared by every player. Changing one here changes it for everyone who has no value of their own. |
| `Player:created()` | What each player remembers, with its starting value. Add a line to remember something new. Every player already in the game gets it straight away. |
| `Player:update(input)` | Runs once for each player on every tick. There are 60 ticks a second. |
| Any other function, such as `Player:dash` | Something the player can do. If it was started with `start`, it can wait. |

## Values

Distances are in meters, times in seconds and speeds in meters per second. Lua does not check them.

```lua
function Player:created()
    self.tired = false
    self.energy = 1
end
```

## Doing things

```lua
local limit = 5                           -- a value with a name
self.energy = self.energy - 0.5           -- change what the player remembers

if self.energy <= 0 and not self.tired then   -- and, or, not. ~= means "is not"
    self.tired = true
elseif self.body.on_ground then
    self.tired = false
end
```

## Things that take time

```lua
function Player:rest()
    sleep(3)
    self.tired = false
end

self:start("rest")        -- starting it again starts it over
self:stop("rest")
self:loop("rest")         -- again and again
```

It stops by itself if the player is gone. `on_stop(function() ... end)` runs when it ends, however it ends.

## What you can use

| From | You get |
| --- | --- |
| `input` | `move`, `jump.pressed`, `dash.pressed`. `pressed` is true for the one tick when the button goes down |
| `self.body` | `on_ground`, `velocity`, `gravity`, and `run(speed)`, `slide(distance, seconds)`, `move(distance)`, `move_to(place, seconds)` |
| `Stopwatch()` | `restart()`, `clear()`, `within(seconds)` |
| `Countdown()` | `start(seconds)`, `finished()` |
| `Boost()` | `add(name, amount, seconds)`, and `amount()` to multiply by |
| `vec(x, y, z)` | A direction or distance. `y` is up. `is_zero()`, `direction()` |
| `exists(other)` | Whether another object is still in the game |
| `log(...)` | Writes a message |

Put `()` after anything that is a function. `if clock.finished then` is always true, and Lua does not warn you.
