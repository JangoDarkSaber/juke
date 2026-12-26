# What Juke promises about time

> **Archived.** What this page promises still holds, and stands in [the specification](../../docs/specification.md#11-tasks) now. It was written for the runtime in this folder, and the first point under "Not yet" is about that one.

These rules come before any syntax. A change to the language has to keep them, and `runtime/src/vm/tests.rs` checks the ones about tasks.

**1. A task's owner decides how long it can last.** The owner is the object it was started on: `guard.replace("attack", ...)` belongs to `guard`. When the owner is gone, so are its tasks.

**2. Any other tie has to be written down.** Handing someone to a task ties it to nothing. A door that is opening for a player still closes after that player leaves. A task that cannot go on without someone says so: `needs(player)`.

**3. Effects that overlap are independent.** Two guards can stun the same player, and the end of one stun does not end the other. Of effects with the same name only the strongest counts, for as long as it lasts. A short slow does not cut a long one off.

**4. A task always leaves the same way.** Whether it finishes, is stopped, loses its owner or someone it needs, hits an error, or is running when an edit goes in: what it holds lasts as long as it runs. The game asks whether the task is still running, so there is no cleanup to write or to forget.

**5. Gameplay code says what should happen.** If the runtime can keep track of something, the programmer should not have to.

**6. Easy to read comes first.** Something new has to be a library before it becomes syntax, and what makes code harder to read needs a better reason than saving a line.

Because the runtime acts without being asked, it also says what it did. Every task that something else ended early is written down with the reason, as in "attack on Guard stopped: Ada is gone".

## How each ending works

| What happens to the task | What it holds | What is written down |
| --- | --- | --- |
| It reaches its last line, or a `return` | Ends | Nothing |
| It is stopped by name | Ends | "it was told to" |
| It is started again, or another takes its name | Goes on until the new one has had its first turn, then ends. A stun that is renewed has no gap | "it was started again", or what took its place |
| It stops itself | Ends, and no further line runs | Nothing. The line that did it says enough |
| It replaces itself | As when another takes its name, and no further line of the old one runs | Nothing |
| Its owner is destroyed | Ends | Who is gone |
| Someone it `needs` is destroyed | Ends | Who is gone |
| Someone is gone already when it says `needs` | Ends on that line | "what it needs is gone" |
| An error | Ends | The line and the message, and the same as a message in the game |
| An edit goes in | Goes on, with the code it started with. The next one uses the new code | Nothing |

An error that keeps happening is one message, until it has stayed away for a second or an edit goes in.

## Not yet

- **A step that fails halfway keeps what it already changed.** If a task takes a gem from one player and fails before giving it to the other, the gem is lost. The native compiler in `native/` puts it back.
- **`needs` only takes someone, and not a condition.** "As long as I am not stunned" needs syntax.
- **Only held effects end by themselves.** A plain `bool` that a task switches on stays on if the task does not get to the line that switches it off. Use a `Flag`.
