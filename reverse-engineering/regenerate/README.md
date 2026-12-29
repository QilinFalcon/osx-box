# Regenerate the engine map

Rebuilds the map files from your own legal copy of the game. No game files are included here, and none are downloaded.

    ./regenerate.sh /path/to/game_scarlett_master.exe ./output

Takes about 5 seconds on an M1 Max. Needs `node`, `clang++`, `objdump` and `shasum` (on a Mac: Xcode command line tools, plus Node). Tested with Node 24 on macOS only.

## Supported version
One exact file: `game_scarlett_master.exe`, SHA-256 `e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993`.
The script stops before writing anything if yours differs, because addresses inside the tools belong to this version.

## What it writes
| File | Contents |
|---|---|
| game-structs.h | Data structures: fields, offsets, types, sizes |
| game-enums.h | Enums and their values |
| engine-systems-raw.tsv | Every registered game system and its functions |
| engine-labels.tsv | Decoded hidden strings and the function that uses each |
| function-names.tsv | Function addresses and names, for a disassembler |
| docs/engine/object-model.md | Object IDs, every ped, vehicle and object component |
| pools.tsv | Values the engine looks up in its config by name hash, mostly memory pools |
| docs/engine/engine-map.md | Boot, main loop, systems, threads |

At the end each file is checked against `expected.sha256`. Any difference is reported as a failure.

## What comes from the exe, and what does not
- Read from the exe on every run: offsets, types, sizes, enum values, system registry, hidden strings.
- Stored in `names/`: names cracked from hashes. Each run checks that every name in the field, struct, enum, system and component lists really gives its hash. That does not prove a name is right: a few percent are chance matches.
- Written by hand: the explanations in docs/engine/engine-map.md (in `src/engine-map.js`) and the graphics function names.
- Not regenerated: docs/engine/visibility.md, docs/graphics-interface/map.md and SGA-*.md (manual analysis), docs/engine/frame-graph.md and frames/ (recorded while the game was running).

`cracking/` holds the programs used to find the names, for reference. They are not part of the run and have no single command yet.

After changing a tool or a name on purpose, run with `WRITE_CHECKSUMS=1` to accept the new output, and review the difference first.
