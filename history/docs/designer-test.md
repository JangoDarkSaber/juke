# Designer test: the jump lab

> **Archived.** This plan was never carried out. Begin every command with `cd history`.
>
> This short test covers Volley on its own. To compare it with Rust and Lua, use [the trial](../trial/README.md) instead.

**Question:** can a game designer change how a character feels, in a running game, without a programmer?

This session cannot tell you whether designers *prefer* Volley, because they have nothing to compare it with. For that, run the same tasks again on a Rust version whose numbers live in a settings file that reloads (build A in Draft 2.1), and swap the order for half the people.

## Before they arrive

- Find 3 to 5 working game designers who have not seen Volley. Aim for at least one who never writes code.
- Run `cargo run -p volley_jump_lab -- --log` once, so the slow first build is done. Restore the original `game/player.vol`, delete any old `game/session-log-vol.csv`, then start it again.
- Put the game and the text editor side by side, with `game/player.vol` open.
- Allow 30 minutes each. Ask before you record the screen.

## What to say

> "This is an early prototype, and we're testing it, not you. The file on the right is the code these characters are running. Please think out loud. I'll stay quiet unless you're completely stuck."

Say nothing about syntax, saving or Bo.

## Tasks

Start a timer when you finish reading each one out. "Help" means anything you say that moves them forward.

| # | Read this out | What it tests | Done when | Move on after |
| --- | --- | --- | --- | --- |
| 1 | "Make Ada reach the star." | The main question | Ada touches the star | 5 min |
| 2 | "Bo didn't change. Why do you think that is?" | Whether overrides make sense | They say he has his own value | 2 min |
| 3 | "Make her fall faster, but still reach the star." | Tuning two numbers together | Both are true | 5 min |
| 4 | "Change the jump speed to 9s and save. What is it telling you? Get it working again." | Error messages | They explain it in their own words, then fix it | 3 min |
| 5 | "Make the dash go twice as far." | Finding the right place in the code | The dash is clearly longer | 5 min |
| 6 | "Make it so she can only dash while standing on the ground." | Changing behavior, not just a number | A dash in mid-air does nothing | 8 min |

For task 6, one answer is to add `&& body.on_ground` to the line that checks `input.dash.pressed`. Do not show them.

## Write down

| | Task 1 | Task 2 | Task 3 | Task 4 | Task 5 | Task 6 |
| --- | --- | --- | --- | --- | --- | --- |
| Done? | | | | | | |
| Minutes | | | | | | |
| Times you helped | | | | | | |
| Exact words when confused | | | | | | |

`game/session-log-vol.csv` records every save: whether it went in, how long it took, and the message they saw.

## Ask at the end

1. What was the most confusing moment?
2. What do `mps` and `mps2` mean to you?
3. How do you change numbers like these today, and how does this compare?
4. Would you use this in your next project? What would have to be true first?

## Decide before the first session

- **Pass:** at least 4 of 5 people (or all 3 of 3) finish task 1 with no help, and every accepted save goes live in under a second.
- **Readable enough to build on:** at least half finish task 6 with no help.
- **If task 1 fails,** fix what confused people and test with new designers before adding anything to the language.

These cutoffs are a starting point. Change them now if you disagree, but not after you have seen results.
