#!/usr/bin/env bash
# Run from any directory. All writable edit stores are unique and disposable.
set -euo pipefail
cd "$(dirname "$0")/.."
export BLOOD_BIN="$HOME/.local/blood-0.0.4/blood"
export PATH="$HOME/.local/bin:$PATH"
uname -sm
scripts/blood --version
scripts/blood --version | grep -q '^blood 0\.0\.4 '
ba --version
mkdir -p target
tests=(src/studio_tests.blood src/tear_pbt_tests.blood src/tear_mbt_tests.blood)
if [[ -f deps/engine/src/metal.blood ]]; then tests+=(deps/engine/src/metal.blood); fi
scripts/blood test "${tests[@]}" \
    --engine native --timeout 900 --show-output
# FakeShell proves the geometry; also exercise the actual host, offscreen.
out="$(mktemp -d "$PWD/target/tear-render.XXXXXX")"
trap 'rm -rf "$out"' EXIT
scripts/blood build baku.main -o "$out/studio"
"$out/studio" testdata/film --home "$out" --farm testdata/film/farm/status.json \
    --frame 142 --since 6 --screenshot "$out/frame.png"
test -s "$out/frame.png"
echo "Native offscreen capture passed"
python3 scripts/test-visibility.py
python3 packages/opencode_client/mock.py scripts/blood test packages/opencode_client/client_tests.blood \
    --engine native --timeout 100 --show-output
