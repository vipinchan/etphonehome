#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
: "${KT_LIB:?set KT_LIB}"
out="${BT_OUT:-$PWD/bluetether/out}"
test -s "$out/check.jar" || bash bluetether/build/kotlin.sh
cd bluetether/mac
cargo test --locked --test interop --no-run
tmp=$(mktemp -d)
trap 'if [[ -n "${pid:-}" ]]; then kill "$pid" 2>/dev/null || :; fi; rm -f "$tmp/port"; rmdir "$tmp"' EXIT
java -cp "$out/check.jar:$out/core.jar:$KT_LIB/kotlin-stdlib.jar:$KT_LIB/coroutines.jar" dev.bluetether.poc.StandinKt "$tmp/port" &
pid=$!
for _ in {1..80}; do if [[ -s "$tmp/port" ]]; then break; fi; sleep .1; done
BT_TEST_PORT="$(cat "$tmp/port")" cargo test --locked --test interop -- --ignored --nocapture
wait "$pid";pid=
