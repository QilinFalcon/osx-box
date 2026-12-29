# The end of the frame: present, upscaler, frame token

Read by an agent (B) on 2026-12-24 from the one build, WinMac's sources and the macOS 27.3 headers. Static reading; rules not yet confirmed by `seams check`.

# First reading

## 1. The title's side

| Step | Function (this build) | What it is given | Discovery |
|---|---|---|---|
| End of frame | 0x1424846D0, one caller at 0x140C9E5FE | back buffer goes to state 0x116, recording taken, joined, then present | no rule |
| Hand over the picture | 0x140CD7320, one caller at 0x140CD72E2 | `(textures[], kinds[], count, r9, callback value, flag)`; fills the static type 2 packet at 0x1475E0DD8 | no rule |
| Per plane in the packet | (same) | D3D12 resource from texture +0x20, kind, width from +0x38, height from +0x3A; room for two planes | no rule |
| Rest of the packet | (same) | frame time in microseconds, mode byte, frame token id | no rule |
| Wait for the last present | semaphore 0x1475E0E78, inside 0x140CD7320 | one present in flight at a time | no rule |
| Reach the display | submit thread 0x142481E90 | calls PresentX, Signal, WaitFrameEventX | no rule |
| Start the next frame | 0x1424844D0 / 0x142484180 queue a type 3 packet; 0x1424845B0 waits; 0x14247AB10 sets the interval | frame token; present clears it | no rule |
| Upscaler | `ffxDispatch`, imported from `amd_fidelityfx_loader_xbox.dll`; one thunk 0x145F3FFB0, one call site 0x1428F03DB | list, then colour, depth, motion, exposure, reactive, transparency, output; jitter, motion scale, sizes, sharpening, frame time, pre-exposure, reset, camera | no rule |

- **Discovery has nothing for the end of the frame.** `graphics-layer/sga.description` has 1210 lines and no rule for present, the frame token, the submit ring or the FidelityFX call; its only queue rules are `queue_wait`, `queue_signal` and the context methods.
- **Missing rules:** the present entry and its packet, the present semaphore, the frame token packet, the end-of-frame function, and the `ffxDispatch` site.
- **The upscaler is not an sga function.** The title hands FidelityFX the D3D12 list of an sga context directly, so the layer does not see this work unless a rule names the site.
- **Format, colour space and HDR are not in the sga packet.** They sit in PresentX's plane parameters (72 bytes a plane, colour space at +40, 12 = HDR10), which is WinMac's reading.
- **What the title really presents in play is unknown.** The log `seams90-b-taken.log` records planes only for frame 1 (one plane, empty resource), and no run here had HDR on.
- **Sizes in that run:** render 1344x840, upscaler output 2304x1440, window layer 2412x1450.

## 2. The host's side today

