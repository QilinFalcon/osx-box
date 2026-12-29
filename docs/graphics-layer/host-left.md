# What the host still does for a frame of graphics

Written 24 Dec 2026 by the lead, for splitting the work after the module "argument tables
and heap" (E), C's textures and A's targets, clears, copies and present. One line for each
thing WinMac's graphics code (`~/Downloads/winmac-recorder`, `crates/winmac-gpu`, 217,000
lines, and the native bridge `tools/macos/metal-bridge.sh`, 9,900 lines) still does for a
frame once those three are in. "Read" means read in the source for this page; "named" means
taken from the file's own first lines and from what the layer calls, not read whole.

What stays WinMac's by the user's word and is not on this page: the shader translation
(`winmac-shader`, and what makes a Metal function from a translated program), the loader,
and the answers to the Xbox system calls.

## The list

| # | What | Where in the host | What it does for a frame | Who takes it | State |
|---|---|---|---|---|---|
| 1 | The device and the native side | `tools/macos/metal-bridge.sh` (one file of Objective-C, 40 entries, ABI 74), `metal/bridge.rs`, `metal/mod.rs` | owns `MTLDevice`, the one MTL4 queue, allocators, argument tables, the drawable's layer, and calls our encoders. Our own native code already runs inside it (`metal4/native/*.m`) | lead: the base. A native host of ours; the GPU tests' host (`metal4/native/test_host*`) is its beginning | named |
| 2 | Residency | bridge (`residency`, one `MTLResidencySet` for everything, committed at each submit; read) | every buffer and texture it makes is added to one set attached to the queue; that is why nothing of ours has asked for residency by itself so far | lead: the base, with memory | read |
| 3 | The order of a frame | `metal/queue.rs` (read: its head), `metal/stream.rs`, `list/metal.rs` (5,400 lines: segments, pins, waiting clears, the open pass), `queue.rs`, `hold.rs` | one stream for each list object of the game; a segment becomes a command buffer; submitted to the one queue in the game's order; fences, bottom-of-pipe writes and query values paid when a serial has run; addresses resolved again at submission (`Fix`) | lead: the base. The layer has the lists; what is missing is the order between them, the fences the game waits on, and the commit | named, `stream.rs` read in part |
| 4 | The game's memory for the GPU | `metal/memory.rs` (3,900: wraps over the game's memory, `translate`, the grave), `alias*.rs`, `physical_runs.rs`, `pager.rs`, `native_metal.rs` | makes Metal buffers over the game's pages without a copy, answers "where is this address for the GPU", buries what is gone for 4 frames (`GRAVE_FRAMES`, read) unless a list pins it | lead: the base. The layer has two books already (commits, mappings: D); what is the host's is making the buffers over the pages and following the game's mapping calls | read in part |
| 5 | Buffers the host allocated itself | `resource.rs` (`buffer_bytes`, read), `shadow.rs`, `watch.rs` | a buffer resource the game makes through the device has memory of the host's, not of the game's commits; seams202: 2.95 million draws stopped by a view "in no memory of the layer's" are these. `shadow.rs` and `watch.rs` are for the D3D12 host path (copies of the game's memory, page guards); whether the Metal path still runs any of it for a frame is **not read** | lead: with the base's memory; until then one question for the address (see below) | read in part |
| 6 | Pipelines | `pipeline.rs`, `pipeline/*.rs`, `shader_cache.rs`, `shader_replace.rs`, crates `winmac-shader`, `winmac-pipeline` | translation (stays), then: the Metal library, the pipeline state with depth-stencil, raster and blend state, variants by target formats, the layout a stage's bytes have (`LaidOutStage`), programs it replaces by its own (`shader_replace`: ray tracing and its fill light) | lead: "pipelines from translated functions". The state beside the shader is A's (depth-stencil states by handle are in, 0105) | named |
| 7 | The heap of views and its entries | `descriptor.rs`, `descriptor/metal.rs` (6,300), `descriptor/host.rs`, `bindless.rs` | nothing for a list of ours since 24 Dec (README, "The heap of views of the layer"; WinMac patch 0111 deletes its staging for our lists and its answering of streamed textures). The translation's contract stays (24-byte entries, the strides, the null buffers, the table of pages). The host's own heap serves only the lists the host records itself | lead: in code, nothing run | read |
| 8 | Textures of the game | `resource.rs`, `texture.rs`, `metal/texture.rs` (5,200), `tile_plan.rs`, `mips.rs`, `metal/mipcard.rs`, `texback.rs` | makes a Metal texture the first time a view names it, uploads and untiles, keeps a depth texture in two forms and copies between them at each use, copies a texture a program wrote back into the game's memory (`texback`) | C: streamed. A: targets, textures programs write, the rest. What neither has when E is done is listed below | read in part |
| 9 | The list methods of D3D12 | `list.rs`, `draw.rs` (6,300), `indirect.rs` | what the game's sga calls when a pass is not the layer's | gone with the last pass; A and C by pass (rectangles C) | named |
| 10 | Present, pacing | `metal/governor.rs`, bridge `Present`, `Layer`, `Panel`, `HdrDisplay` | the drawable, the display's queue, pacing | A (present is answered by the layer; the drawable and pacing are the host's) | named |
| 11 | Upscaling and frame generation | the answer to the game's FidelityFX import; `tools/metal/fg-*`, `fsr4` | upscale is answered by the layer (`upscale_made_by_the_layer`); frame generation is the host's whole | nobody yet: the host's until ours exists (docs/todo.md). To be given out | not read |
| 12 | Ray tracing | `rt.rs`, `metal/rt.rs` (2,600), `ambient_estimate*.rs` (the fill light with `RAYS=0`), `shader_replace.rs` | acceleration structures, the programs it replaces | last (docs/goal.md): the host's until then; the layer must not break it | not read |
| 13 | Samplers, occlusion counts, clears, copies, upscale notices | rows of `PassHost` in README.md | already the layer's with the host only passing on; each row there says its end | A, C, lead as in the README | in the README |
| 14 | Recording, replay, profiles | `replay/*`, `capture.rs`, `profile/*` | not part of a frame | nobody: not carried over | named |

