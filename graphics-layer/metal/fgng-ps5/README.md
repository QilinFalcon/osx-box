# Frame generation from ps5-fgng

The frame generation in this folder is the MOTION pipeline of **FGNG (FrameGen NextGeneration)**,
<https://github.com/Swordpdf/ps5-fgng>, taken at its commit `d0417f5`. Its method is that of ps5-mvfg by Sword, and
its sources name the other people whose findings it carries. All credit for how the frames are made goes to them.

It is licensed under the GNU General Public License, version 3 or later: see `LICENSE`. Everything in this folder
stays under that licence.

## What is here

- `shaders/`: their GLSL compute passes for the motion pipeline, with the changes listed below.
- `metal/`: the same passes as Metal source, made by `convert.sh` (glslang, then spirv-cross). The graphics layer
  loads these when the game starts (`GRAPHICS_LAYER_FGNG_ROOT`) and runs them as the frame generation of the F10 menu (the other choice there is MetalFX).
- `convert.sh`: makes `metal/` again after a change in `shaders/`.

## What was changed

Their passes run as they are. The changes, each marked in the source as "the Mac layer's":

- `resolve.comp`, `hold.glsl`, `fill.glsl`, `scene.glsl`: the rule flags are read through `NG_FLAGS`, which is the
  block's field as before or, with `-DNG_FLAGS_CONST`, a constant of the build. `-DNG_UI_CONST` takes the UI block as
  a constant with every flag off (`ng_ui_const.glsl`): the game's interface is not in the picture the layer hands
  over. Both only let the compiler drop rules that are off; the picture is the same.
- `hold.glsl`: with both samples visible and hold_fix 2 on, the two samples' means are read before the place's own,
  which are then read only where a hold is still possible. The same answer.
- `scatter.comp` (write): texels of one depth that land on one cell all hold the cell's key, and the plain store kept
  whichever the GPU ran last. The largest motion word of them stays now (`atomicMax`). One of the pictures the pass
  could give before, and the same one at every run.
- `holes.comp`, `resolve.comp`, `ng_motion.glsl`: the cells a hole looks at can be holes of the same pass, and the pass
  wrote into the field it reads. What it aims anew goes into the dilated copy now (free by then), the field's cell only
  gets the state `REAIMED`, and the resolve reads such a cell from the copy (binding 11). Every thread reads the field
  as the pyramid left it: again one of the pictures from before, the same at every run.

  Before these two the same planes gave another frame at each run: of the 14.7 million bytes of a frame of the game
  2,000 to 20,000 differed from run to run, nearly all in the sky. Held against the old passes on 29 frames of the
  game, the new ones differ in up to 0.9 % of the bytes, nearly all by 1; the cases without such texels (27 of 55)
  give the same bytes as before.
- `resolve.comp`: `ABL_*` switches that end the pass early, for timing its parts, and `NG_NO_HUD`, which takes the
  PS5 HUD's places as plain picture. None is on in `metal/`.

- `resolve.comp`: `NG_SPLIT_FAST` and `NG_SPLIT_SLOW`, a trial that ran the hole pixels in a pass of their own. It
  was slower and is not built.

- `ng_motion.glsl`, `holes.comp`, `fill.glsl`, `resolve.comp`: no buffer of keys. A field cell's second word holds
  all of the depth's bits two places up, above its state (`cell_word`), so that the layer's scatter can put a cell in
  with one 64-bit atomic max (below); a cell is a hole when its state is not `SCATTERED`. What is read back as the
  depth is as before. The same bytes.
- `car.glsl` (new), `holes.comp`, `hold.glsl`, `resolve.comp`: the player's car is looked for once a frame, by one
  thread of the holes pass, and not at each of the resolve's pixels. The same bytes.
- `up.comp`: a walk is left out in the directions where level 6 has nothing scattered. The same bytes.
- `hold.glsl`: the place's means are read at one place in the code for both rounds that use them. `resolve.comp`:
  rules 3 and 5 are asked only where the two samples are more than 20 apart (the least they take). The same bytes.

The first pass is the layer's own (`fgngSnapSource` in `metal4_frames_between.m`), in place of four of theirs: it
writes the game's motion and depth in the layout their passes read (their snapshot), takes the motion and depth of
the nearest of each 3 x 3 (their `prep`), and scatters each texel to its place at time t (their `scatter.comp`, which
ran twice: the keys, then the motion) with one 64-bit atomic max a cell. `clear.comp` and `scatter.comp` are kept as
they were and are not built. The passes and the layer must agree on the buffers: the files in `metal/` begin with a
check of `FGNG_LAYOUT` (3 now), so a host built for another layout does not build them and makes its frames the
layer's own way.

Tried and not kept: the resolve drawn as a pixel program (`NG_FRAG`: the same bytes, the same time); other shapes of
its thread groups (8 x 8 to 64 x 16: within 0.03 ms); a walk in `up.comp` that asks level 3 before each step (the
same bytes, no faster); products in place of the divisions of the means' places (the compiler does that already).

## The test

`tests/gpu_fgng.rs` runs 55 cases through the two calls the game's frame makes and holds every made frame, byte by
byte, against the one kept from before (`tests/fgng_cases/golden.txt`; the bytes themselves under
`local/tools/work/fgng/golden/`). 47 cases are scenes made from numbers (`tests/fgng_cases/mod.rs`), 8 are bursts of
the game's own frames at 2560 x 1440 where a dump lies under `local/recordings/`. Run it before and after any change
to the passes or to `encodeFgngBefore`; its head says how, and what `FGNG_GOLDEN=write`, `FGNG_REPEAT`,
`FGNG_MUTANTS` and the allowance for bytes that differ are for.

    cargo test --offline --features gpu-tests --test gpu_fgng -- --nocapture

## Cost

In the game at 2560 x 1440 from 1344 x 756, on the M6 Max: 1.48 ms of GPU a made frame on average over 1,025 frames
of driving (median 1.44; `GRAPHICS_LAYER_FGNG_TIMES=<file>` writes the GPU's clock before and after the passes). That
was with their seven passes (31 December).

In the test (1 January; `local/tools/work/fgng/time.sh`: 60 made frames in a row on a warm GPU, the mean over the 8
bursts of the game, the upscale's two copies counted in): 1.72 ms with their seven passes, 1.35 ms now, every frame
of the 55 cases the same to the byte. Not yet measured in the game. Where the 1.35 ms are (the first number of each
by leaving the later parts out, the resolve's shares by leaving one part out, so they overlap):

    the copies and an empty pass       0.10
    snapshot, dilation and scatter     0.15   (their four passes: 0.46)
    pyramid down                       0.06
    pyramid up                         0.17   (the walks of rule 1: 0.09 of it)
    holes                              0.02
    resolve                            0.85
      its reads and the two samples    0.25
      fill_fix                         0.20   (the exit band and its seam: 0.18)
      A's and B's visibility           0.07
      the hold                         0.28   (the round on means 0.18, the half-way round 0.12)
      rules 3 and 5                    0.10

What a pass costs here goes with the rule code its pixels run through, not with single reads or sums: leaving out a
buffer read at every pixel, or the car's five, changed nothing that could be measured; leaving out a rule did.
