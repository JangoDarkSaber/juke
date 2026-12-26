#!/bin/sh
# Checks that three hosts agree: the browser version, and the Rust runtime driven from plain C.
# Then the same for Juke, compiled to native code: a whole game played from plain C has to go as examples/gems/recorded.txt says,
# and programs with the names from when it was called Volley have to work with it.
set -e
cd "$(dirname "$0")"
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
cargo build -p volley_runtime --release
node history/browser/test.js
for name in replay misuse; do
    cc -std=c11 -Wall -Wextra -Wno-unused-result -O1 "history/c_host/$name.c" "${CARGO_TARGET_DIR:-target}/release/libvolley_runtime.a" -lm -lpthread -ldl -o "$work/$name"
done
"$work/misuse" history/browser/player.vol
node history/browser/record.js 12000 "$work"
"$work/replay" < "$work/script.txt" > "$work/got.txt"
cmp "$work/expected.txt" "$work/got.txt"
echo "The C host and the browser version agree on $(wc -l < "$work/got.txt") lines of output."

cargo build -p juke_c --release
for name in history/c_host/misuse history/c_host/names examples/gems/gems; do
    cc -std=c11 -Wall -Wextra -Wno-unused-result -O1 "$name.c" "${CARGO_TARGET_DIR:-target}/release/libjuke_c.a" -lm -lpthread -ldl -o "$work/$(basename "$name")-native"
done
"$work/misuse-native" examples/player.jk 7
"$work/names-native" examples/gems/gems.jk
"$work/gems-native" examples/gems/gems.jk > "$work/gems.txt"
sed '1,/^lazy$/d' examples/gems/recorded.txt | cmp - "$work/gems.txt"
echo "The C host plays the whole game as it was recorded."
