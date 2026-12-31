# Handover, 28 December 2026

Read `goal.md` first, then `explored.md` (closed leads: do not dig them again, and add a row when a dig ends), then this page. `todo-gpu.md` (worktree `binja-air`) and the end of `todo.md` have the details.

## What this is

The owner's own dump of the game (Xbox Series build), run on a 14-inch M6 MacBook Pro (32 GB, macOS 27.3) by our own
host under Wine ARM64 and FEX, with a layer that turns the engine's graphics calls straight into Metal 4. Personal, not
published.

The goal now: **more FPS with the same picture.** Never by lower resolution, detail or settings.

## Where things are

| What | Where |
|---|---|
| Main repository, branch `main` (b7835290) | `~/Downloads/gta6-ports/binja` |
| Newest code, branch `direct-air` (d4857268), not merged | `~/Downloads/gta6-ports/binja-air` |
| Best build so far: tag `good-20261228-lights` | `binja/local/play/host-good-1228-lights` |
| The build the story is played on | `binja/local/play/host-good-1227-keys`, started by `zsh local/story.sh` |
| **Live story saves: never touch** | `binja/local/play/run-test/saves` |
| Test folder (saves complete, Series X mode) | `binja/local/play/swap-test` |

`local` in `binja-air` is a link to `binja/local`. Builds named `host-good-*` are never overwritten.

## Where the FPS stand

Filmed on the same downtown road, average:

| Build | FPS |
|---|---|
| WinMac, unmodified | 19.52 |
| Ours, 27 Dec | 20.54 |
| Ours, `host-good-1228-lights` | **22.74** |

Standing still downtown, Series X mode: 37 to 39 ms of GPU time a frame. 30 FPS needs under 33 ms. The GPU is the limit,
not the processor. A run in Series S mode with a smaller picture and half the traffic held 30 FPS at 30.0 ms; which of
these made the difference was not measured apart.

**Nothing after the checkpoint has given proven FPS.** On `direct-air` since then:

- d11da631, cube lookups given their first direction: 1.4 % less machine code in a sample of 158 programs. Not timed alone.
- afa2529c, constant memory for read-only buffers: the build with it took 2.25 ms in one pass against 1.77. Taken back in
  d4857268.
- 10d549ca and e3942afb: counters and a status file only.

## What is known about the GPU time

- No single culprit: about 40 passes. The largest are the scene (4.9 ms), ray lighting (2.7), upscaler (2.2), sun-shadow
  tiles (1.8) and `+0x1102807` (1.7).
- `CS_ShadowRenderTiledCascades` is about half of the sun-shadow pass (some 0.95 ms a frame). It runs out of registers: 126
  used, 96 bytes spilled, and two thirds of its first-level cache traffic is the stack. `CS_Primary_Shade` and
  `CS_IrradianceCache_Shade` spill too.
- `CS_Primary_SpatialFilter` spends much on integer division by the same divisor.

## Tried and closed on 28 December

- **Whole-frame Metal captures.** One of five starts gave a capture, and Apple's replay tool crashed on MetalFX's network.
  Do not try this again unchanged. The code is parked in `local/parked-whole-frame-capture.patch`.
- **Shaders of xiaohu-launcher.** 15 were built for our layer and ran in the game: wrong tiles in the picture, no FPS gain
  seen, 13 of 21 are larger than ours in machine code. Dropped by the owner. No old-against-new timing was made.

## Open faults

- Two starts of three in Series S mode with Metal's capture layer on ended while the world loaded, both times on
  memory that read as zero (`0x14010823c`, and a jump to 0). Cause unknown; not seen in other runs.
- Rarely the shader build stops one short of the end, with all workers idle.
- A GPU freeze in the depth of field after some minutes of play. The owner has not judged HDR's smoothness again.

## How the owner wants it

- Do exactly what was asked, first. No side quests, no repeated runs of the same test.
- Game starts, camera flights, captures and recordings need the owner's OK once per session. After that, do not ask again
  in that session. An OK from an earlier session does not count.
