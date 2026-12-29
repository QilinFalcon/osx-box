# The temporal upscale in mid-frame: 1344x840 to 2304x1440

A page before any code (24 Dec 2026). Read from: the one build (function at 0x1428EF700, disassembled), WinMac's source at recorder 3310b94, the log of run seams138, and the MetalFX and Metal headers of the macOS 27.3 SDK. Nothing here was run by me. Frame generation is off in our runs and is not part of this.

## 1. What the game asks for

**The call.** One imported function, `ffxDispatch` of `amd_fidelityfx_loader_xbox.dll`, called once a frame from one site (0x1428F03DB) inside the function at 0x1428EF700 (the rule `upscale_record` proposed in `docs/graphics-interface/present.md`; it is not in `sga.description`). It is not an sga function: the game hands the library a description and the list of its context. Four more imports belong to it: `ffxCreateContext` (once: largest render size, largest output size, flags), `ffxQuery` (jitter phase count, jitter offset, render size for a quality), `ffxConfigure`, `ffxDestroyContext`.

**What the function does before the call**, in this order (read in the code):
1. Barriers through sga's own barrier function: colour, depth and motion to state 3 (read in a shader), the output to state 5 (unordered access), the exposure texture, if there is one, to state 2.
2. Fills the description (below).
3. Sends the gathered barriers, opens a list if the context has none, puts the list into the description.
4. After the call: advances its own jitter index (index modulo the phase count it was told).

**The description**, by the layout of FidelityFX's public dispatch structure (0x1B0 bytes; seven resources of 0x30 bytes, then 18 words):

| Input | From where in the game | Value in seams138 | Metal format the host holds it in |
|---|---|---|---|
| colour | first input view | 1344x840 | 115, RGBA16Float |
| depth | second input view | 1344x840 | 260, Depth32Float_Stencil8 |
| motion | sixth input view | 1344x840 | 65, RG16Float |
| exposure | seventh input; left out when it is null or the upscaler's byte +0x146 is set | none given | - |
| reactive mask, transparency mask | the upscaler's own two textures, only when its byte +0x98 is 1; then the first part of the function also dispatches programs that write them | none given | - |
| output | the upscaler's texture at +0x88, else +0x58 | 2304x1440 | 53, R32Uint (see part 2) |
| jitter | minus the game's own jitter of this frame (its table at +0x118 and +0x120) | changes per frame | |
| motion vector scale | the constant (1, 1) | (1, 1) | |
| render size, output size | width and height of the colour view's mip and of the output view's mip | 1344x840, 2304x1440 | |
| sharpening | on when the upscaler's float at +0x130 is above 0; the value | off, 0.0 | |
| frame time | input +0x38 | about 31 ms | |
| pre-exposure | the constant 1.0 | 1.0 | |
| reset | input byte +0x3D | not seen in the log | |
| camera near, far (swapped by a byte of the upscaler), vertical field of view | input +0x40, +0x44, +0x48 | 0.15, 10000, 45.8 degrees (after the host's rewriting) | |
| flags of the dispatch | byte +0x144 | not logged | |
| flags of the context (at create) | | 0x29: high dynamic range, depth inverted, automatic exposure | |

So this run asks for: colour, depth, motion in; no exposure texture and automatic exposure; no masks; motion vectors at render size, not jittered; depth reversed; no sharpening; fixed sizes.

**Where in the frame.** The function is reached through a table (one pointer in the image, no direct call), so I did not read its caller. `docs/engine/render-pipeline.md` puts the temporal resolve in the post chain after depth of field and before heat haze, bloom, motion blur, exposure, glare, colour grading and the final composite; `docs/graphics-interface/present.md` shows the composite, HUD and back buffer at 2304x1440. So every pass after it reads its output. **Not shown by a run**: WinMac's frame record has no line for it. The first run of ours should print the pass before and after.

**Read from the game:** everything in the table's second column, the order of the function, the states. **Only the host's, or a guess:**
- **That the game uses FidelityFX at all in our runs is the host's doing.** WinMac's loader patches the game's picker of the upscaler to return 7 (FidelityFX) and patches the render scale to 0.5833 (`winmac-loader/src/upscaler.rs`, image offsets and bytes hard-coded there). Unpatched the picker returns 6 (the game's own upscaler) unless a setting bit is set. What the console picks is not known here. The loader stays WinMac's, so this stays, but it is a choice of the host and not of the game.
- **The jitter sequence is the host's answer.** The game asks `ffxQuery` for the phase count and each offset; WinMac answers with FidelityFX's formula as it knows it (Halton 2 and 3 minus 0.5, count = 8 x scale squared, rounded up). The game jitters its projection with that and hands the negated value back.
- **The Metal formats** are those of the host's textures. The sga formats of the four textures were not read by me.
- **The meaning of the context flag bits** is from FidelityFX's public header as I remember it and as the host uses them, not from a file on this Mac.
- **The sign of jitter and of motion vectors** between FidelityFX and MetalFX: the host passes both unchanged (it has two switches to flip them, off). The headers do not settle it. The picture in play is steady, which is the only evidence.

