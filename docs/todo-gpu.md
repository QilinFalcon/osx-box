# To do: GPU time, from the profiler

Beside `todo.md`, which stays as it is. Source: `local/recordings/profiler/sample-2` (28 Dec 2026, downtown with traffic, held
still), read by Fable, its main numbers checked again. A frame takes 41.2 ms: about 37 of work and 4.4 to make the frame
between and show both. The GPU stands still 0.09 ms a frame and never waits for us. "Costs now" is not what would be saved.

Rules: the same picture, no lower setting. One change, one commit. Kept only if the profiler shows it faster at the same
spot and the picture is the same. Tried and closed before: see `todo.md` first.

## In this order
| | Costs now | What is known, and the next test |
|---|---|---|
| [ ] 1. Mend the profiler | | below; every later number depends on it |
| [x] 2. Showing the frame | 4.4 ms, certain | measured alone at the game's sizes: Apple's frame interpolator 3.8, the two passes to the screen 0.15. Linked to the scaler, given the picture before, other formats of the scaler: all the same (3.78 to 3.81). Only without made frames, or with an interpolator of our own, is it cheaper |
| [ ] 3. Translator | every program | `one_check`, `reads`, `uncounted`, `first_hit` are in, never timed alone; then `lds_waits`, `counted_loops`, `no_loop_discard`, `meet_together`, `first_lane`, `typed_fuse`, `ray_own_lanes`. The 21 ready-made programs once saved 1.67 ms and no longer match: bring over what they did |
| [ ] 4. Vehicles in the first split of the scene pass | 1.05 ms, certain | pixel program 29b760de or the mesh stage? 0.50 (± 0.09) is one pair, 79584e04 + 29b760de. 29 Dec: `29b760dead2c2ead` is `PS_VehicleLiveryOffDetailMapsOffDeferred_NoDeform_34f92402` (container 19acd330dacc8f32; 328 draws in `clears-1`, mesh partners 147f429ef248a2c5 and d73534a2d3955739 there). Names: `names_by_the_engine` with `HOST_CONVERTER_PROGRAM`, `WINMAC_MSC_LIB`, `HOST_CONVERTERS` set and `own/programs` as the kept folder (16,647 programs). The mesh programs' ids change with the translator: take a frame listing (`rm own/frames/book.txt` in mid-flight, not at its end) from the build in use. The one-pixel trial says the time is geometry, so the mesh program is the one to read. READ 29 Dec (night build, `corners_directly` over a frame listing; a file's BLAKE3, first 16 digits, is the book's name): the vehicle mesh program `147f429ef248a2c5` (94 to 295 draws a frame) is 2,536 lines, 114 loads, 147 fused multiply-adds, no texture read, 12 outputs a corner; a lane past the piece's corner count leaves at once (branch at its line 152) and writes nothing. Nothing wasteful found: the time is the amount of geometry |
| [x] 5. Passes that count samples, +0x4ade69 | nothing: built 29 Dec (`queries-1`, way 1 of a trial): 52 passes a frame fewer, GPU time 40.49 against 40.51 ms, frame 0.52 +- 0.38 ms LONGER. Off. The 0.5 ms was time stamps counting what runs beside | the layer closes a pass at every query (`occlusion_counts.rs`); one pass with a count for each draw |
| [x] 6. 14 small textures brought whole in every frame | little: counted 29 Dec (`locks-1`): 14.7 ends of a lock a frame, about 2 MB a frame; 59 % of the ends leave the bytes as before but only 24 % of the bytes (the large ones do change), and comparing costs 0.47 ms of CPU a frame. Not built | every unlock brings all 7 levels again (`locks_for_the_cpu.rs`); bring only what changed |
| [ ] 7. The upscaler | 2.4 ms, 0.27 more with traffic | alone 1.56 to 1.67 with automatic exposure and our two copies, 1.71 with wild motion: 0.7 to 0.8 not explained. NOT the compression of textures: no colour target but whole-number ones carries the view flag any more, and depth loses nothing by it |

## Inside the scene pass (28 Dec 2026, evening)
- [x] **Depth bounds the wrong way round** (`352d5112`). Leaves and distant trees write a depth that only goes back; the
      translator said "only forward", so hidden pixels were shaded in full. Alone, four layers behind a wall over 75 % of
      the picture: 5.09 -> 1.44 ms. In the game (`sample-2` against `depth-bound-2`), passes led by leaves and trees, middle:
      1.07 -> 0.87 with cars, 1.07 -> 0.94 at the end, 1.08 -> 0.90 without cars. Sun shadows: no change. The whole
      frame wandered more than that between the runs, so no gain is claimed for it.
