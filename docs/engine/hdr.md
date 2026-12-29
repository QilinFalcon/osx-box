# Light above white (HDR), as the game does it

Read 27 Dec 2026 from the code of 1.0.2.1 and from the machine code of its programs in `shaders.rpf`.
The numbers of the curve come from the game's own functions, run alone outside the game.
What we do with it: `xbox-host/src/wide_range.rs` and `xbox-host/src/start/wide_range.rs`.

## Whether it is on
- `XDisplayTryEnableHdrMode` answers 1 and gives three floats in nits: least, most, most over the whole screen.
- 0x144FD22C0 (and 0x144FD22B0) say whether HDR is on; both lead to 0x140120140, which reads the table of display modes.
- The plane of the present then has colour space 12 (BT.2100 PQ) at +40. The UI's plane, where there is one, is sRGB:
  next part.

## The UI in a picture of its own (two planes)
The game's own way on the smaller console, for SDR and HDR alike. The host switches it on
(`xbox-host/src/start/interface_plane.rs`), the layer lays the planes over each other.
- **The switch** is in the video settings (inside the object 0x14504C1B0 gives, at +0xC98): byte +1E8, width +1EC, height +1F0;
  the size shown is at +204, +208. 0x141E0FB30 copies them into the start parameters of `sga` (+13C, +134, +138), which
  0x1419F4DF0 keeps at 0x14A9437B8: so the byte is 0x14A9438F4. It is read at the start alone.
- **What changes:** the UI's target is a texture of the table 0x14A9439B8 (format 28, made by 0x145EB2590), and the pass that lays the
  UI over the scene (0x140125BA0) is left out. `frame_end` clears the UI's picture when nothing drew into it.
- **At the present** (0x1424846D0): in SDR the scene is first, the UI second; in HDR the UI is first, the scene second, with colour
  space 12. The UI's colour space comes from a table at 0x1461EDB00 by the start parameter +1DC, which is 2: sRGB.
- **Its colours are multiplied by alpha:** no colour above its alpha in 3,658 half clear texels of a recorded frame.
- **Run planes1 (27 Dec 2026, HDR):** 3,056 frames shown, each with a picture of the UI; 1,911 frames made in between, none refused for a
  texture; the street and the pause menu looked right. Not looked at: films, photo mode, SDR.

## The numbers, a block at 0x149162C40 (set at 0x145EBE700)
| Where | What | At the start |
|---|---|---|
| +1C | white of paper, nits (whole number) | 300 |
| +20 | the player's slider for it, 0 to 100 | 50 |
| +28 | peak, nits (whole number) | 1000 |
| +2C, +30 | least and most white of paper it takes | 70, 1200 |
| +34 | scale: (white of paper - black) / (curve(anchor) - black) | worked out |
| +38 | curve(anchor) | worked out |
| +3C | black, nits | 0 |
| +4C | anchor: the light whose place on the curve is the white of paper | 35 |
| +80 | exposure | 1 |

- 0x142912890(peak): sets the peak, then the white of paper and the anchor by it and the slider, then the scale. Takes 1 to 10000.
- 0x142912CB0(paper): sets the white of paper alone, then the scale.
- 0x142912C40(slider, peak), 0x142912BE0(black slider).
- 0x1456A6F30(black, peak, light): the curve. It is of the kind of ACES' (the programs are named CES) and ends exactly at the peak:
  for a peak of 1000, light 0.18 gives 14.9 nits, 1 gives 50, 35 gives 465, 1000 and more give 1000.
- **The listener of the settings (0x1425F3140) skips settings that are equal to those before**, and it is added after they are
  applied the first time: what the player saved is not handed over until something is changed.

## The programs
- `CS_BakeHDRColorLUT_Custom`, `CS_BakeCES...LUT`: the curve and the grading, baked into tables.
- **`PS_BlitHDRACES`, the last one**, on the finished scene with the UI in it:
  `out = black + scale * (light * exposure - black)`; above `knee * peak` the brightness is bent towards the peak; then the matrix of
  the screen's colours, PQ by 10000 nits (its output kind 3) and film grain. So the scale stands BEFORE the bend at the peak.
- `PS_BlitHDRPaperwhiteCalibration`: the picture of the settings' page. `PS_BinkHDR`: films. `PS_BlitHDRBackbufferToSDR`: for pictures taken.
- The UI is drawn in the white of paper, and what the scale will do to it is taken out first (0x142912CD0).

## What follows for a Mac
A window's layer of PQ shows 100 nits as the desktop's white, and light up to the headroom the screen has at that moment. With
- peak = 203 x headroom, and
- white of paper = the game's own for that peak x 100 / 203,

the scale is 100 / 203 (slider in the middle), and the brightest light comes out at exactly 100 x headroom: the end of the screen.
203 nits is the white pictures are made against (ITU-R BT.2408). No program of ours touches the picture's colours.
Forcing the white of paper to 100 instead would leave middle grey at about 3 % of white: far too dark.
With the slider above the middle the scale is larger, and the very brightest light is cut off by macOS.
