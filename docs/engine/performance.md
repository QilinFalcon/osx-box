# Where the frame time goes, and what to do about it (25 Dec)

Read from code, old runs and the report file of one live session. No game launch, GPU test or
capture was made for this. "Inference" marks what is reasoned and not recorded.

## 1. Speed against WinMac

Same road, no made frames, last 80 s of each run, order layer / WinMac / layer
(`local/recordings/seams*-fair.rates`, `reverse-engineering/live-game/results/speed-three.sh`, 24 Dec). Long frames are the log lines
"metal hitch" (100 ms and up; no shorter one is in these logs).

| run | frames a second | frames of 100 ms or more | worst, ms |
|---|---|---|---|
| seams186 | 10.5 / 20.2 / 10.7 | 253 of 842 / 1 of 1,560 / 246 of 854 | 207 / 107 / 224 |
| seams194 | 12.3 / 19.3 / 11.0 | 152 of 976 / 9 of 1,523 / 241 of 882 | 179 / 154 / 191 |
| seams199 | 17.7 / 19.4 / 15.7 | 5 of 1,380 / 9 of 1,525 / 23 of 1,252 | 123 / 125 / 158 |

- These are the hybrid of that day (our lists inside WinMac), not today's complete layer. **For today's
  layer there is no like-for-like number**, neither for the average nor for the spread.
- Middle and 99th percentile cannot be had from these logs: single frame times are not written.
- Live session of 25 Dec, made frames on, unknown places: 69 busy windows of 5 s, 11.2 to 16.8 real
  frames a second, middle 14.6.
- GPU: ours 53 to 59 ms a frame at 100 % busy in run 25; WinMac 44 to 46 ms by day, 48 to 52 at night, in
  another scene. So today's layer is GPU-bound (run 25), and the gap is probably 5 to 10 ms of GPU
  time (inference across scenes).

## 2. One frame of the live session (56,382 frames; busy windows in brackets)

| what | a frame |
|---|---|
| draws | 6,774 (6,000 to 8,200), 5,019 with counts in a record |
| render passes | 153 (193 to 226); 35 are clears alone; the engine asks for about 93 |
| compute pieces | 113 (146 to 164) |
| dispatches | 2,291 (2,566 to 3,406), 938 by a record |
| barriers in compute lists | 2,270, and 1,876 more in the native step of the record dispatches |
| dispatches the game gathered barriers for | 369 |
| commits | 75 (95 to 108) |
| argument tables filled | 12,458; 81,688 slots copied |

### Barriers
- Between dispatches: about 4,100 full barriers where the game has some 369 places. Commits a8c00717 and
  726959f3 make the layer wait where the game asks. Bound (inference): two a place the game asks at, one for
  the first steps of a piece, and those around copies, so well below 1,000.
- Proof that a wait may go: every barrier of the game, gathered or sent at once, ends in four methods of its
  list (+0xd0, +0x418, +0x420, +0x490). sga sends one for each change of state and has functions of
  its own that order two writers where the state stays. A record of counts needs a change of state before
  it is read; 0 uses without one in 110 captures (docs/graphics-interface/layer-spec.md, "uses of an argument buffer").
- WinMac runs dispatches side by side from the same barriers (docs/graphics-interface/layer-spec.md, section 6). Going
  beyond the game's barriers gained nothing there (the row on `WINMAC_METAL_BARRIER_REACH`), so do not go further.
- Between pieces: each pass and each compute piece waits for ALL earlier stages of the queue, so vertex and
  mesh work of a pass waits for the pixels of the pass before (`metal4_work.m`, `passOpened`,
  `encodeCompute`). The engine's records at +0x490 carry stages and accesses before and after;
  `translation/stage_barriers.rs` translates them and nothing live uses it. Needs care: a barrier in Metal
  orders work, not other barriers, and waits between queues need the full one. Size unknown; looser
  barriers gained nothing in WinMac, whose passes are fewer.

### Passes, loads, stores
- Every pass loads and stores every target (`live/pass_targets.rs`: Kept, Stored). `translation/target_actions.rs`
  has the rules for undefined and discarded, unused. Useless by the game's own barriers: 58 MB of loads and 28 MB
  of stores of 827 MB each, about 5 % (`reverse-engineering/live-game/deadpass.js`).
- 35 clears are passes of their own. As the load action of the next pass they gained nothing in WinMac.
- Memoryless: not usable where a target is read later or a pass is split; no target was proven to qualify.
- Colour targets always have the usage for views in other formats. Without it: no gain in WinMac.
- Second queue for async compute: no gain in a test program (one queue without the barrier gave the same).
- 5,019 steps a frame are dispatches of one thread each, in an encoder in front of their pass. One dispatch over an
  array of (record, parameters, results) would do the same. GPU cost not measured.

## 3. Commits
- Run 48 ended with 175,452 commits in 6,116 frames: 29 a frame, most of them loading frames. Live: 75 a
  frame, about 100 in busy play. They are the game's lists and parts of lists cut at its waits, 8 signals, the present and about
  one for textures. None looks doubled (inference: whole lists and parts are not counted apart).
- What the game's order allows: ready lists that follow each other on our one queue could be one commit.
  What it costs: values and fences of the first are paid when the last has run. That is later wake-ups for
  the game and longer GPU pieces: **bad for even frames**. Not coded. Measure the CPU time of a commit first.