- **Geometry, not pixels** (`parts-1`, `trial of the parts of`, middle of ~50 frames, ms whole / one pixel a draw / no draws):
  scene 4.96 / 3.13 / 0.24; its first split, mostly cars, 1.60 / 1.31 / 0.00; sun shadows 1.07 / 0.59 / 0.03; see-through
  lighting 0.80 / 0.06 / 0.00; depth alone +0x36a176 0.23 / 0.16 / 0.00. The material with 103 reads: 0.53 / 0.05 / 0.02.
  Later splits may be culled by less depth in the one-pixel way; the first is not.
- Discards of the fade between levels of detail: 1,693 of 3,770 draws. One that never fires costs 3 to 7 % drawn front to
  back, 45 % with four layers back to front (alone). Most such draws are in cheap passes.
- `PS_TexturedDeferred_62941270` (52 draws, up to 103 texture reads) writes memory, tests early and discards: hidden pixels
  are not removed (alone, four layers: 5.0 ms against 1.3). The two passes with it: 0.73 ms in one frame.
- After any change of the translator start the game once by itself: `scene.sh` waits only two minutes for the start screen.

## Translator, timed alone on recorded dispatches (29 Dec 2026)
96 real compute dispatches of one frame (`local/code-analysis/street1`) run through today's translations by
`prototypes/first-layer/replay_direct.sh`: 85 run (the ray programs have no pipeline there), what they write is held
against the build before, their GPU time summed: 8.11 ms. Ten programs do not write the same twice (`noisy`), so they prove nothing.
- [x] `uniform_first` on for all: -0.066 ms over 46 programs. One program (`8cb27ccf`, radiance filter) differs in the last bit of 6 values.
- [x] `group_alike` (new, `emit/air/alike.rs`) on for all: hand-overs of what every thread holds alike left out, barriers
      shared, barriers that order nothing gone. `CS_IrradianceCache_Shade` 268 -> 186 barriers. Same bytes. -0.014 ms.
- [ ] `idle_guards` (new, `emit/air/idle.rs`, a trial): what a lane with its mask off does for nothing goes behind a branch.
      Same bytes; `FrameStatistics` -21 %, `CS_IrradianceCache_Shade` +31 %, sum -0.01 ms. Off.
- Closed, nothing in them: `first_lane`, `typed_fuse`, `counted_loops`, `meet_together`, `lds_waits`, `no_fast_first`,
  `no_exec_ballot`, `no_lds_rounds`. `no_group_skip` is worse (+0.30 ms).
- [x] `halves_meet` (new, `emit/air/meet.rs`, on): the sun-shadow program `191ecaed` in its per-lane form, and each
      lane mask counted where not every lane runs is handed between the halves at one group barrier (two rounds here,
      7 barriers instead of 19). Offline 0.69 -> 0.48 ms, the same bytes; `5c6224a6` -27 %, `65de113e` -28 %. 7 of the 18
      sun-shadow variants take it (the others read a first lane too, or have two ends); all 18 build as pipelines.
      Control: the other half's word forced to all ones changes 3247 bytes. Not proven: a dispatch in which the halves
      really differ (this one gives the same bytes with no exchange at all).
- [ ] `halves_meet`, second step: OFF since 29 Dec (`HAYT_MEET_FIRSTS` turns it on for a trial). In the game
      (`batch-4`, build `host-batch-3`, against `batch-3`): frame 32.56 -> 32.66 ms, shadow pass 1.51 -> 1.50, and the
      user saw 1 to 2 FPS less and black flicker on the road. Not found which of the ten programs. What it was: first-lane reads the lowering
      left to a half meet too, places every thread reaches as well, up to ten rounds. Of the 71 programs of a frame in
      the walked or lockstep form 18 take it now, 10 of them new: `CS_ShadowRenderTiledMiscPPPC`, `...MiscCBPPPC`,
      `...CascadesAlphaPPPC`, `...MiscHairPPPC`, `...MiscHairAlphaPPPC` (7 to 9 rounds), `CS_ScanMip0/1/2`,
      `CS_ComputeFeedbackList`, `CS_ProjDecalClassify`. Kept only where as many masks met as the lowering noted.
      Not proven: no recorded dispatch runs a first-lane exchange with halves that differ (`CS_ProjDecalClassify`
      gives the same bytes even with the exchanged word forced wrong). Offline it brings nothing to the small ones
      (`CS_ProjDecalClassify`, `CS_DistanceWindowEmissivesCulling`, `CS_Tiling_Generate_Alpha`: the same time in
      every form), so the gain, if any, is in the sun-shadow variants.
      Left: first lanes in loops (15 programs), programs that never ask for the thread's half (14), reductions and
      lane reads across the halves.
