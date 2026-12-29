#!/bin/bash
# Usage: ./regenerate.sh <game_scarlett_master.exe> <output folder>
# Rebuilds the engine map files from your own copy of the exe. Works with one exact version only.
set -euo pipefail
expected_exe=e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993
if [ $# -ne 2 ]; then echo "usage: $0 <game_scarlett_master.exe> <output folder>" >&2; exit 2; fi
here=$(cd "$(dirname "$0")" && pwd)
[ -f "$1" ] || { echo "no such file: $1" >&2; exit 2; }
exe=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
for tool in node clang++ objdump shasum; do command -v "$tool" >/dev/null || { echo "missing tool: $tool" >&2; exit 2; }; done
actual=$(shasum -a 256 "$exe" | cut -d' ' -f1)
if [ "$actual" != "$expected_exe" ]; then
  echo "This is a different version of the exe. Nothing was written." >&2
  echo "  expected $expected_exe" >&2; echo "  got      $actual" >&2; exit 1
fi
mkdir -p "$2"; OUT=$(cd "$2" && pwd); NAMES=$here/names; export OUT NAMES LC_ALL=C
work=$(mktemp -d "${TMPDIR:-/tmp}/engine-map.XXXXXX"); cd "$work"; ln -s "$exe" g.exe
pids=()
for source in structs links enums component-lookups pools hidden-strings hidden-strings-scored; do clang++ -O2 -std=c++17 -w "$here/src/$source.cpp" -o "$source" & pids+=($!); done
for pid in "${pids[@]}"; do wait "$pid"; done
node "$here/src/check-names.js"
./structs; ./links >/dev/null; ./enums
node "$here/src/registry.js"
./hidden-strings > hidden.tsv; ./hidden-strings-scored > hidden3.tsv
node "$here/src/labels.js" > /dev/null
node "$here/src/engine-map.js" >/dev/null
node "$here/src/headers.js"
./component-lookups >/dev/null; ./pools
node "$here/src/object-model.js"
cp skeleton.tsv "$OUT/engine-systems-raw.tsv"
cp pools.tsv "$OUT/pools.tsv"
cp labels.tsv "$OUT/engine-labels.tsv"
cat "$NAMES/graphics-function-names.tsv" names-sys.tsv names-components.tsv > "$OUT/function-names.tsv"
cd "$OUT"
if [ "${WRITE_CHECKSUMS:-}" = 1 ]; then shasum -a 256 ENGINE-MAP.md engine-labels.tsv engine-systems-raw.tsv function-names.tsv game-enums.h game-structs.h OBJECT-MODEL.md pools.tsv > "$here/expected.sha256"; fi
shasum -a 256 -c "$here/expected.sha256"
echo "Done. All files match."