## 2. What the host does with it now

Path: `winmac-hle/src/modules/fidelityfx/spatial.rs` `ffxDispatch` -> `winmac_gpu::external::temporal_upscale` -> `list/metal.rs` `temporal_upscale` -> stream command `K_TEMPORAL_UPSCALE` (28) -> the bridge's case in `mtl4-cmd-submit.h` (786 lines, with FSR 4 and a Metal 3 road beside the Metal 4 one).

- **Metal object:** one `MTL4FXTemporalScaler` from `newTemporalScalerWithDevice:compiler:`, kept in a static and keyed by the four formats, the two sizes and five options. A new key makes a new scaler; the old one is kept until its command buffer is done.
- **Before it:** runs clears it held back for the six textures, ends its pass, brings the depth texture to its depth form (it keeps depth textures in two forms), records a barrier, ends its open encoders.
- **Output:** the game's output texture is held as R32Uint (the game's format there is a shared-exponent one). The scaler writes a private RGBA16Float texture of the host; a compute program of the host (`mfx_finish_rgb9e5`) packs that into the game's texture, with a sharpening filter of the host's own when asked.
- **Exposure:** the game asks for automatic exposure. The host's own default is a 1x1 texture holding 1.0 (its comment: MetalFX's automatic exposure writes a black frame when the colour holds an infinite texel), and `WINMAC_METALFX_AUTO_EXPOSURE=1` gives the game's ask. **In our runs that switch is on** (corrected 24 Dec after seams151): `reverse-engineering/live-game/launch.sh` starts `play-logged.sh`, that `repro-native.sh`, that `play-main-mac.sh`, which sets `WINMAC_METALFX_AUTO_EXPOSURE` to 1 unless the caller set it (line 282, with the reason: bright skies clip without it). So the host's scaler in every drive of ours is made with automatic exposure and given no exposure texture. I had read the bridge's default and not the launcher's.
- **Numbers:** jitter, motion scale, pre-exposure, reset, depth reversed pass through, each with a guard for values that are not finite. Dynamic resolution is turned on when the flag asks or the render size is smaller than the colour texture.
- **Between frames it keeps:** the scaler (and so its history), the private output, the two exposure textures, and a file with the last key from which it makes a Metal 3 scaler in the background at the next start.
- **On a cut:** `reset` is the game's byte, or yes for a scaler just made. **On another size or format:** a new scaler, so a reset.
- **Order:** sets the scaler's `fence` to the fence its passes run by, calls `encodeToCommandBuffer:` with no encoder open, and marks that the next encoder needs a queue barrier.
- **Other:** it refuses the temporal scaler when the process has no valid code signature (its comment: the scaler's model is then not compiled and the GPU work times out). Camera values are rewritten (`normalize_camera`) for frame generation only.

**Shared with frame generation, named and left:** the K_TEMPORAL_UPSCALE case also snapshots colour, depth and motion for the interpolator (`fg_temporal_seen`, `fg-pass-capture.h`), and the camera values and frame time go only there. The wire overlay (off) hooks the same place.

## 3. What we do

Metal's temporal scaler of the Metal 4 family, made from our device. From the headers (`MTLFXTemporalScaler.h`, `MTL4FXTemporalScaler.h`, `MTL4CommandEncoder.h`):

- **Capability:** `+[MTLFXTemporalScalerDescriptor supportsMetal4FX:device]` (macOS 26). Without it the upscale stays the host's and that is counted. No chip names.
- **Making:** a descriptor with colour, depth, motion and output format, input and output width and height, `autoExposureEnabled`, and, only when the game gives one, `reactiveMaskTextureEnabled` with its format. `newTemporalScalerWithDevice:compiler:` needs an `MTL4Compiler`; we make our own from the device. It returns nil when it cannot. **The headers list no supported formats**, so nil is the only answer to "does it take this format".
- **Usage:** each texture must carry at least the scaler's `colorTextureUsage`, `depthTextureUsage`, `motionTextureUsage`, `outputTextureUsage` (read from the scaler, not known before it exists). The output must have private storage. The exposure texture, if used, is 1x1 R16Float.
- **Per frame:** the four textures, `inputContentWidth` and `Height`, `jitterOffsetX/Y`, `motionVectorScaleX/Y`, `preExposure`, `reset`, `depthReversed`, then `encodeToCommandBuffer:`.
- **It takes a command buffer, not an encoder.** So it cannot go into a list that is encoded into an open encoder, and it cannot be a pass of ours either. It is a third kind of step: **a list of its own with one command, encoded with no encoder open.** That fits one list a pass; the back end must be given the command buffer for it, which no list needs today.
- **Order.** Barriers and fence waits are methods of an encoder, and the scaler gives us none. What the headers offer is its `fence` property, described in one line ("an optional fence that you provide to synchronize your app's untracked resources"); that the scaler waits for it and updates it is my reading, not the header's words. What the header does say of a queue barrier: `beforeStages` applies "to work you encode in the current command encoder and future command encoders on the same command queue". So: an encoder in front of the scaler carries a queue barrier with device visibility (the host's last encoder, or an empty one of ours), the next encoder behind it carries one too (the host does this after any encoder not its own), and the scaler's fence is the host's for as long as the host's passes wait on fences alone. Whether the fence is needed beside the two barriers is not answered by the headers.