| Part | Where | Required by the title or Metal | Host workaround ours should not have |
|---|---|---|---|
| Upscaling | `winmac-hle/src/modules/fidelityfx/spatial.rs` `ffxDispatch` → `winmac_gpu::external::temporal_upscale` → bridge word `K_TEMPORAL_UPSCALE` | A temporal upscale at that place in the post chain with those seven textures and numbers; its output is read by later title passes | Patches forcing the upscaler picker to type 7 and the render scale (`winmac-loader/src/upscaler.rs`, hard image offsets); guessed camera values (`normalize_camera`); the extra spatial scaler inside present |
| UI split | `composite.rs`, `fg-ui-split.h` | Only when the title hands two planes (Series S, or HDR): blend the UI plane over the scene | Recognising the UI draw by its shape for frame generation |
| Frame generation | `fg-*.h`, `mtl4-fx.h` | Nothing; the title asks for none | All of it (out of scope anyway) |
| Drawable | `metal-bridge.sh` near line 2373, `mtl4-fx.h` `present_mtl4_body_impl` | `nextDrawable`, a pass into its texture, `waitForDrawable`, commit, `signalDrawable`, present | A second display queue with its own fence; ring of 32 allocators; fit into a window of another size; FPS counter and panels in the same pass; residency patched in at six places |
| Pacing | `metal/queue.rs` `present` (present depth 1), `frame-pace.h`, `fg-spacing.h` | One present in flight (the title's own semaphore already ensures it); a frame event per display interval | Present depth switch, `WINMAC_PACE_32`, spacing correction |
| HDR | `hdr.rs`, `hdr.h` | Show the PQ plane as it is on a BT.2020 PQ layer; convert SDR planes | Nothing obvious; off in every run here |

I did not find WinMac's handling of WaitFrameEventX or ScheduleFrameEventX by name; that part is unread.

## 3. Our own path, Metal 4 only

All of these are in the macOS 27.3 SDK headers:

- **Layer:** `CAMetalLayer` with device, pixel format, `drawableSize` and `colorspace`. Its `residencySet` (macOS 26) is added to our queue once, which replaces the host's per-buffer residency patching.
- **Queue:** one `MTL4CommandQueue` for lists and present, so order comes from one queue, as in the title's ring. Per frame: `nextDrawable`, our list, `waitForDrawable:`, `commit:`, `signalDrawable:`, `[drawable present]`.
- **MetalFX:** `MTLFXTemporalScalerDescriptor` with `newTemporalScalerWithDevice:compiler:` gives an `MTL4FXTemporalScaler`, encoded with `encodeToCommandBuffer:`; its `fence` property orders it against our passes.
- **Asked by capability:** `+supportsMetal4FX:` and `supportedInputContentMinScaleForDevice:` / `MaxScale`. No chip names.
- **Not checked yet:** the Apple9 rows of the feature tables for the layer formats, and how to ask for HDR headroom. Both belong in `docs/graphics-layer/hardware.md` before code.

## 4. Smallest first step

**Our list draws the title's finished picture into the drawable; the host keeps `nextDrawable`, wait, commit, signal and its upscaler.**

- **Interface:** a small one of ours in `seams` (proposal commit, like `pass/host.rs`). At present the host gives the finished picture's texture, the drawable's texture, the fitted viewport and its present pipeline by handle. It takes back one recorded list.
- **List:** one render pass on the drawable (clear when fitted, else don't-care), viewport and scissor, the host's pipeline, the picture in the fragment argument table at index 0, one draw of 3 vertices. `seams-metal4`'s pass encoder already has these commands.
- **Why not a plain copy:** the bridge never sets `framebufferOnly` to NO, and 2304x1440 does not match the 2412x1450 drawable.
- **No shader work:** the pipeline is the host's, as with rectangles. This is a new dependency on WinMac; the README must say that a present program of ours replaces it once shader work is allowed.
- **Comparison before it is shown:** in compare mode our list renders into an off-screen texture of the drawable's format and size, while the host presents as today with counter and panels off. Both are compared by bytes over a bounded number of frames. Same pipeline, source and viewport, so any difference is our mistake. Only then does answer mode put ours on the drawable.
- **WinMac side:** patch 0040 — call the interface in `present_mtl4_body_impl` and skip its own picture draw in answer mode. I will ask you for the ABI words before writing it.
- **Not in step one:** our own queue and drawable, pacing, the two-plane blend, HDR, MetalFX of our own. Those need the discovery rules from section 1 first.

## Unproven
- Every address is from the one build.
- The plane layout and colour space offsets are WinMac's reading.
- Reading the list for `ffxDispatch` from the context is my reading of a short stretch of code before the call site.
- Whether later title passes draw the UI over the upscaler's output before present is taken from the pass names in `docs/graphics-interface/passes.md`, not checked.

# Second reading: rules and step two

## 1. Discovery rules for the end of the frame

Three functions are reached from no code the description knows (their callers are title code), so they need key lines. The rest is reached from them.

**For `answer_key_more.h`:**
```
// The end of the frame (present, frame token, upscaler). Reached from no code the description knows.
  {"frame_end", 0x024846D0, 0},
  {"frame_start", 0x02484180, 0},
  {"upscale_record", 0x028EF700, 0},
```

**For `authoring/structure.rs`, constants:**
```
const FRAME_END: CodeOfKind = CodeOfKind::Function("frame_end");
const PRESENT_HAND_OVER: CodeOfKind = CodeOfKind::Function("present_hand_over");
const PRESENT_QUEUE: CodeOfKind = CodeOfKind::Function("present_queue");
const FRAME_START: CodeOfKind = CodeOfKind::Function("frame_start");
const FRAME_TOKEN_QUEUE: CodeOfKind = CodeOfKind::Function("frame_token_queue");
const UPSCALE_RECORD: CodeOfKind = CodeOfKind::Function("upscale_record");
```

**Reached rules:**
```
// The end of a frame opens the context's list, asks state 0x116 for each back buffer, joins the lists, hands the picture over.
reached("list_open_reached_from_frame_end", FRAME_END, 0, Scope::Only(Graphics)),
reached("state_request_reached_from_frame_end", FRAME_END, 1, Scope::Only(Graphics)),
reached("resolve_first_use_reached_from_frame_end", FRAME_END, 6, Scope::Only(Graphics)),
reached("present_hand_over", FRAME_END, 11, Scope::Only(Graphics)),
reached("present_queue", PRESENT_HAND_OVER, 0, Scope::Only(Graphics)),
reached("submit_work_add", PRESENT_QUEUE, 1, Scope::Only(Graphics)),
// The frame token packet goes in through the same entrance.
reached("frame_token_queue", FRAME_START, 8, Scope::Only(Graphics)),
reached("submit_work_add_reached_from_frame_token_queue", FRAME_TOKEN_QUEUE, 0, Scope::Only(Graphics)),
// The upscaler: opens the list if there is none, then jumps through the import of ffxDispatch.
reached("list_open_reached_from_upscale_record", UPSCALE_RECORD, 32, Scope::Only(Graphics)),
reached("upscaler_dispatch_import", UPSCALE_RECORD, 34, Scope::Only(Graphics)),
```
Three of these name code the description already has (`list_open`, `state_request`, `resolve_first_use`). Like `memory_free`, the layer should trust `frame_end` only where they agree.

**Witnessed rules, each wrapped in `only(Graphics, ...)`:**
```
// present_queue(textures[], colour_spaces[], count, fence object, fence value, release flag)
witnessed("present_semaphore", PRESENT_QUEUE, 9, ReferencedData),
witnessed("frame_token_id", PRESENT_QUEUE, 63, ReferencedData),
witnessed("frame_timing_records", PRESENT_QUEUE, 64, ReferencedData),
witnessed("frame_timing_record_mask", PRESENT_QUEUE, 71, Immediate),
witnessed("frame_timing_record_rate", PRESENT_QUEUE, 75, MemoryDisplacement),
witnessed("present_packet", PRESENT_QUEUE, 67, ReferencedData),
witnessed("present_packet_kind", PRESENT_QUEUE, 67, Immediate),
witnessed("present_packet_frame_time", PRESENT_QUEUE, 85, ReferencedData),
witnessed("present_packet_plane_count", PRESENT_QUEUE, 94, ReferencedData),
witnessed("present_packet_release_flag", PRESENT_QUEUE, 93, ReferencedData),
witnessed("present_packet_frame_id", PRESENT_QUEUE, 95, ReferencedData),
witnessed("present_packet_first_plane_height", PRESENT_QUEUE, 97, ReferencedData),
witnessed("present_plane_resource_before_height", PRESENT_QUEUE, 101, MemoryDisplacement),
witnessed("present_plane_colour_space_before_height", PRESENT_QUEUE, 110, MemoryDisplacement),
witnessed("present_plane_width_before_height", PRESENT_QUEUE, 104, MemoryDisplacement),
witnessed("present_plane_size", PRESENT_QUEUE, 111, Immediate),
witnessed("texture_host_resource", PRESENT_QUEUE, 100, MemoryDisplacement),
witnessed("texture_width", PRESENT_QUEUE, 103, MemoryDisplacement),
witnessed("texture_height", PRESENT_QUEUE, 106, MemoryDisplacement),
witnessed("graphics_queue", PRESENT_QUEUE, 114, ReferencedData),
witnessed("graphics_queue_fence", PRESENT_QUEUE, 116, ReferencedData),
// frame_token_queue(token)
witnessed("frame_token_packet", FRAME_TOKEN_QUEUE, 2, ReferencedData),
witnessed("frame_token_packet_kind", FRAME_TOKEN_QUEUE, 2, Immediate),
witnessed("frame_token_packet_frame_id", FRAME_TOKEN_QUEUE, 7, ReferencedData),
witnessed("frame_token_packet_token", FRAME_TOKEN_QUEUE, 8, ReferencedData),
// frame_end
witnessed("back_buffers", FRAME_END, 17, ReferencedData),
witnessed("back_buffer_index", FRAME_END, 18, ReferencedData),
witnessed("back_buffer_entry_texture", FRAME_END, 23, MemoryDisplacement),
witnessed("back_buffer_state_at_present", FRAME_END, 27, Immediate),
witnessed("overlay_plane_is_presented", FRAME_END, 30, ReferencedData),
witnessed("overlay_back_buffers", FRAME_END, 32, ReferencedData),
witnessed("colour_space_of_an_hdr_scene", FRAME_END, 82, Immediate),
// upscale_record
witnessed("context_barrier_block", UPSCALE_RECORD, 642, MemoryDisplacement),
witnessed("context_list", UPSCALE_RECORD, 646, MemoryDisplacement),
witnessed("upscaler_context_in_its_object", UPSCALE_RECORD, 653, MemoryDisplacement),
witnessed("upscaler_dispatch_list", UPSCALE_RECORD, 655, MemoryDisplacement),
```
Packet offsets are the difference of two witnessed places, for example plane count minus packet = 0x38.

**Evidence, and what changed against my first report:**
- **The "kinds" are colour spaces.** `frame_end` passes 12 for the scene when a function returns true, else 0; 12 is HDR10 in WinMac's reading of PresentX. The UI plane's value comes from a small table by a mode number.
- **One or two planes.** Two when byte 0x14A9438F4 is 1. The scene texture is `table[index]+8` from 0x14A9439A8, the UI one from 0x14A9439B8, both with index 0x14A9437B0. When that function returns true, the UI plane goes first.
- **`present_hand_over` (0x140CD72B0)** is a small wrapper: it calls `present_queue`, then returns a fence handle (value in the low 56 bits, queue index on top). `frame_end` then passes that handle to 0x142474740; that this is a wait is likely, not read.
- **The frame token packet** is type 3 at 0x1475E0E28: token at +8, frame id at +0x10.
- **`ffxDispatch`** is called as `(object + 0x128, description on the stack)`, with description +0x10 = context +0x127C8, the list. Just before, the code sets context byte +0x121A4 to 1, calls 0x144E34010 on the barrier block, and opens a list if there is none.
- **No rule form exists for "the code that jumps through import X".** That would find `upscale_record` without a key line, by the import's name; today it needs the key line.

## 2. What I had marked unread

**WinMac's frame events** are in `crates/winmac-gpu/src/frame.rs` (`set_interval`, `schedule`, `wait`, `statistics`).
- It is a wall clock started by the first interval set, one tick per interval; the token is the frame number.
- Its own comment calls it a shortcut: event offsets are ignored and the clock is not tied to presentation.
- On top sit a player frame-rate cap written into the title's own setting, and `WINMAC_FRAME_HZ`.
- The title needs: an interval it sets, a wait that ends once per interval and gives a token, and frame statistics. The free-running clock and the cap are the host's.

**What draws over the upscaler's output.** This is from a run: WinMac's frame record `local/live-game/frames/frame-001806.txt`, frame 1805, Series X profile, 24 Dec. After the post chain, in this order:

| Step | Draw | Target |
|---|---|---|
| Marker c5447aac (`finalcomposite`) | two draws of 6 vertices | 2304x1440, format 24 (10-bit) |
| Marker 944fa9d9 (`hud`) | clear, two draws of 4 vertices | its own 3840x2400 texture, format 28, with its own depth |
| Last draw of the frame | one draw of 3 vertices | back buffer, 2304x1440, format 28 (8-bit RGBA) |

- **The HUD is not drawn onto the upscaler's output.** It is composed in the last draw; the HUD texture is made readable just before it.
- **Corrected by run 25 of the layer (24 Dec):** the last draw reads the HUD's texture ALONE (one texture, 3840x2400, and two buffers). It does not read the scene: the scene is drawn into the back buffer by a pass before it (from +0x1b9efbb, one draw of three vertices), and the last draw lays the HUD over what the back buffer holds (its target is kept at the start). The line "Not shown: that the last draw also reads the 10-bit scene (likely)" below is answered: it does not.
- **There are two back buffers, used in turn**, which matches the table and index in `frame_end`.
- **The back buffer is the whole picture in SDR**, so step two needs no UI split. That is not shown for HDR; no HDR run exists.
- **Not shown:** that the last draw also reads the 10-bit scene (likely), and where in this order the upscale itself sits (the record has no line for it).

## 3. Text for `docs/graphics-layer/hardware.md`

Sources: Metal Feature Set Tables of 23 October 2026 (read as text today), macOS 27.3 SDK headers, Apple's page for `CAMetalLayer.pixelFormat`. This Mac is an M6 on macOS 27.3.1, family Apple11.

```
## With present (our own drawable, queue and upscaler)

| Feature | From | For |
|---|---|---|
| Layer formats BGRA8Unorm, BGRA8Unorm_sRGB, BGR10A2Unorm, RGB10A2Unorm, RGBA16Float | all families ("All" from Apple2 to Apple11 in the tables) | The drawable. The title's back buffer is 8-bit RGBA in SDR (seen in a run); its HDR10 plane is 10-bit PQ (WinMac's reading, no run). The layer has no RGBA8 format, so the last step into the drawable is a draw, not a copy |
| Layer formats BGRA10_XR, BGR10_XR and their sRGB forms | Apple3 | Not needed: the title gives PQ, not extended range |
| `CAMetalLayer.residencySet` | macOS 26 | Added once to our queue; the drawables are then resident without work per frame |
| `MTL4CommandQueue waitForDrawable:` / `signalDrawable:` | Metal 4 | Order between our lists and the display |
| MetalFX temporal upscaling | Apple7 | The title's upscaler call (FidelityFX's inputs) |
| MetalFX spatial upscaling | Apple3 | Not used: the title's own path is temporal |
| MetalFX for Metal 4 (`newTemporalScalerWithDevice:compiler:`, `encodeToCommandBuffer:`, `fence`) | macOS 26; asked with `+supportsMetal4FX:` | The same upscale in our own command buffer, ordered by a fence |
| Reactive mask usage and content offsets | macOS 27 | The title's reactive mask as it is |
| `CAMetalDisplayLink` | macOS 14 | A frame event tied to the display, for the title's frame wait |
| HDR headroom: `NSScreen.maximumPotentialExtendedDynamicRangeColorComponentValue`, layer `wantsExtendedDynamicRangeContent`, `colorspace`, `EDRMetadata` | macOS 10.15 | Whether the title is told HDR is there. Asked of the screen, not the chip |

Every row holds on Apple9 (M4). Nothing here needs Apple10 or Apple11. MetalFX frame interpolation (Apple5) and
denoised upscaling (Apple9) are in the tables and not used.
```
One conflict to note in the file: the comment in `CAMetalLayer.h` still names only the two BGRA8 formats; Apple's page lists the nine above.

## 4. Step two on one page

**Aim:** our own drawable, queue and upscaler while the host still submits its own work beside ours.

| Thing | Owner in step two | Why |
|---|---|---|
| Window and `CAMetalLayer` | host creates it and hands it over once; after that only ours configures it and calls `nextDrawable` | Two callers of `nextDrawable` on one layer cannot be ordered; the window is Wine's in any case |
| Presenting queue | one `MTL4CommandQueue`, the one the host already submits title work on, handed to us | The title orders present against its lists through one ring; two queues would need fences between host work and ours on every frame. The host's separate display queue and its fence go away |
| Present command buffer | ours: one allocator and buffer per drawable in flight | Replaces the host's ring of 32 |
| Residency | the layer's set added to the queue once, plus the set of our own resources | Replaces the host's per-buffer patching |
| Upscale | ours, at the `ffxDispatch` site, encoded into the list of ours that is open there, fence from the host for as long as it encodes neighbouring passes | The upscaler's output is read by later title passes, so it cannot move to present time |
| Pacing | the title's: its semaphore allows one present, its frame wait gives the rhythm. We answer the frame wait from the display and signal completion from the drawable | Replaces the host's wall clock, present depth and spacing fixes |
| Host panels and counter | the host draws them into a texture of its own; we blend it last, or leave them out | No host draw into our drawable |

**Order in one frame, on the title's submit thread:**
1. Frame token packet: our frame wait returns when the display link ticks.
2. The title's lists: host and ours, as today.
3. Present packet: we read the planes, sizes and colour spaces from the packet (rules in part 1).
4. `nextDrawable`, then our list draws plane or planes into it.
5. `waitForDrawable`, commit, `signalDrawable`, present.
6. The commit feedback releases the title's present semaphore.

**Needed first:** the rules of part 1 in discovery; an interface where the host gives layer, queue, compiler and a fence; a present program of our own (shader work, which waits for the user's word) or the host's pipeline for a while longer.

**Comparison before it is shown:** as in step one, ours renders off-screen beside the host's present for a bounded number of frames, compared by bytes; the upscaler's output is compared the same way against the host's MetalFX output for the same inputs.

**Open:**
- Whether the title's present semaphore is released by the submit thread right after PresentX or on a later event (not read in the submit thread's code).
- What `frame_end` waits for after the hand-over.
- Everything about HDR.


# Third reading: where the picture of the present comes from (C, 26 Dec)

Static reading of the one build, with two measured rows of the drive seams202 where said. Nothing of the layer's new code ran.

## 1. One present, one picture

- `frame_end` has one caller and is the only caller of the hand-over. Loading screens, intro video, menu and play all present the same: the back buffer `table[index]`, and a second plane (the interface) only when the two-plane byte is 1 (HDR or Series S in the first reading). **Settled 27 Dec:** the byte is a start parameter, not tied to HDR; our host sets it (`docs/engine/hdr.md`).
- The hand-over does not call the queue: it fills a packet (per plane: the object from the texture's word for its object, a colour space, width and height from the texture's description) and gives it to the submission. The queue's present method is what the layer hears.

## 2. Who makes the back buffers

- One function (0x14247AD10), called from the device's start and again when the plane count changes. It makes each back buffer with the game's ordinary texture maker: nothing handed in, size and format from three words of the game (2304 by 1440, format 28 in the run of the second reading), one level, one layer, kind 1, mode left to the library, usage "render target" (and "written by programs" when one bit of a settings word is on), and it sets the layout flag 0x8 itself: an allocation of its own.
- So `texture_create` takes the device's method +0x3F8, the object stands in the texture, and the texture is "with an allocation of its own". **Measured:** seams202 counts exactly 2 textures "with an allocation of its own, render target and written by programs", alive to the end, and no other texture with that flag.
- The row "Adopted (back buffers): a ready host resource is given" in `docs/textures/texture-memory.md` is not what this build does. The way "on a ready resource" exists in `texture_create` (it writes state 0x116); who uses it was not found, and seams202 counts no texture made that way.
- The second plane's textures are made by the same maker (0x145EB2590, called from the one above).

## 3. The chain in the layer, link by link

| Link | Where | Holds |
|---|---|---|
| the making is heard, the object and the size are kept | `live/texture_lives.rs`, `live/textures_of_the_game.rs` | yes |
| a texture of the layer's is made and said for it | `live/target_textures_of_the_layer.rs` | **was broken** (refused: not placed in memory of sga); made since 417cdfcd |
| format and usage | `translation/target_textures.rs`, `target_formats.rs` | format 28 and its sRGB form 29 have lines; made with the usage for views in another format, and for writing by programs where the game says so |
| the last pass of the frame draws into it | the pass asks the same book for its target | yes, once the texture is made |
| the present asks by the object | `platform/present.rs` (`Pictures::picture_of`) | yes; unit test `the_back_buffer_is_of_a_kind_the_layer_makes_and_the_present_gets_its_picture` |
| the window | `platform/around_the_queues.rs`: the first visible window of the process, looked for at every present until found | yes; a present before the window exists is dropped without a count |

## 4. Before the first upscaled frame

The picture presented is the same back buffer, drawn by plain passes. What those passes read:

- **The intro video** (Bink 2, decoded on the CPU; no GPU decoder is imported). Its planes are textures of format 61 (one byte a texel), up to five a set, made by the ordinary maker in memory handed in, with no work of the GPU said: textures of the layer's with bytes of the game's memory. The game opens and ends its lock of each plane once, before the first frame, and gives the decoder the addresses. After each decoded frame it calls one function (0x14532F140) that flushes the cache lines of the planes of the set decoded into, and nothing else: no lock, no copy. The layer hears that function (`graphics-layer/src/live/video_planes_written.rs`) and brings the planes again. Without it the video stands still at what the memory held at the start.
- A second way exists in the player (a byte says the decoder's planes are not in textures); then the function flushes nothing. How the picture reaches a texture then was not read.
- **Panels and glyphs of the interface**: the game fills such textures from plain memory of the CPU with its copy function (624 copies of that form in the drive seams202). Where the target is a texture with bytes of the game's memory, the layer refuses the copy today (`docs/textures/texture-loading.md` 7.20). Open, the streamed textures' to close.
