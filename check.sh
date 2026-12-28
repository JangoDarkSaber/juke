#!/bin/sh
# Juke from plain C, without any engine: every wrong call through juke.h has to be refused, and a whole game has to go as
# it was recorded. It needs a C compiler. What came before Juke has a script of its own, history/check.sh.
set -e
cd "$(dirname "$0")"
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
cargo build -p juke_c --release
for file in c_api/tests/misuse examples/gems/gems; do
    cc -std=c11 -Wall -Wextra -Wno-unused-result -O1 "$file.c" "${CARGO_TARGET_DIR:-target}/release/libjuke_c.a" -lm -lpthread -ldl -o "$work/$(basename "$file")"
done
"$work/misuse" examples/player.jk examples/gems/gems.jk
"$work/gems" examples/gems/gems.jk > "$work/gems.txt"
sed '1,/^lazy$/d' examples/gems/recorded-ids-1.txt | cmp - "$work/gems.txt"
echo "A host in C plays the whole game as it was recorded."