- Never repeat runs in a blind loop: each one answers a new question. If one fails or teaches nothing, find out why or
  change the approach; if the approach does not work, stop and say so.
- Never start or stop the game while they play.
- Find the cause before changing a shader. One change per timed build, and only on a cool Mac with all shaders built.
- Short answers in plain words; a small table where numbers are compared; say plainly what was not measured.
- Test saves: "Hey Arnold!" (SARC0000), never the autosave 0015.
- Nothing is pushed or published.

## Before any start

- No game already running (`game_scarlett_maste[r]`, `baremeta[l].app`), wired memory under 5 GB, `setopt nobgnice`.
- Close the game with `pkill -TERM -f 'game_scarlett_maste[r]'`; never kill it while the GPU hangs.
- `local/tools/drive/scene.sh` swaps the test saves and puts them back at its end: never run two at once.

## Commands

- Build (in `binja-air`): `CARGO_BUILD_JOBS=8 env -u CARGO_TARGET_DIR zsh launcher/scripts/build.sh <name>`
- Tests: `CARGO_TARGET_DIR=~/Downloads/gta6-ports/binja/target/check cargo test --release --offline -j10 -p graphics-layer -p host --lib`
  with `/opt/homebrew/opt/rustup/bin` first in `PATH`
- The frames of ps5-fgng's passes held against the kept ones (before and after any change to `fgng-ps5/` or
  `encodeFgngBefore`; a few seconds, no game): in `graphics-layer/metal`,
  `CARGO_TARGET_DIR=~/Downloads/gta6-ports/binja/target/check cargo test --offline --features gpu-tests --test gpu_fgng -- --nocapture`
  (what it can be asked for is in the head of `tests/gpu_fgng.rs`). A host built before the evening of 1 January and
  the passes of the tree do not go together (layout 3): such a host says "a pass is not built" and makes its frames
  the old way. What the passes cost: `zsh local/tools/work/fgng/time.sh <name>` (1.72 ms before the rewrite, 1.35 ms
  after its first day; the shares are in `graphics-layer/metal/fgng-ps5/README.md`).
- Any edit in `shader-translator/crates/hayt-shader` converts all shaders again (4 to 5 minutes): collect such edits.

## Night of 29 December: commits to the GPU (nothing committed to git; all in the working tree of `main`)
- Build `local/play/host-night-1229` (the story still starts `host-good-1227-keys`; the checkpoint `host-good-1229-shadows` is untouched).
- In it: lists that may run at one moment are one commit, and a GPU that has run dry gets the first list alone. Measured inside one run against
  one commit a list: about 1.0 ms and then 0.9 ms a frame less (each +- 0.6); idle GPU 4.2 -> about 2 ms a frame, 22.0 -> about 23.3 to 23.9 FPS on the
  flight. A same-against-same check gives +0.31 +- 0.68 ms, so the gains are real but small. Picture looked at: one flight frame, fine.
- Tried and NOT kept (all measured, see the end of `docs/todo.md`): passes encoded on more threads (slower), the game one more frame ahead, exact short
  sleeps, two sleeps of the game cut, a limit of lists a commit.
- GPU busy is 40 to 41 ms of a 42 to 43 ms frame: a locked 25 needs less work of the GPU, not less waiting.
- `local/recordings/benchmark/windows` (the helper for pictures) and `settings.toml` there were deleted by a cleanup and are made again
  (`local/tools/drive/windows.m`).
- Later the same morning, also measured and NOT kept: queries that count samples inside one pass (52 passes a frame fewer, no GPU time
  saved; in the tree as way 1 of a trial), and skipping texture uploads whose bytes did not change (counted only: 24 % of the bytes).
  `docs/todo-gpu.md` rows 5 and 6 are closed with the numbers. Open there: row 4 (vehicles in the first split of the scene pass, 1.05 ms).
