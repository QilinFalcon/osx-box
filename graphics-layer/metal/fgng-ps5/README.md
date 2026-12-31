# Frame generation from ps5-fgng

The frame generation in this folder is the MOTION pipeline of **FGNG (FrameGen NextGeneration)**,
<https://github.com/Swordpdf/ps5-fgng>, taken at its commit `d0417f5`. Its method is that of ps5-mvfg by Sword, and
its sources name the other people whose findings it carries. All credit for how the frames are made goes to them.

It is licensed under the GNU General Public License, version 3 or later: see `LICENSE`. Everything in this folder
stays under that licence.

## What is here

- `shaders/`: their GLSL compute passes for the motion pipeline, with the changes listed below.
- `metal/`: the same passes as Metal source, made by `convert.sh` (glslang, then spirv-cross). The graphics layer
  loads these when the game starts (`GRAPHICS_LAYER_FGNG_ROOT`) and runs them as way 3 of the F10 menu.
- `convert.sh`: makes `metal/` again after a change in `shaders/`.

## What was changed

Their passes run as they are. The changes, each marked in the source as "the Mac layer's":

- `resolve.comp`, `hold.glsl`, `fill.glsl`, `scene.glsl`: the rule flags are read through `NG_FLAGS`, which is the
  block's field as before or, with `-DNG_FLAGS_CONST`, a constant of the build. `-DNG_UI_CONST` takes the UI block as
  a constant with every flag off (`ng_ui_const.glsl`): the game's interface is not in the picture the layer hands
  over. Both only let the compiler drop rules that are off; the picture is the same.
- `hold.glsl`: with both samples visible and hold_fix 2 on, the two samples' means are read before the place's own,
  which are then read only where a hold is still possible. The same answer.
- `resolve.comp`: `ABL_*` switches that end the pass early, for timing its parts, and `NG_NO_HUD`, which takes the
  PS5 HUD's places as plain picture. None is on in `metal/`.

- `resolve.comp`: `NG_SPLIT_FAST` and `NG_SPLIT_SLOW`, a trial that ran the hole pixels in a pass of their own. It
  was slower and is not built.

The snapshot pass is the layer's own (`fgngSnapSource` in `metal4_frames_between.m`): it writes the game's motion
and depth in the layout their passes read and, in the same pass, does what their `prep` pass does (the motion of
the nearest of each 3 x 3, keys and field cleared). `metal/prep.metal` is made but not run.

## Cost

In the game at 2560 x 1440 from 1344 x 756, on the M6 Max: 1.48 ms of GPU a made frame on average over 1,025 frames
of driving (median 1.44; `GRAPHICS_LAYER_FGNG_TIMES=<file>` writes the GPU's clock before and after the passes).