`host.rs` (8,400 lines), `xbox-host/*.rs` and `draw.rs`'s other half are the D3D12 host path ("one
D3D12 device and direct queue"); with `WINMAC_GPU=metal` they are not in a frame. Not read
beyond their first lines.

## What E found in the host that the split has to know

1. **Staging does work beside the bytes** (`list/metal/bindings.rs::arguments_into`, read). For
   every slot of a table a stage reads it: mirrors the slot into the host's heap if its record
   changed; notes a use of a depth texture's form, which records a copy between the two forms
   when the other is newer (`pending_twin_uses`, `use_depth_twin`); notes a texture a program
   writes that must be copied back to the game's memory (`texbacks_wanted`); pins what the
   bytes name into the open segment. For a program that takes views by number it does none of
   this for the slots the program reaches: it knows only the tables' slots.
   No list of ours calls it since 24 Dec (`stage_arguments` is deleted). So: depth in two forms must be over
   (C's and A's depth textures in one form), and a texture written by a program whose bytes
   the game reads back needs a copy of ours (A: "textures programs write"). Neither is the
   heap's; both must be in before the first launch.
2. **Locks** (`descriptor/metal.rs::mirror`, read). The host mirrors on the game's thread at
   the making of a record already (`record_as` calls `mirror`), under a read lock of memory
   being built, one lock of 256 by slot, and a read lock of its view table. Nothing of the
   layer is called under them today.
3. **Life** (`metal/memory.rs::bury`, read). An object the host lets go waits 4 frames before
   its release unless a segment pins it, then until the segment has run. Lists of ours pin
   nothing there. For our own objects the rule has to be ours: released after the last list
   that could name it has been committed and has run (`finished_up_to`).
4. **The stride word** (`descriptor/host.rs::view_stride`, `view_kind`, read): of the view's
   description alone, whether or not a resource stands behind it. Constants: 4. A buffer
   view: the element's size (raw 4, a structure's size, else the format's; at least 1), with
   bits for a typed view of whole numbers. Anything else: 0, "no buffer here".
5. **Entries written late** (`descriptor/metal.rs::set_slot`, read). The host writes some
   entries of its heap not with the CPU but in the queue's order (`LATE`), and a slot that has
   one waiting takes every later write the same way. Its heap as the CPU reads it can
   therefore be of an earlier record than its key says. This is the likely reason for the
   rows "address differs" on the same record in seams202 (two addresses 0x900 apart): it was
   not proved, since nothing may run now, and the check that showed it is deleted with E.

## What nobody has yet, by this list

- Frame generation (11) and the drawable with pacing (10).
- The fences the game waits on and the values it reads back when a serial has run (3).
- Buffers whose memory the host allocated (5).
- `texback`: a program's writes into a texture the game then reads on the CPU (8, 1 above).
- Which of `shadow.rs` and `watch.rs` still runs in a Metal frame (5): to be read first by
  whoever takes memory.

## Left unreachable by WinMac patch 0115 (A, 24 Dec)

Not swept; nothing reaches these once the patch is in.

| What | Where in the host | Why nothing reaches it |
|---|---|---|
| The compute step that copies rectangle vertices with a fourth (`K_EXPAND_RECTS_INDIRECT`, its kernel source, `expand_rects_pipeline`, `rect_expanded_next`) | `tools/macos/metal-bridge.sh`, `tools/metal/bridge/mtl4-cmd-submit.h`, `arm64-wine.h` | the recording side no longer has the command |
| `keep::draws_are_asked_for`, `MetalPipeline::has_wire_overlay` as a reason to keep a pipeline from the layer | `list/metal/keep.rs`, `pipeline/metal.rs` | the rule that asked (`host_draws_it_itself`) is deleted |
| Bridge kind 3 for a pipeline with a vertex layout | `make_graphics` in the bridge | the host asks for no such pipeline; kind 3 without a layout goes with the layer's pipeline from `rectangle_stages` |