**What we build, and what we do not:**
- The layer reads the description itself, by FidelityFX's structure, at the import. It is handed the raw description by the host's `ffxDispatch`; it asks the host for the Metal texture of each resource.
- One scaler, remade when formats, sizes or the context flags differ from the last dispatch. Reset is the game's byte, or a scaler just made.
- Automatic exposure as the game asks. If the host's black frame shows, that is a finding to bring to you, not a reason to copy the 1.0 texture silently.
- Not built, refused and counted until a run shows them: sharpening above 0, an exposure texture, the masks, dynamic resolution.
- **Open, the one real obstacle: the output.** The game's output is held by the host as R32Uint. Either the scaler accepts a shared-exponent output format and a view of the host's texture has the usage it wants (then nothing more is needed), or it writes a texture of ours and something packs it. That something is the host's program by handle (a new line in the table of what we take, like the present pipeline) or a program of ours (shader work). A bounded GPU test answers the first; I ask you which of the other two if it fails.

## 4. How it is proven

- **Do equal inputs give equal bytes?** The headers do not say. It can be measured in one bounded test: two scalers from one descriptor, the same eight small synthetic frames into both from the first frame on, outputs compared by bytes; and one scaler run twice with reset between. I do not run GPU tests, so this one is yours. The answer decides the mode below.
- **The inputs in the game are equal by construction** if both scalers read the same textures at the same place in the same command buffer: no copy stands between. What can differ is the numbers and the choice of textures. So at every frame, exactly, on the CPU: the layer's reading of the description (seven textures, sizes, jitter, scale, reset, flags) against the operands the host recorded for its own command. These are two readings of the same structure, which is the point.
- **The picture, at compare:** the host upscales as today; ours runs at the same place from the first dispatch of the run into a scratch texture of ours (27 MB), and is compared with the host's private RGBA16Float output before its pack. For that the host must run with automatic exposure too, or the two are not asked the same thing. If the test says equal bytes: compared by bytes at every frame, any difference is our mistake. If not: by a bound taken from that same test (largest difference of a channel between two scalers on equal input, and the count of texels above it), stated as a bound and not as equality, plus the answer run seen by a person.
- **Both scalers must start together.** A scaler remade on one side only (a key the two sides judge differently) ends the comparison for that run and is counted as such; it is not carried on.
- **At answer** nothing can be compared: the host's command is left out. What remains is the count row and the pictures of the passes behind, as with the copies.

## 5. Lines, what goes, switch and row

| Piece | Where | Lines, about |
|---|---|---|
| The description read, scaler description and per-frame values | `graphics-layer/src/translation/upscale.rs` | 110 |
| The notice: host hands the description, leaves its command out, takes our list | `graphics-layer/src/coexistence/upscale_notice.rs` | 90 |
| Switch, counts, the comparison of numbers | `graphics-layer/src/live/upscaling.rs` | 110 |
| The list's one command, native encoder with the scaler kept | `graphics-layer/metal/src/upscale.rs`, `native/metal4_upscale.{h,m}` | 200 |
| Tests without GPU; the bounded GPU test of part 4 | beside each | 250 (checks) |
| WinMac patch: hook in `ffxDispatch`, stream command, bridge case, host answers | recorder | 130, and the ABI word goes up |

