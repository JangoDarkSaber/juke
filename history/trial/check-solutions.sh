#!/bin/sh
# Proves that every task can be done in every version, that the unchanged game does not pass by accident,
# and that the planted mistakes really break it. Run it from a clean checkout: it edits the game files and puts them back.
set -e
cd "$(dirname "$0")/.."
if [ -n "$(git status --porcelain -- game rust_host/src)" ]; then echo "Commit or restore your changes to game/ and rust_host/src first."; exit 2; fi
trap 'git restore game rust_host/src' EXIT
run() { cargo trial "$@" > /dev/null 2>&1; }
bad=0
say() { echo "$1"; case "$1" in WRONG*) bad=1 ;; esac; }
for version in volley rust lua; do
    for task in 1 2 3 4 5 6; do
        if run "$version" "$task"; then say "WRONG $version $task passes without any change"; fi
        patch -s -p1 < "trial/solutions/$version-$task.patch"
        if run "$version" "$task"; then say "ok    $version $task"; else say "WRONG $version $task fails with the solution"; fi
        # Volley and Lua must also take the solution in while the original game is running
        if [ "$version" != rust ]; then
            if run "$version" "$task" --live; then say "ok    $version $task live"; else say "WRONG $version $task fails when saved into a running game"; fi
        fi
        git restore game rust_host/src
    done
    if run "$version" 7; then say "ok    $version 7"; else say "WRONG $version 7 fails without the planted mistake"; fi
    patch -s -p1 < "trial/planted/$version.patch"
    if run "$version" 7; then say "WRONG $version 7 passes with the planted mistake"; fi
    git restore game rust_host/src
done
exit $bad
