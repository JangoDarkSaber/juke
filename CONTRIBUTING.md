# How changes are made

## Branches and pull requests

- **Every branch starts from the latest `main`:**

  ```
  git fetch origin
  git switch -c my-change origin/main
  ```

- **Every pull request goes into `main`,** and does one thing that can be reviewed by itself. What belongs together but can stand alone comes one after the other: the next one starts when the last one is merged.
- **No stacks.** A pull request that builds on another one needs a compelling technical reason, and says it. It still points at `main`. GitHub closes a pull request when the branch that it points at is deleted, and what is merged into another branch does not reach `main`.
- **A pull request begins as a draft.** Merging is up to the owner, with "Create a merge commit". Branches are not deleted without asking.

## Before a review

```
cargo fmt --all
cargo test --workspace
./check.sh                              # Juke from plain C
./history/check.sh                      # what came before Juke. Needs Node.js
./history/trial/check-solutions.sh      # the trial tasks. Needs a clean checkout
```

GitHub runs the first two on Linux, macOS and Windows, and the scripts on Linux.

## What a change has to keep

- **The specification is what counts.** A change to the language changes [docs/specification.md](docs/specification.md) in the same pull request. `tests/documents.rs` compiles every example in the documents and follows every link.
- **The seven rules** at its beginning.
- **The recorded games.** `tests/replay-ids-1.txt` and `examples/gems/recorded-ids-1.txt` only change if the game is meant to change. `RECORD=1 cargo test --test replay` and `--test gems` record them again. `replay.txt` and `recorded.txt` are the same games from before programs had their numbers of today, and never change.
- **The number of every program.** [compiler/identity.md](compiler/identity.md) says how it is made. The programs in `tests/identity.txt` keep theirs for ever.
- **The C interface.** A program that was written for `juke.h`, or for the old names, goes on working.
- **Nothing outside of `history/` needs `history/`.** It may use what is outside of it.

## What a change to the language has to show

Something new has to be a library before it becomes syntax. A new word needs a measurement or a real program that shows the need, and what makes code harder to read needs a better reason than saving a line. [docs/design.md](docs/design.md) has the reasons.

When the compiler and the runtime reach 8,000 lines together, we look at the architecture again.

New performance claims need the same work, the same settings and a check that the results are right. [benchmarks/README.md](benchmarks/README.md) says how.