**Of the host's, no longer run with the switch at answer:** the K_TEMPORAL_UPSCALE case (786 lines), `mfx_descriptor`, the scaler cache and prewarm, the private output and exposure textures, the finish and clamp programs (about 400 lines of `metal-bridge.sh`), `temporal_upscale` in `list/metal.rs` and `stream.rs` (about 130), `TemporalUpscale` in `external.rs`. They are WinMac's files and frame generation leans on some, so they are deleted there when its graphics go, not by this piece. **Still the host's after it:** the five imports themselves and the jitter answers (HLE), the loader's patches of the picker and the scale, the textures, the order of submission.

**Switch:** `upscale_made_by_the_layer`, `compare` then `answer`. **Row:** one, of the same name: dispatches seen, numbers equal or which differ, pictures compared and their result, lists given, lists the host ran, left to the host by reason in the text of one count.
**What deletes them:** the compare mode and the comparison of numbers go after one sound answer run (about 80 of the lines above). The notice, the switch and the row go when the layer answers the FidelityFX imports itself and the four textures are its own: then there is no host command to leave out and nothing to ask.

**New leaning on WinMac, for the README table:** the hook in `ffxDispatch` and the Metal textures of the six resources (replaced by our own textures and our own answer to the imports); the command buffer handed to the back end (replaced by our own queue); possibly the pack program (part 3).

## Not known
- The caller, and so the exact place in the frame.
- Whether the scaler takes the output format the game has, and what usage it wants.
- Whether equal inputs give equal bytes.
- Whether the fence is needed beside queue barriers.
- Whether automatic exposure gives the black frame the host's comment describes.
- The sign conventions (taken from the host's defaults).
- What the unpatched game would pick as its upscaler.

## Measured (gpu_upscale, this Mac, 24 Dec 2026, 102 command buffers, 1.6 s)
- Equal inputs give equal bytes: a second scaler and the same scaler after a reset, 8 of 8 frames each. So the comparison in the game is exact.
- Output formats RGBA16Float, RGB9E5Float, RG11B10Float, RGB10A2Unorm, RGBA8Unorm and R32Uint: a scaler is made for each, usage 0x7. Depth formats 252, 260 and 55: usage 0x1. Colour and motion: usage 0x1.
- An R32Uint texture seen as RGB9E5Float is written and equals a real texture of that format: no pack program is needed.
- Order in one command buffer: with nothing between, 0 of 8 frames equal (the control); with queue barriers 8 of 8; with a fence alone 8 of 8.

## Built (24 Dec 2026; in the game at answer since seams156)
What stands, where it differs from parts 3 to 5:
- **Entry at the import, not a notice.** The layer finds the slots of `ffxCreateContext` and `ffxDispatch` by name and stands in them (`graphics-layer/src/live/upscaling.rs`); the host's functions are called from there. So there is no `coexistence/upscale_notice.rs` and no hook in the host's `ffxDispatch`. The host's half is `UpscaleHost` (`graphics-layer/src/pass/upscale_host.rs`): the four textures, and the place in the order.
- **Exposure:** what the game asks (changed 24 Dec after seams151, where the two pictures differed in nothing but this: the host's scaler found the exposure, ours had the 1.0 texel; largest difference of a channel 1035.5). The flag 0x20 of the game's upscaler (automatic exposure in FidelityFX's public header, as I remember it and as the host reads it; the header is not on this Mac) makes the scaler find the exposure; without the flag and without a texture it is given a texel of 1.0; an exposure texture stays refused and counted. A scaler is made for one of the two, so another flag means another scaler. No switch of the host's is copied.
- **Order:** an empty encoder with a queue barrier of device visibility in front of the scaler and one behind. No fence of the host's.
- **Output at answer:** the game's texture through an RGB9E5Float view. No pack program.
- **Compare (deleted 24 Dec):** by bytes against the host's private output, each upscale until 600 were equal, then one in 64. seams149 and seams151 differed (the exposure, above); seams153 compared 606 of 1,001 upscales, all equal (53 had a comparison in flight, 342 were past the first 600 and not asked); seams156 ran at answer, 976 upscales, none refused. The compare mode, its scratch and reading, the host's record of what its scaler was given and the texts of the first difference are gone with patch 0078.
- **Left to the host and counted:** as part 3 lists, and besides a flag of the upscale and a pre-exposure other than 1.
- **Test** (`gpu_upscale`, cut down from the trial): the layer's encoder, in one command buffer a frame with the inputs written in front and the output read behind and no order but its own, gives over eight frames the bytes of the scaler alone on a road where every step is waited for; into a texture of words seen as RGB9E5Float; once with the exposure found by the scaler and once with an exposure of one. What the trial found before (formats and usages the scaler takes, a fence or queue barriers against nothing between, the host's pack against the scaler's own shared-exponent write: at most one step of the texel) is in the runs of 24 Dec and no longer in code.