- What an exchange costs in `191ecaed` (ms: both rounds / the first only / none, not exact / per lane, not exact):
  0.467 / 0.458 / 0.350 / 0.352. The first round (two places in two branches, 11 ways cut, 118 values carried) costs
  0.11 ms, the second nothing. What is carried put through the thread's own memory in place of joins
  (`HAYT_TRIAL_MEET_SPILL`): the same time. Without the waits: 0.428. The reference's hand-written one is the flat
  form with four barriers, our slowest. Open: a cheaper way for that one exchange.
- Closed: Apple's own optimiser (`metal-opt -O2`) over our `CS_FinalGather`: 15 % fewer lines, the same time, the same
  bytes. Sampling left out: -3 %. These per-lane programs are not held up by arithmetic.
- The costly compute of a frame that the recorded dispatches cannot run: the ray programs (resolve 0.69 + 0.58, cache
  shade 0.52, distant shadow trace 0.73, ray binning 0.55 ms).

## The layer's own work
- [x] **A clear becomes the start of the pass after it** (`live/clears_that_wait.rs`, 29 Dec, build `host-clears-1`).
      Every clear of the game was a pass alone (71 in `frame-7`, 1.29 ms by their time stamps, which count what runs
      beside), and the pass after it read the target in again. Now a clear waits for what its list goes on with and
      is the start of that pass when the pass keeps the very part at its start; before anything else it goes in
      alone as before. Way 1 of a `trial of 2 ways` is the old way. Measured in one run (`clears-1`, `tools/profiler/ways.sh`, 38 blocks each, Mac warm): 16 passes a frame fewer
      (230 -> 214; 36 % of the clears are taken over, 7 % meet a pass that does not keep, the rest meet other work),
      GPU time the same (old way -0.06 +- 0.03 ms). The picture is right. No gain: clears alone cost nothing to speak of.
      Left: clears alone side by side as one pass (runs of up to 8 before a dispatch).

## What traffic costs
3.9 ms a frame: the scene pass 1.34, upscaler 0.27, sample counts 0.25, ray shading 0.28, culling 0.21, skinning and hair 0.16,
see-through passes 0.15. About 1 ms is spread too thin to be placed. No single fault explains it.

## Mend the profiler
- [x] Frames in which a commit has no times counted it as nothing (2 of 24): the page leaves them out now.
- [ ] The same in the trial and the steps; and why times are missing (the limit of 192 timed commits that wait?).
- [ ] Every frame of a trial's turn timed, not every third: single kinds of draw under 0.4 ms cannot be trusted yet, and
      the groups (vehicles, people, ...) not at all.
- [ ] Let the scene settle before the frames with steps: with cars they ran at 44 ms instead of 37.
- [ ] Compare only what was measured beside one another: the scene wanders between 35 and 39 ms over 17 minutes.

## Taken off
- The two gaps in which the GPU stands still: made by our own time stamps, not there without them.
- Ray shading as 3.78 ms: its resolve steps are about 1.3 to 1.7 ms.
- Clears, copies as a whole, ray models, fewer and larger pieces.
- Foliage and ground programs: not measurable yet.

## Mesh programs read for idle lanes (29 Dec, morning)
All 1,609 mesh programs of one flight frame of the night build (`corners_directly` over the frame listing, disassembled with
`metal-objdump`): every one branches on its lane index, and in 1,590 that branch comes in the first 30 % of the program (in the other 19,
of 905 lines each, at line 281). A lane past its piece's corner count does no transform and writes nothing. So the cost of geometry is
the pieces that are really filled, not lanes run for nothing. Row 4 (vehicles) is closed by that: its program is plain.
