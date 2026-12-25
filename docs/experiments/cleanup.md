# Can a library tidy up and cancel by itself?

An experiment, not meant to be merged. No syntax was added. The calls below exist only on this branch.

**Yes, for almost everything the game and the reading test need, and for switching effects off it is safer than cleanup code. The risk is in stopping by itself: a function that is stopped early can leave work half done.**

## What was tried

| | Call | What it does |
| --- | --- | --- |
| A flag | `guard.eyes_glow.hold()` | On while the function that holds it is still running |
| A start that knows what it needs | `guard_handle.start("attack", attack(guard_handle, player_handle))` | Stops as soon as anything handed to it is gone. Nothing to check |
| Cleanup code | `on_stop(wake(player_handle))` | Runs another function when this one ends |

A flag is never switched off. `is_on()` asks whether a function that holds it is still running, so there is no step that could be missed.

## What happened

A guard stuns a player for one second. The effect was written in three ways, and ended in every way there is.

| How it ends | Switched off by hand | Cleanup code | Flag |
| --- | --- | --- | --- |
| It finishes | Right | Right | Right |
| It is told to stop | Stays on forever | Right | Right |
| Something else takes its place | Stays on forever | Right | Right |
| The guard is destroyed | Stays on forever | Right | Right |
| An error ends it | Stays on forever | Right | Right |
| Two guards stun the same player, and one stops | Switched off too early | Switched off too early | Right |

In 5 million random events, the flag was right in all 10 million checks. Those events include starts, stops, destroyed objects, errors and live edits. 72,612 damaged programs were accepted and run without a crash.

## Is it predictable?

| | Predictable? | Why |
| --- | --- | --- |
| Flag | Yes | One rule: on while its function runs. It is the same after an error or a live edit |
| Stopping when something is gone | Mostly | One rule, but the line that stops the function is not in the function. The runtime writes down each reason, such as "attack on Guard stopped: Ada is gone" |
| Cleanup code | Only with limits | It may not wait and may not start anything. Without those limits it can start itself again, or pause another function. The Lua library had both faults |

**The case to watch:** a door that is handed the player who opened it stops when that player leaves, and stays open. The test `a_door_that_is_given_the_player_stays_open_when_the_player_leaves` shows it. The way out is to hand a function only what it cannot go on without, or to use `replace`, which never stops by itself.

Whether people can predict this when they read the code is a question for readers, not for a test like this one.

## What a library cannot do

After a wait, today's Volley still has to fetch each object again with `.get()`, even though `start` has made sure that it is there. Only the compiler can drop that line. This is a new default, and not new syntax.

## What it costs

| | Volley | Lua |
| --- | --- | --- |
| Flag | Part of 140 lines | 14 lines |
| Stopping when something is gone | Part of 140 lines | Was there already |
| Cleanup code | Part of 140 lines | Was there already |

The idea is not special to Volley. Lua gets the same flag for less code.

## If this goes further

1. Add the flag and `start`. Leave out cleanup code until something needs it. A sound at the end of an effect would.
2. Show the reasons in the game, next to the other messages.
3. Ask readers what the guard does when the player leaves, before it becomes a default.

The tests are in `runtime/src/cleanup_tests.rs`. For more random events: `EVENTS=5000000 cargo test --release -p volley_runtime random_games -- --nocapture`.
