#!/bin/sh
# What came before Juke still does what it did. Three hosts of the old runtime have to agree: the browser version, and the
# Rust runtime driven from plain C. And programs with the names from when Juke was called Volley have to work with Juke.
# It needs a C compiler and Node.js.
set -e
cd "$(dirname "$0")"
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
libraries="${CARGO_TARGET_DIR:-$(cd .. && pwd)/target}/release"
cargo build -p volley_runtime -p juke_c --release
c() { cc -std=c11 -Wall -Wextra -Wno-unused-result -O1 "c_host/$1.c" "$libraries/$2.a" -lm -lpthread -ldl -o "$work/$3"; }
node browser/test.js
c replay libvolley_runtime replay
c misuse libvolley_runtime misuse
"$work/misuse" browser/player.vol
node browser/record.js 12000 "$work"
"$work/replay" < "$work/script.txt" > "$work/got.txt"
cmp "$work/expected.txt" "$work/got.txt"
echo "The C host and the browser version agree on $(wc -l < "$work/got.txt") lines of output."

c misuse libjuke_c misuse-juke
c names libjuke_c names
"$work/misuse-juke" ../examples/player.jk 7
"$work/names" ../examples/gems/gems.jk
