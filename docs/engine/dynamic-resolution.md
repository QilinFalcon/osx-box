# Dynamic resolution: the engine has none

29 Dec 2026. Static reading only, of `local/game_scarlett_master.original.exe` with llvm-objdump. Binary Ninja's server was not running, so nothing here is from a decompiler. No game was started, nothing was run on the GPU. An earlier note (`local/code-analysis/swarm/scaling/REPORT.md`, 25 Dec) said the same in four lines; this page checks it again from the code and adds the upscaler objects, the FidelityFX flags and the timing object.

**[read]** = seen in the disassembly at the address given. **[inferred]** = my conclusion from what was read.

## Answer in short

- (a) There is no code that changes the render size from frame to frame. What exists is one function that computes the render size from the output size and a constant, at start.
- (b) Nothing switches it on: no setting, no console flag, no tunable feeds the scale.
- (c) Nothing drives it. The engine measures the GPU time of a frame, but the only reader of that number is the frame-rate text.
- (d) No target frame time. The only bounds are a leftover clamp of the scale to 0.2..1.0 in the game's own upscaler, around a value that is always the literal 2/3.
- (e) Not dormant, absent: in Series X mode, patched by us or not, the size is fixed at start.

## 1. The render size is written in one place, at start

- **[read]** The render width and height are the globals 0x1499FECF8 and 0x1499FECFC. A scan of all of `.text` for operands that point at them finds one function that writes them: 0x141DE4030 (stores at 0x141DE40D5 and 0x141DE40FF, then the call at 0x141DE4105 whose callee writes through the two addresses). Every other use is a load, a compare or an address taken for reading (0x1432390D0, 0x145B6D6C0, and eleven small functions without unwind data, checked by their opcode bytes: all loads). No code addresses them as image base + offset, and no data word holds their address.
- **[read]** 0x141DE4030 takes the output size from its argument (+0x114, +0x118), first writes output x a ratio from a 15-entry table (0x143E3FBF0, tables 0x14655BC78 and 0x14655BCB4, indexed by the global 0x1485642B4), then calls 0x1407E92F0, which overwrites both with the answer of the chosen upscaler.
- **[read]** 0x1407E92F0: picks the upscaler kind (0x1407E93F0), gets its object (0x1407E93B0), and calls three of its methods in a row: +0x48 (prepare), +0x50 (size to draw, into 0x1499FECF8/FC), +0x58 (size the upscaler puts out, into 0x148FDC558/5C). With no upscaler object both sizes are the output size.
- **[read]** 0x141DE4030 has two callers: 0x1426192A0 (reads the shown size from the video settings at +0x204/+0x208, the same two words our host writes) and the thunk 0x145BEB350 (passes the device's own description 0x14A9437B8). 0x1426192A0 is only referenced from 0x1421B7A40, which queues about fifty start-up functions and is called once from 0x14081B270 (from 0x1453EBFE0). The thunk is called from 0x1443A4900, from 0x1422406F0, a start sequence that also creates the timing object of part 4.
- **[inferred]** So the size is computed when the device and the renderer start, not per frame. Targets and buffers are made from it then (0x141EDB000 reads 0x148FDC558/5C and the render size; see the earlier report).

## 2. The two upscalers and their scale

The picker 0x1407E93F0 **[read]**: `kind = 6; if this is the smaller console (0x140075140, true when 0x1455DEB88 returns 6) then kind = 7 if bit 0x40 of 0x147B9846C is set, else 6`. The bits of 0x147B9846C come from 0x1456DCF00 -> 0x140876110, which asks every kind 0..7 to mark itself: FidelityFX ORs 0x40 (0x145EBE2D0), the game's own ORs 0x20 (0x145EBE2E0). Only kinds 6 and 7 have an object (0x1407E93B0). So on Series X the unpatched game always takes kind 6; FidelityFX is the smaller console's. Our host patches the picker to take 7 (`xbox-host/src/start/picture.rs`).

**Kind 6, the game's own** (object 0x147B99040, method table 0x146300BF0):
- **[read]** +0x48 = 0x1428F1E70: `[this+0x90] = 0x3F2AAAAB` (2/3, a literal in the instruction), then `[this+0x94] = max(0x141FB4300(), [this+0x90])`. 0x141FB4300 returns 2/3 on Series X and 1.0 on the smaller console.
- **[read]** +0x50 = 0x1407E9440: size to draw = output x clamp([this+0x90], 0.2, 1.0).
- **[read]** +0x58 = 0x1407E9380: size put out = output x [this+0x94].
- **[read]** Writers of +0x90: the static initialiser 0x1456D9D80 (1.0, at 0x1456D9DD4) and the literal above. No instruction in any method of the table, nor in 0x1428F3F30, 0x1428F1A00, 0x1428F1A70, writes +0x90 or +0x94 otherwise; the per-frame method (+0x60 = 0x1428F1EA0, 1,676 lines) does not even read them. The object is reached only through 0x1407E93B0 and the global 0x147B98478; the methods called through that global from outside are +0x20, +0x28, +0x38, +0x40, +0x60, +0x70, +0x78, none of which takes a scale.
- **[read]** +0x70 = 0x145786540 reads six floats by name hash (0x08EB39EA, 0x689C6BD5, 0x885FD758, 0xC27E4BE4, 0xD438EF59, 0xAC3A1F5C through 0x14501ACA0) into +0x16C, +0x170 and +0x34..+0x40. None goes to the scale. Their names are not known (none of the 1,099 known visual-setting names hashes to them).
- **[inferred]** The clamp to 0.2..1.0 and the separate "size put out" look like what is left of a variable scale that this build no longer has. On Series X: 3840x2160 shown, 2560x1440 drawn, 2560x1440 out of the upscaler, then a plain enlargement (0x141FB4E30 asks whether the upscaler's output is smaller than the display, 0x14290B170 then calls method +0x38).

**Kind 7, FidelityFX** (object 0x147B98E08, method table 0x146300B50):
- **[read]** +0x50 = 0x1428EF680: size to draw = output x 1.0 on Series X, x 2/3 on the smaller console (constants 0x145FC6ED8 and 0x14615D95C); it stores the console flag in +0x90. +0x58 = 0x1428EF6F0: size put out = output. +0x48 is empty (0x140004380).
- **[read]** The context is made in 0x1428EF1D0 (method +0x10; the import is reached through the thunk 0x145F3FF90). Its flags are built at 0x1428EF24B..0x1428EF27B as `[+0x145] | [+0x147] << 3 | [+0x148] << 4 | [+0x146] << 5`. The four bytes are set once by the static initialiser 0x1456D9C20 (`0x01010100` at +0x144, so +0x144 = 0 and +0x145, +0x146, +0x147 = 1; +0x148 = 0) and no code writes them again (no operand in `.text` points into the object except its initialiser and the getter). So the flags are always 0x29 and bit 6 can never be set. That bit 6 (0x40) is FidelityFX's "dynamic resolution" flag is from the public header as I remember it; the header is not on this Mac.
- **[read]** The largest render size handed to the context is the current render size: 0x1428F0710 copies 0x1499FECF8/FC into +0xF8/+0xFC and the output size (0x148FDC560, 0x1491AC9FC) into +0x100/+0x104, and 0x1428EF295 copies those 16 bytes into the description. No headroom above or below.
- **[read]** The jitter phase count (+0x10C) is asked once, in 0x1428EF1D0 (query kind 0x10004 with render width +0xF8 and output width +0x100), or taken from +0x22C if that is not -1. The dispatch 0x1428EF700 only uses it (index modulo count at 0x1428F03E0..0x1428F03FC). A game with dynamic resolution would ask again when the size changes.
- **[read]** In the dispatch the render size and the output size are the mip sizes of the colour and output textures (built at 0x1428F0164..0x1428F019F from the 16-bit sizes of the two views), not numbers of the upscaler. The dispatch flags word is byte +0x144, which is 0.
- The exe imports four FidelityFX functions (create, destroy, dispatch, query; slots 0x146793FC8..0x146793FE0). `docs/engine/upscale.md` names a fifth, `ffxConfigure`: it is not imported.

## 3. Settings and names

- **[read]** The video settings read for the size (0x1426192A0) hold: shown width and height (+0x204, +0x208), a flag (+0x1E8) and a second pair (+0x1EC, +0x1F0) that replaces the display size 0x1492D7924/28 when the flag is set. No scale, no mode word is read there.
- **[read]** The build's strings (`local/code-analysis/strings.txt`, 360,261 lines) hold no "dynamic resolution", "render scale", "target fps" or the like; the only hits for upscaling words are `FSRCreateMasks`, `TemporalAA` and one reflection label. The 1,099 visual-setting names with a known place in the code (`local/code-analysis/swarm/settings/`) have `temporalaa.*` (21), `sharpen.*` (2), `vrs.*` (3) and nothing for resolution or a frame-time target.
- **Probe, no proof:** 1,369 made-up names (dynamicResolution, minScale, targetFrameTime ... with and without a group) were hashed and looked for as constants in the code: only one-word hashes (`scale`, `enabled`, `ratio`, `min`, `max`, `step`) were found, in unrelated places.

## 4. What the engine measures

- **[read]** 0x140C9E350 reads two GPU time stamps of the frame (made by 0x142482AE0) through the query object's method +0x10, and stores the difference x the stamp period (0x14A943A08) in `[0x14760AEE0]+0x38`. It also stores the CPU time since the last call (QueryPerformanceCounter) in a ring of four at +0x28, and smooths three values 15/16 + 1/16 into 0x14760AEF4, F8, FC.
- **[read]** Those three smoothed globals are read only by the same function. The object pointer 0x14760AEE0 is read by 0x140C9E350, 0x140CE03D0 (stores a start time at +0x8, reads the query pair at +0x10), 0x142497A90 (frees it) and the getter 0x142497FD0, whose one caller is 0x140CABE40: that turns three times into 1000/ms and formats them with "%5.1f" (0x140CABFB3).
- **[inferred]** So the GPU time ends in a text and steers nothing. No import asks the console for frame statistics either (import table read: nothing of that kind).
- **Probe, no proof:** the constants 33.33 and 16.67 in the read-only data have 15 readers; 13 multiply (unit changes), one is a fixed-step counter (0x141338609), one compares a vector length (0x14155D7F0). None clamps a scale.
- The frame rate itself is held by the present's frame interval (`docs/graphics-interface/map.md`, present +0x3C), not by a controller. Not read again here.

## 5. For our layer and host

- **[inferred]** Supporting FidelityFX's dynamic resolution in the layer would change nothing: the game cannot set the flag, always hands over whole textures, and never changes its size after start. The refusal in the layer can stay; it will not fire.
- **[inferred]** A controller of our own could not simply write another size while the game runs: one writer, about 137 readers that take the two globals as they are, targets and buffers made at start, the jitter count asked once. It would need the game to draw into a part of its targets, which no code here does. What works today is what the launcher does: another fixed size at the next start.
- Whether our layer returns true GPU time stamps to the query object was not checked. It only matters to the frame-rate text.

## Not proven

- That no other function scales its viewports by a number of its own each frame. Shown is only: one writer of the size, a constant scale in both upscalers, fixed FidelityFX flags, no reader of the measured time. The whole 95 MB of code was not read.
- When exactly the two start paths of part 1 run (read as start-up by their callers; not watched in a run), and whether a change of the video mode in the menu runs 0x141DE4030 again.
- The names of the six floats of the own upscaler, and what bit 0x40 of 0x147B9846C would be on a console where FidelityFX is absent (here both kinds always mark themselves).
- The meaning of FidelityFX's flag bits (from memory of the public header).