## 4. Shaders
- Translation is WinMac's (`winmac-shader`, then Metal Shader Converter). Our side adds the thread
  count of a threadgroup to compute pipelines (`requiredThreadsPerThreadgroup`) and nothing else. No
  function constants but the two of the vertex emulation.
- **Bounds checks:** `converter.m` of winmac-strip sets the converter's bounds check for EVERY program.
  WinMac as the user played it had it for two programs or none. Whether the running build has that file I
  did not establish. The cost was never measured. It cannot simply go: the layer shows a root buffer
  as the piece of memory it lies in, and the check keeps a program inside. With exact lengths known, it could be
  chosen per program; only one captured pair of about 430 gives other pixels without it.
- Other converter options (yield, coherence, FP64, float to unorm): within 1 % on 302 programs
  (docs/graphics-interface/layer-spec.md, section 77).
- Fast maths at DXIL level and native 16-bit floats are on in our host (`winmac-gpu/src/shader_options.rs`).
- Costliest known (WinMac): rays about 10 ms, upscaling 4.3, skinning 2.3, structure builds 2 of 44.
- `threadGroupSizeIsMultipleOfThreadExecutionWidth`: the header asks it of each dimension, so 8 x 8 groups do not
  qualify; the size is told to the compiler already. Expected gain none (inference).

## 5. Even frames
- **The look through typed-view records** (19 ms at worst in the live session, 26.5 before) ran on the
  thread that pays fences and commits waiting lists, not on the submitting one. Commit 81da1988 gives it its own thread.
- **Frame events:** the game takes the next frame's event before it presents the one before. Only the last was kept,
  so no present ever waited, and the events ran away from the clock (menu: 88 frames a second where 33.3 ms
  was asked). A present that came with the last token would have slept the whole lead: a freeze
  (inference, not seen). Commit 8c3de359. **Seen by the user:** menus and light scenes keep to the rate the game asks.
- One commit over 100 ms on the GPU in 45 minutes: 229 ms, commit 4167834, 3 pieces, first the G-buffer pass (+0x5215856).
  One case and no time per piece: cause unknown.

### What could make ours feel smoother than WinMac (all inference: no frame times of today's layer exist)
1. The made frame stands for half the last gap between pictures (`presentAfterMinimumDuration`), so shown frames are
   evenly spaced. Keep it.
2. Lists are committed one by one and their values paid as each ends, so the GPU starts early and the game is woken
   often. Large batches would undo it.
3. One queue for lists and present, nothing queued beyond the game's own one present in flight. Do not add frames in flight.
The recorded hybrid runs do NOT show ours as more even: seams199 has 5 and 23 long frames against 9.

## 6. Rank

| # | what | average | evenness | risk | state |
|---|---|---|---|---|---|
| 1 | dispatches wait where the game asks, steps together | likely ms (inference) | neutral | wrong picture if a barrier path is missed | a8c00717, 726959f3 |
| 2 | bounds checks only where lengths are not exact | 0.7 to 1.9 % of compute (measured 25 Dec) | neutral | writes outside | not worth it |
| 3 | look on its own thread | none | removes stalls up to 19 to 26 ms | low | 81da1988 |
| 4 | events for each frame | none below 30 | even pace above it, no freeze | rate capped as the game asks | 8c3de359 |
| 5 | exact stages at the start of passes and pieces | unknown | neutral | high | not coded |
| 6 | one dispatch for all steps of a pass | unknown, 5,019 dispatches | neutral | low | not coded |
| 7 | clears as load actions, 35 passes | small, none in WinMac | neutral | medium | not coded |
| 8 | dead loads and stores | small, 5 % of bytes | neutral | medium | not coded |
| 9 | reuse of filled tables for draws | CPU only | fewer CPU peaks | medium | not coded |
| 10 | several lists in one commit | CPU only | **worse** | later fences | advised against |

## 7. What to measure
Rested Mac, wired memory looked at first, same save and road, 1344x840, rays on, made frames off, rate and GPU ms from the
overlay, 90 s a side.
1. **Layer f3a0f0eb / WinMac / layer f3a0f0eb.** Needs one addition: every frame time written to a file, for middle, 99th percentile,
   worst. The overlay keeps only its last ones (`keepTheFrameTime`).
2. **f3a0f0eb / 726959f3 / f3a0f0eb**, first `metal4/tests/gpu_compute.rs` alone (the changed kernel ran on no GPU).
   Record barriers a frame, the row "dispatches the game asked for order in front of", records beyond the budget (must stay
   0), and pictures of skinned people, hair, clouds and ray reflections. If a picture is wrong, a8c00717 alone tells which commit.
3. **81da1988 and 8c3de359:** 10 minutes of driving, long frames counted before and after; the menu's rate.
4. **Bounds checks:** `L4_TIME=1 KEEP=work/keep7 layer/replay.sh` with `L4_FLAGS=0x697` and `0x696`; some minutes (a guess),
   one process a program, outside the game. More than 2 % apart makes row 2 the next job.
5. **One whole timed frame** of a busy street (`SEAMS` frame book, TIMES as before), for GPU ms by piece: decides rows 5 to 8.
