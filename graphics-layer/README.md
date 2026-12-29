# seams

**The goal, the architecture that must hold and the rules are in [`../GOAL.md`](../GOAL.md).
Read it first, and again before every design decision.**

A layer that takes over `rage::sga` at seams it finds by itself. Nothing about the game image is
written down in this folder: no address, no table position, no structure offset, no size.

**Two numbers, kept at every commit** (the goal is a small layer that owes WinMac nothing but
its shader translation):
- rows left in the table "What we take from WinMac, and what replaces each": **20** (at the end 2: the shader translation, and the row "not graphics", which stays
  WinMac's by the user's word of 24 Dec and gets no work);
- lines of code without tests, comments and checks: **47,331** (`node count-lines.js` in this
  folder; the script says what it leaves out; the checks it leaves out are 0 lines more).

**Rule since 24 Dec:** no switch, row of a report or result word of the check is added without
the line that says what deletes it (the table "Checks added for the gate and for description"
below is that line for what stood before the rule).

**No switches (since 24 Dec, the last step before the first run on the layer alone):** the
layer has one behaviour. Every seam it has code for (`live/routing.rs`, `ROUTABLES`) is
installed and routed, every part that hears the game without a seam is turned on, and
whatever of it cannot be ends the start with its name (`LoaderInstallError`); the game is
then not run. There is no list of switches, no mode (`pass`, `compare`, `answer`) and no
counting of calls per seam. Where a section below still names a switch or a mode, it tells
how a result was reached at the time, not something that can be asked for.

## Status

| Module | State | Commit or tag | Open |
|---|---|---|---|
| Discovery, take-over core (242 seams found; only those the layer has code for are installed, and every one of them must be) | live, every run | `seams-compute-verified` | 4 indirect draw functions ambiguous, left to the game |
| Refusal without the host's Metal 4 path | live (run seams11) | same | |
| Compute: dispatch (pipeline, counts) | equal live | same | |
| Compute: bound arguments (tables, root buffers, constants) | equal live | same | no program with root buffers ran in these scenes |
| Compute: table content (layout, slots, records) | equal live | same | our own fill (answering) not written |
| Compute: argument words from sga state | equal live | same | the other bytes are the host's |
| Compute: the dispatch recorded by the layer when the host offered it | **removed 24 Dec with the replay code** (the tag keeps it); before that: answering live (run seams17) | same | the game's flush still sends its state through D3D12, and its Dispatch call is the moment of the offer |
| Compute: views to heap entries | not written | | needs sga's view makers taken over, and the Metal resource of an sga resource from the host |
| Compute: dispatch with counts in a record (indirect), argument bytes by the layer at the host's offer | **removed 24 Dec with the replay code** (the tag keeps it); before that: answering live (run seams21) | `seams-compute-indirect-verified` | the host still runs the record itself (it bounds the counts on the GPU); the layer checks it and gives the argument bytes |
| Compute: all four dispatch functions as code of ours (opening, callback, flush, gathered barriers, dispatch on the host's list) | **removed 24 Dec with the replay code** (the tag keeps it); before that: answering live (runs seams26 to seams30) | `seams-own-dispatch-barriers-verified` (WinMac `4b991db`) | a new table is still handed out and filled by the game's two functions for it, and a list is opened by the game's; none of the three is the list's |
| Compute: copies | not written | | |
| Render: the draw itself (pipeline, call) for three draw functions | equal live (run seams22) | `seams-draws-compared-verified` | `draw_a`, the indirect draws and the mesh indirect draws are not watched yet |
| Render: bound arguments and argument words of a draw, stage by stage | equal live (run seams22) | same | |
| Render: a mesh draw recorded by the layer at the host's offer | **removed 24 Dec with the replay code** (the tag keeps it); before that: answering live (run seams23) | `seams-mesh-draws-verified` | the pass, pipeline and fixed state around it are the host's; the game's function still runs |
| Render: every draw function watched (10: vertices, indexed, mesh, from one record in a buffer or in the shared buffer) | equal live (run seams25) | `seams-all-draws-verified` (WinMac `3b78725`) | |
| Render: the arguments of every draw by the layer at the host's offer (5.8 million in run seams25) | **removed 24 Dec with the replay code** (the tag keeps it); before that: answering live (run seams25) | same | for all but direct mesh draws the host still draws after the layer's list, with its own index and record buffers |
| Discovery: the two pairs of indirect draw functions with one code | located as sets | same | which of a pair draws vertices and which indices is read from the function itself when its seam is routed (`render/record_signatures.rs`): each hands its list a command signature, and the game makes the two signatures where it starts its device (`device_start`), each from a description that says how long a record is (16 bytes for vertices, 20 with indices). Eight fields of `sga.description` hold the four signatures handed on, the two made and their two descriptions; a build that describes its records otherwise, or a function with a signature of neither kind, is not routed (`NotWatched::RecordKind`, named in the report of the routing). Nothing relies on the names or on the order of the signatures, and nothing is learnt from the host |
| Resources, views, sga's state per part, copies and clears read from sga (`resources/`) | offline only: unit tests, and every place read from the real executable through the committed description (ignored tests, native and Rosetta) | merged from `seams-resources`; its witness rules are in `authoring/structure.rs`, no tag | never compared in the running game |
| A render pass encoded by the Metal 4 back end (`metal4/`: pass encoder, targets, picture tests) | offline: non-GPU tests here; its GPU tests were run by its author only | merged from `seams-metal4-pass`, no tag | not wired into WinMac: `metal-bridge.sh` must compile `metal4_pass_encoder.m` and `metal4_pass_targets.m`, the vertex table needs `supportAttributeStrides`, mesh draws from a record need table indices 4 and 5. Inside a render pass a barrier may wait for vertex, object and mesh work only, never fragment work: a draw that reads what an earlier draw's fragments wrote ends the pass |
| Render: what a context has bound for a draw, read by the layer (primitive, shading rate, pipeline object, root signature, depth order, index and vertex buffers, stencil reference, sample mask, blend factor, depth bounds, scissor, viewport, arguments) | equal live (run seams31: 950,010 flushes of nine draw functions equal to the calls the game's own flush made, 0 different). That comparison went with the replay code on 24 Dec; the reader is `render/draw_state.rs` (only what the context was told; unit tests), used by the passes | `seams-draw-state-reading-verified` | compared only, never answering. Not compared: 1.6 million draws where the owner's callback runs first, 0.4 million where the game looks its pipeline up by a key, 0.3 million with new targets; `draw_indirect_a` and `draw_indexed_indirect_b` never reached a comparison. After the run one sum was corrected (what a new pipeline notes to go again); that line has not run live. **This code replays the game's flush as D3D12-shaped calls; it stays only as a check of the reading, see "Design: one list per pass"** |
| **Passes as passes of the layer** (`live/render_pass.rs`, switch `render_pass`). General gate by groups since 24 Dec (not run live yet); what is verified is the first group: one colour target, no depth, first draw of vertices the program makes itself | **verified live on the full proof** (seams50-answer-key: 20,010 passes expressible and 0 not, 5,629 compared equal on the GPU where the game's pass changed its target and 0 different, 0 the check cannot see; then 10,516 passes of ours, 0 cut, 0 D3D12 entries for ours, no refused stream, picture correct). Before the proof existed: recorded and executed live (seams38: 45,016 passes; seams40 after the replay removal: about 45,000; seams41-rays with RAYS=1: 29,455; cut 0, D3D12 entries for ours 0, nothing refused). The picture cannot judge this kind (control seams39-control: about 41.5 dB, against 47 to 54 dB between sound runs); the comparison of target contents decides. One pass in 64 stays the game's | `seams-first-pass-kind-verified`, then `seams-scene-passes`, now `seams-passes-behind-barriers` (seams67: 87.1% of the draw calls and 68.4% of the passes of the last window ours, 14,410 compared, 0 different, 0 cut; the state to go back to) | every other pass is the host's, from the game's D3D12 calls: 980,727 first draws of passes of no kind in that run against 10,516 taken. Draws whose pipeline comes by a key are not taken yet |
| **Samplers of the layer** (step C of `docs/graphics-layer/argument-tables.md`; switch `sampler_make`; `live/samplers_of_the_layer.rs`, `resources/sampler.rs`, `translation/samplers.rs`, `metal4/src/sampler.rs`, `metal4/src/samplers_of_the_layer.rs`, `metal4/native/metal4_samplers.*`) | built 24 Dec, tests without a GPU pass, **not yet in a run** (needs WinMac patch 0093, bridge ABI 69) | not tagged | the three runs of the proof (see "The samplers of the layer"); two findings about the host that change the picture on purpose, so the user sees pictures before `answer` stays |
| **Argument tables and the heap of views, whole** (`docs/graphics-layer/argument-tables.md`, E.14; section "The heap of views of the layer" below; `live/heap_of_views.rs`, `live/root_buffers_in_the_heap.rs`, `live/textures_in_the_heap.rs`, `translation/view_entries.rs`, `pass/argument_bytes.rs`, `platform/frame_seconds.rs`, `metal4/src/view_heap.rs`, `metal4/src/memory_by_address.rs`, `metal4/native/metal4_heap_textures.*`, the typed views of `metal4/native/metal4_commit_buffers.*`) | built 24 Dec: every stage of a list of ours is written by the layer and reads only the layer's heaps, or its command is refused with a named reason; `PassHost::stage_arguments`, the host's staging and the checks against it are deleted in both trees (WinMac patch 0111, bridge ABI 78). Tests without a GPU pass; the bridge builds; **no GPU case run, not in a game** | not tagged | the coordinator runs `cargo test --offline --features gpu-tests --test gpu_view_heap` in `metal4` (one process, two dispatches of one thread); then what the section lists as open |
| Ray tracing | written, never run in the game: from the calls into the console's structure builder to Metal 4 structures, their memory and lives, and the addresses a tracing program is staged with (`src/rays`, `metal4/src/ray_*.rs`, `metal4/native/metal4_ray_structures.{h,m}`). It waits for the base: memory with residency, the lists of the game, the order of commits (`src/rays/base.rs`), and the structure a view names (`src/rays/live.rs`) | `seams-ray-tracing` | unit tests; one bounded GPU case (`metal4/tests/gpu_rays.rs`: the triangle kernel against the CPU bit for bit, build, trace, compact, refit) passed under Metal's debug layer on the M6. Nothing compared in the running game; nothing run on an M4 |
| Resources, copies, present | not written | | |
| Speed | not looked at until the layer is complete | | see "To profile at the end" |

Each tag names this folder's commit and, by the same name, a commit of WinMac (the tag message says which).
The WinMac side lives in `~/Downloads/winmac-recorder` (branch `caller-recorder`, local
commits, same tag name). `recorder/winmac-recorder.patch` is a backup exported at a tag.

## Design: one list per pass

Decided 24 Dec, after a review of the architecture ([`../GOAL.md`](../GOAL.md)). It replaced the
direction of `live/own_dispatch.rs` and `live/own_draw.rs`, which replayed the game's flush as
D3D12-shaped calls (`sga/list_calls.rs`) into the functions behind WinMac's D3D12 list. That
removed the calls through the list's table, not D3D12: WinMac still translated every call.
**That code is gone from both repositories** (24 Dec; see "Files: what went"): a dispatch or a
draw is ours as a command of a pass of ours, or it is the game's and WinMac's, whole.

### The flow

    game -> a seam of an sga function -> state reader -> translation -> recorder of the context -> one Metal 4 list -> host: insert here
            (takeover)                   (pass::bound)   (translation)  (own tracking)            (seams-metal4)    (pass::host)

1. **A seam** of a dispatch or draw function is entered instead of the game's function. Our code
   does what that function does before its flush (open a list, spread the noted changes, call the
   owner back: `live/games_context.rs`, compared live). It never calls the game's flush.
2. **The state reader** reads what the context has bound, by places from discovery, into
   `pass::bound` (`BoundDispatchState`, `BoundDrawState`, `BoundTargets`): sga's objects and
   numbers. It does not read or write the game's notes of what it sent to its list.
3. **Translation** turns sga values into Metal values (`translation`): primitive, index width,
   viewport, the scissor kept inside the viewport, target actions from sga states, barriers from
   states (`translation/stage_barriers.rs`, checked).
4. **The recorder**, one per context, holds one open list and what that list has set already
   (pipeline, fixed state, viewport, buffers, heaps). It records only what differs. This is the
   layer's own tracking; the game's dirty bits are not consulted. A list holds a whole pass: every
   draw between two settings of targets, or a run of dispatches.
5. **The list** is `seams_metal4::list` (compute, checked on the GPU) plus
   `seams_metal4::render_pass` (types written, words and native encoder to do). One crossing per list.
6. **The host** gets the finished list with `PassHost::insert`, at the point of its own order
   where the pass belongs.

### Who owns what

| Ours | The host's (`pass::host::PassHost`), and why |
|---|---|
| reading sga state; which pass a command belongs to; state tracking; translation of values; the list and its encoder; barriers inside a list | **pipelines**: the Metal pipeline of a pipeline object of the game, and how the bytes a stage reads its arguments from are laid out (`layout_of_stage`). The shaders are the host's translation, so that layout is too; the bytes, the heaps and every address in them are the layer's ("The heap of views of the layer"). The layout is the one piece that stays the host's until shaders are ours (GOAL, order 2) |
| | **resources and views**: the texture part of a target view, the GPU address of memory of the game, where the heaps are |
| | **order**: `insert` |
| | for checks only: what it did itself (`live/host.rs`) |

Nothing D3D12-shaped crosses this border: no root signature, no list to tell, no offer per draw.
`BoundArguments` is per parameter of an sga program; that numbering is sga's own.

### What we take from WinMac, and what replaces each

The long-term goal (docs/goal.md) is that WinMac goes away except its shader pipeline. Everything
the layer takes from it stands behind `pass::host::PassHost` (and, for checks,
`live::host`), in the layer's words. This table is the list of what is left to replace; a new
dependency on WinMac gets a row here first.

| Service (PassHost) | What WinMac does for it today | Replaced by |
|---|---|---|
| `PassHost::pipeline_of_the_layer`, `PassHost::translated_again` (`pass/host.rs`; all that is left of the trait for the host) | keeps the pipeline the layer made (`pipelines/`) with the game's pipeline object, since the game's call that makes the object arrives at it, and gives the shader translation's render pipeline once more for a pass that attaches other formats than the game named. `pipelines::{compute_pipeline, render_pipeline, layout_of_stage}` ask through the two; the formats attached come from the layer's own views (`TargetsOfThePass::attached_formats`) | our own shaders, and the layer's own keeping of a pipeline with the game's object |
| (gone, 24 Dec) the textures of targets | The textures the GPU writes are made by the layer's own library (`target_textures.rs`, `live/target_textures_of_the_layer.rs`; library entries 21 and 22) when the game makes its own, and a pass attaches them (`TextureOfATarget::attached`). `PassHost::texture_of_target`, `texture_of`, `TargetKept`, `CopyHost`, `ask_in_the_end` and the adoption of the host's textures are deleted | nothing |
| the memory of the game for lists (the row once named `keep_for_a_list`, the late addresses of `insert`) | **As it stands (24 Dec; the host side goes with the stripped host tree, no patch 0118 was cut): no list leaves an address of a record open; `keep_for_a_list`, `RecordOfTheGame`, `LateAddress` and `pass/late_addresses.rs` are deleted. Every address of a buffer (vertices, indices, the record a step of ours reads) the layer writes itself when it records, from its two books of commits and of mappings (`pass/games_memory_for_the_gpu.rs`), and a draw whose bytes lie in neither is refused and counted (`REFUSED, in no commit and no mapping the layer keeps`). One switch, `commit_buffers_of_the_layer=answer`; without it every draw that reads a buffer is refused and the pass stays the host's. The switch goes when no list of the host reads the game's memory.** History of the row: its mapping of the game's memory to Metal buffers (wraps), pinned per list, resolved at submission. Since 24 Dec, with the switch `commit_buffers_of_the_layer=answer` (WinMac patch 0072, bridge ABI 62; built, not yet in a run), the buffer over a commit of the game's is the layer's (`metal4/src/commit_buffers.rs`, `docs/graphics-layer/argument-tables.md` "D in steps", D1) and the host takes it as its wrap. The book finds a commit by walking its list: right for the nine commits a drive makes (seams146), and to be a map by address the day a road makes hundreds; what the host still gives there: the notices of commit and release, residency in its one set, and the word that the last list recorded before a release has run. D2, first half (24 Dec, WinMac patch 0075, no ABI; built, not yet in a run): the layer keeps the commits with their buffers' addresses (`pass/commits_of_the_game.rs`) and the host counts the layer's address against its own for every address a list of ours leaves open (report rows "addresses ...", "the layer gave none: ..."): **deleted** when the layer writes the address itself after a drive with none different. Two counts ride with it, each deleted when its choice is made: per commit, addresses resolved in it and whether the host's work named it (which commits stay resident; D1 costs about 3.1 GiB of wired memory in seams150 against seams151 and is not accepted as free); pairs of mappings of physical pages over the same pages (D4: one buffer a mapping, or a section). D2, second half (24 Dec, WinMac patch 0076, ABI 64; built, not yet in a run): with the switch `addresses_in_commits_by_the_layer=answer` a run writes the address of a vertex or index buffer that lies in a commit into its list itself (`Address::in_a_commit_buffer`) and neither leaves it open nor asks the host to keep the memory; what is not in a commit stays a late address. Ran in seams157 with none different, but a third kind of address was not carried: the record a step of ours reads before the pass, which is most of them (745,725 in commits still asked of the host). Carried since (no patch); the report counts written and left open by kind (vertices, indices, records of steps; `ReadAs`, a count that goes with the open address of buffers in D4a). The form of D4a is one buffer a map call of the game's (`docs/graphics-layer/argument-tables.md`, "D2 and D4 after seams157 and seams159"); it deletes the open address and `keep_for_a_list` for buffers, not for the records the host bounds (next row). D4a as built (24 Dec, WinMac patch 0083, no ABI; not yet in a run): outside the commits every open address lay in the game's 32-bit arena (seams166), which is mapped physical pages, and those are the memory of a buffer of the host's memory from the start, so the layer makes no buffer there: it hears every view of physical pages with its GPU address (`CommitsToldToTheLayer::mapped`, `unmapped`), answers the host's check for them, and with the switch `addresses_in_mappings_by_the_layer=answer` writes the address itself (`docs/graphics-layer/argument-tables.md`, "D4a as built"). **That switch is deleted** after a clean drive, with the check; then the open address of buffers and of records of steps goes. The book of sga's buffers (`buffer_lives`) is on the branch `book-of-sga-buffers`, not in main: the lists do not need it. WinMac patch 0079 (no ABI) is a count for D4b's form in the host's log line of a run, deleted with that line. **That switch is deleted**, with the host's check of the addresses, after a clean drive: then it is how the layer records. Since the same patch a commit's buffer is resident only from the first address a list of ours gets in it, or the first naming by the host's work (the host says each entering loudly in its log; report rows "commits resident"). **Deletes the switch `commit_buffers_of_the_layer` and its report row:** when the host's wraps of commits are gone from our path; the host's part goes with its wraps (D4) and its queue | our own mapping of the game's memory for the GPU (storage; item 3 of the order touches it): D1 to D5 of `docs/graphics-layer/argument-tables.md` |
| records with bounded counts | nothing since 24 Dec (the layer no longer calls it; the host side goes with the stripped host tree): the host's copy in front of a list (`keep_for_a_list` of a record, the bridge's `K_SEAMS_RECORD`) is deleted in both trees | done: every record is read by a step of the layer's own list, which writes a copy within our bounds (`translation/record_bounds.rs`), and the command runs by the copy: draws and indexed draws (`PassCommand::DrawOfAStep`), mesh threadgroups, rectangles, dispatches. A record the layer has no address for is refused and counted by reason: a draw as `DrawRefused::PlaceOfTheRecordNotKnown`, `RecordNotPlaced` or `InNoMemoryTheLayerHasAnAddressFor(Record)`, a dispatch by three rows of `compute_passes` ("left to the game: ... the record ..."). The refusals are bounds and stay; nothing here waits to be deleted |
| (gone, 24 Dec) the device's answers | Whether the GPU tests depth bounds is said by the layer's own library at its opening (`NativeLibrary::gpu_tests_depth_bounds`), and a depth-stencil state is made by its entry 23; `pass/device.rs` asks both. The two methods of `PassHost` have these as their bodies and only a host of the tests says otherwise | nothing |
| the steps object handed to the encoders of our lists (the bridge hands it over; `PassHost::runs_steps_before_a_pass` and `bounds_records_in_lists_of_dispatches` are deleted: a host of the layer runs steps, there is no other way) | nothing of its own: one object made with its device, and a list's upload bytes in memory the GPU may write | the native host of ours makes the object itself |
| `ListOfItsOwnHost::commit`, `finished_up_to` (WinMac patch 0080, no ABI change; counted by the row "lists committed" of `streamed_textures_of_the_layer`) | commits a list of ours that belongs to no list of the game's as a command buffer of its own, at once, behind what it committed before, through the stream and the submit its own texture uploads use; tells the last commit the GPU finished | our own queue and submission order, with the row `insert` |
| `SamplersOfTheHost` (`live/host.rs`; switch `sampler_make`) | one question to the shader translation, asked once (`programs_read_samplers`): below which count a program clamps an index into the heap of samplers (2,048), and whether the programs add the bias of an entry themselves. The samplers and the memory of the heap are made by the layer's own library (entry 19 and entry 10; `metal4/src/library_memory.rs`); the host's bridge entry 37 goes with WinMac patch 0116 | the question stays, as the shader translation's word (as `layout_of_stage` does) |
| `ViewsOfTheHost` (`live/host.rs`) | Three questions to the shader translation, each asked once: `programs_read_views` (below which count a program clamps a heap index, and the two slots it reads where a stride word says "no buffer here"), `programs_read_memory` (the form of the table of pages), `bits_of_the_stride_word`. The game's calls that make and copy records arrive at the layer's own device (`platform/view_records.rs`), which tells the heap of views inside the call. Memory, textures of nothing and typed views are the layer's own library's (entries 10, 17, 18; the bridge entries `seams_heap_texture` and `seams_typed_view` go with WinMac patch 0116) | The three questions stay with the translation, as does `layout_of_stage` for a stage. The place of a table is asked of the layer's own heap of records (`platform/record_heap_object.rs`) |
| `MemoryOfTheHost` (`live/host.rs`; WinMac patch 0116) | the loader (HLE, stays WinMac's by docs/goal.md) passes on what the game did with memory, and nothing it worked out: a commit, addresses taken away, a section of physical pages taken (the layer makes the buffer, the loader maps the game's views onto its pages) and freed, a view mapped. **Until 0116 is applied nobody tells, and the book is empty** | stays while the loader is WinMac's; it is five function pointers of ours |
| `StreamedTextureMaker` (was WinMac patch 0086, bridge entry 36) | nothing any more (26 Dec, WinMac patch 0114): the layer's own native library makes streamed textures, heaps of tiles, views and staging (`metal4/native/library_streamed_textures.{h,m}`, entries 48 to 55; `seams_metal4::native_library::streamed_textures`). The start still has to hand `OneQueue::library()` to `streamed_textures_of_the_layer::turn_on`; until then nobody makes them | gone |
| `ListOfItsOwnHost::wait_until_finished`, `StreamedTextureMaker::memory_of_the_device` (WinMac patch 0112, no ABI change; counted by the rows "not brought: the device has no room for another heap" and "LEVELS NOT BROUGHT: THE COARSER VIEW STAYS, a change" of `streamed_textures_of_the_layer`) | waits on the event its queue signals behind each commit, with a bound; says what its device has allocated and the working set the system recommends; waits for a slot's GPU-ordered write before it makes an entry of ours anew | our own queue and device: the event and the two numbers are then asked of Metal by the layer itself, and the rows stay with the streamed textures |
| `platform::present::Display` (no patch of WinMac's: the base's native host stands behind it; report row `present`) | Nothing of WinMac's graphics. The game's present reaches the layer through its queue object (`platform/queue_object.rs`, +0x100); the layer reads the planes, shows the one with the most texels and has it drawn by its own program into a drawable it takes itself, as one commit of its queue (`metal4/native/metal4_present.{h,m}`, `metal4_picture_program.{h,m}`). What it is lent: the window's `CAMetalLayer`, which is WinMac's window (windows stay WinMac's, docs/goal.md), and its size | the window is not graphics and stays. The rows of the report go when a launch has shown each "not shown" row 0 over a drive, or the frame book (module 8) carries them |
| `xg_xs.dll`: `XGCreateTextureComputer` and the layout and release methods of its object (the console's library for where the mips of a texture lie in memory; no patch of ours) | answers the game's own function for the layout of a texture, which the game calls when it makes a texture and which `live/copy_pass.rs` reaches through `copy_part_place` for the rows of a texture in plain memory | stays while the game itself asks it: it is the console's library, not rendering. The layer's own call goes when the rows of a plain-memory texture of one mip and one layer are laid out by us (first byte 0, bytes of a row from the format and the width with the alignment the game uses), proved against this function in a run |
| `winmac-formats::bcpack` (the host's decoder of the console's BCPack; its checkout is named as a path in `converted_packs_trial/Cargo.toml`) | unpacks the BCPack pieces of a pack in the trial of module 7 (`graphics-layer/converted_packs_trial`, a program of its own that the layer does not see) | nothing has to: only a converter needs it, once for a pack; a converted pack is read without it. It leaves with the trial if the user decides against converting |
| the Metal bridge (`tools/metal/bridge`) that calls our encoders | owns the device, the command buffers, the argument tables, the upload memory of a list | a small native host of ours (the GPU tests' host is its beginning: `metal4/native/test_host*`) |
| check `WorkChecks::fixed_state_described` (WinMac patch 0026) | tells what it made a pipeline's depth-stencil and raster state from (the description it keeps with the pipeline) | deleted when the fixed state of taken draws is ours and the row `render_pipeline` no longer carries state beside the shaders |
| check `WorkChecks::colour_target_view` (WinMac patch 0038, bridge ABI 50) | tells what it attaches for a colour target view: pixel format and type of the Metal texture, read from the object, and the level and slices of its own attachment. Held against the layer's own description of the view (`live/comparing_target_views.rs`, report `colour_target_views`); built, not yet run | deleted when the layer makes its colour target views itself and they have compared equal; until then the host's answer is only the check of `translation/target_formats.rs` and `translation/target_views.rs`, never their source |
| the same check, with usage and storage (WinMac patch 0044, bridge ABI 51) | also tells `MTLTextureUsage` and `MTLStorageMode` of the texture it attaches, read from the object. Held against the usage and storage the layer would make the texture with, from what the game says of it (`resources/texture_origin.rs`, `translation/target_textures.rs`, `live/comparing_target_textures.rs`, report `colour_target_texture_usage_and_storage`); built, not yet run | deleted with the row above. **The layer makes no view of a host texture in between** (decided 24 Dec): making the view of another format ourselves on the host's texture would have served 354 of 76,708 target views, for a format word per colour slot, the host's base texture handed over and a word that keeps the view alive; and the host's books for frame generation know a target by its texture object, so a second object for the same target would not be found there. A view of ours comes with the texture of ours, where identity is settled by the host adopting our object |
| not graphics (docs/goal.md): loading the game's code, the Xbox system calls, input, sound, saves, windows | `winmac-loader`, `winmac-hle` on Wine | nothing: stays WinMac's (the user, 24 Dec: "HLE level stuff like controls, saves, sound, loading xbox binary stays on winmac for now"); no work and no design for it |

**The order the rows are worked in** (agreed 24 Dec, by the draws and passes each holds back
in seams76-guard, not by ease; 11.9 M draw calls while a group was proved, 9.27 M ours):
1. Records with bounded counts, made as a step of our own list. Holds back 171,407 draws
   refused as `RecordAfterStagesThatWrite` (95 % of all 179,856 refused draws) and most of
   the 48,103 passes of no group plus 4,116 passes cut where the next draw's pipeline has
   a stage that writes.
2. The work the layer does not see: `dispatch_indirect_b`, both kinds, as a seam and then
   as a pass (1,166 pieces of untold work in seams75; each ends passes the layer cannot
   order against).

Then textures and views, the memory of the game, the order of submission and the bridge:
they hold back no draw today and are the long part of the goal. Rectangles whose pipeline
reads vertex buffers (7,988 draws) are C's. The check's own share (62,998 passes at a place
not yet equal, 58,822 of a group not proved, 36,964 of the sample) goes with the check.

**Row 1, the rule (run in seams89-records-taken; `records_after_writes=answer`).** The
game's own tracking decides, not the tables.

- **Load and store, as it is held (agreed 24 Dec; WinMac patch 0047, not run):** the
  game gives the host no load or store. The host opens a pass by its targets, loads, and
  folds a whole clear that stood in front into the load. So what is compared is the
  host's state and not the game's word: for each target, "cleared to this value, or
  loaded" when the host's pass opened, against what our list says its pass starts with.
  With it a number of the host's pass: two draws of one pass of ours in two passes of the
  host are counted under a name of their own and close nothing, until it is known what
  the host does between the two.
- Size (seams89, about 317,000 passes at the taker): ours 202,082; no group 42,189 (two
  rows since be94f22: no target, first pipeline writes); group not proved 32,069; kept as
  the check's sample 38,619; no pipeline 2,458.
- State 0x6 in the game's state table (SGA-LAYER-SPEC section 2, read from the image's
  jump tables) is the state for records: stages "execute indirect", access "indirect
  argument", nothing else. It is `sga::ResourceState::READ_AS_A_RECORD`. A program writes
  a buffer in another state (0x5), and 0x6 is not among the combined read states of the
  game's rule for skipping barriers, so a change between the two always gives a barrier.
  The state is put by the renderer through the interface's change-state methods, not by
  the draw function.
- A barrier the game has gathered ends the layer's list; the pass goes on in a new list
  behind it. So a record's draw and a writing draw before it stand in one list only when
  no barrier came between them, and with the buffer in the state for records at the draw
  no draw of that list wrote it.
- A buffer this recording asked no state of: reading its record is allowed only in the
  state for records, and nothing changed its state in this recording, so it stood there
  for the whole list.
- A record in the buffer the game fills on the CPU: no stage writes there.
- **The assumption under all of it: the game follows its own rules.** The comparison of
  the passes is what tests it.
- So `RenderRun::draw` is told `WritersOfTheRecord` beside the state
  (`ReadBesideTheState`): `NoStageOfTheList` for the three cases above, and the draw is
  recorded; `NotKnown` (a buffer without a tracking record, or the rule not told):
  refused as before, `RecordAfterStagesThatWrite`; `TheBufferStandsInAnotherState`:
  refused as `RecordAfterStagesThatWriteInAnotherState`, expected never, and the report
  names the number ("another state: the game's number 0x..").
- Holes looked for and not found: writes by raw memory (the game's raw binds exist for
  read views and constants only); views picked by a computed number (still views of a
  buffer that must stand in 0x5). Least read: parts of a larger buffer, whose barriers go
  the combined way of the shared buffer; the report counts the records let follow that
  sit in such a part ("of them: in a buffer that is a part of a larger buffer"), so a
  difference could be traced there.
- The bounded copy itself is still the host's, in front of our list (`PassHost`,
  "Records"). Moving it into our list as a step of ours is the next commit, after this
  rule has had a clean run.

**Row 1, the design agreed (24 Dec; the step itself not built).** All records of a pass are copied and
bounded by a step in front of the pass's one encoder, in our own list (where the steps for
rectangles run). No cut of a pass and no load and store beyond today's. Where a pass is cut
is decided by the title's own barrier, as now: a buffer a stage writes and a buffer read as
a record are two states, the title sends a barrier between them, and a barrier gathered
between two draws ends our pass there; the records of the second half are copied in front
of it, behind that barrier.
- Today's refusal `RecordAfterStagesThatWrite` says only "an earlier draw of the pass has a
  stage that writes something, or the host does not know", because the host copies in front
  of the whole list and knows no state.
- First step, with the refusal left as it is: a count. For each record so refused, the
  state the title left its buffer in at the draw (read as a record, written, not known),
  and whether an earlier draw of the same pass has that buffer bound for writing where the
  layer can see it. The step is built if "written" and "not known" are near 0, and its
  first run is compared, not taken.
- **What the count cannot see:** a stage that writes into its record's buffer through a
  view it picks by a computed number. For that case the state rule stands alone: the layer
  then relies on the title never reading a record in the state it writes it in.

- **One read.** A step of our list reads the game's record once, at the GPU's time, in
  front of the pass (for a dispatch: in front of the run), and writes its copy into the
  list's upload bytes. The draw reads the copy and never the game's buffer, so what was
  bounded is what is drawn.
- **Over the bound draws nothing.** A record over a bound gets all counts zero and is
  counted ("records over the bound", expected 0 in every run; a number above 0 is a
  finding to look at, not a cost). It is never drawn in part: half of a senseless draw is
  no better than none, and a clamp would hide the fault. This is not the host's rule (it
  clamps each number and runs the rest, and keeps a budget over a whole command buffer);
  ours has no budget over several records of draws: many records that each make sense are
  what the game asked for. The dispatches from records of one list have one, in threads
  (the table below).
- **A pass without a target (built 24 Dec, not run; WinMac patch 0101, no ABI number).**
  The game binds no target at three places (3,025 passes a drive) and its programs write
  what the pass leaves. Such a pass is the layer's where no check is asked: a list whose
  first command says an area in place of targets (`AreaWithoutTargets`), the area ending
  where the first draw's viewport does, with the sample count the host made that draw's
  pipeline with. What it rests on and what shows it right: `docs/graphics-layer/ending-the-check.md`, d6. The
  check of pictures cannot judge it (no target).
- **A dispatch from a record (built 24 Dec, not run; WinMac patch 0096, bridge ABI 71).**
  The step stands in the run of dispatches itself, in front of its dispatch
  (`seams_metal4::list::Command::DispatchByABoundedRecord`; the kernel
  `bounded_copy_of_a_dispatch_record` in `metal4_pass_steps.m`): a barrier of the encoder,
  the kernel once, a barrier, the dispatch by the copy. So the record is read as the
  dispatches before it in the same run left it, and a run no longer ends at a dispatch
  from a record. What it rests on: `docs/graphics-layer/ending-the-check.md`, d4 (a conformant driver relies
  on the same barrier between such a write and its dispatch, and the GPU case
  `indirect_dispatches_in_a_row_each_read_the_counts_a_step_of_the_same_encoder_wrote_last`).
  The game's order does not move: the barriers the game gathered are still sent in front
  of the dispatch that arrives and still end the run. The step reads at the layer's own
  address for the record (`memory_of_the_game::addresses_for_lists`). Where the
  layer has none, the dispatch is the game's, and the report says why by three rows
  (`compute_passes`, "left to the game: ... the record ..."). The host's copy in front of
  the list, its five rows and `NotRecorded::RecordAfterADispatch` are deleted (WinMac
  stripped host tree; no patch 0118 was cut).
- **The bounds, in one marked place (`translation/record_bounds.rs`, listed under "Still
  written down"):**

  | Record | Bound | From |
  |---|---|---|
  | draw, indexed draw | vertices (indices) times instances at most 2^26 | ours, a guard: about 8 vertices for every pixel of a 3840 by 2160 target in one draw |
  | indexed draw | first index plus index count at most the indices the bound index buffer holds | derived: the buffer's length and the index size, known when the draw is recorded |
  | dispatch | the three counts multiplied at most 2^20 | ours, a guard: a kernel of 8 by 8 threads over 3840 by 2160 is 129,600 threadgroups |
  | the dispatches from records of one list | their threads together at most 2^27; a record that would pass it runs nothing and is counted apart ("beyond the budget of threads of their list", expected 0) | THE HOST'S NUMBER, taken over because it has run the game for months without a stall and without emptying a record. There it is of all indirect work of a command buffer, here of the dispatches from records of one list. It is in threads, not threadgroups: threads are what stalls the GPU, and a threadgroup is 64 of them or 1,024 |
  | mesh threadgroups | the count of the row at most 1,048,575 | Metal: the threadgroups of one mesh grid on an M4 (`docs/graphics-layer/hardware.md`); newer chips allow more, the layer is built for M4 and newer |
  
  A product is tested without overflow (by division). The two guards of ours are numbers
  nobody derived; if a run ever counts a record over one, the number is looked at, not
  the record cut.
- **What a mesh record holds (written down, not derived; `record_bounds::MESH_RECORD`):**
  its first number counts threadgroups in a row, as the one number of the mesh draw
  without a record does; the two numbers behind it are not counts. The game writes
  records of (n, 0, 0) and means n threadgroups. The first build of the copy read three
  counts multiplied and drew nothing for such a record: seams96, 53 of 253 compared passes
  at +0x111c69d judged DIFFERENT (the first since passes are compared), ours the same
  before and after, a whole region of a depth target missing; every other place 0. Nothing
  of it was taken (compare only). The host runs such a record as (n, 1, 1) behind a switch
  of its launcher (its authors found it from a picture), and by the host's copy the place
  never differed; that is where the reading comes from, and why it stands as written down.
  To derive it: read who writes the record (a program of the game: the shaders step) or
  how the game's own back end names the record to its console interface.
  The lesson for the check: the host's copy had hidden what the record means. A record
  form is a fact of the game and is compared before it is trusted, as this one was.
- **One difference to the host, counted:** the host cuts the count of a row to 65,535; the
  layer lets up to 1,048,575 through. A row between the two is drawn as it is and counted
  (`record_bounds::MESH_ROW_THE_HOST_CUTS_TO`, the host's number, for the check only; the
  bridge says on stderr "drawn N rows of mesh threadgroups above the count the layer
  watches", WinMac patch 0045). Expected 0; above 0 a DIFFERENT pass at the same place
  has its reason named.
- **For the check:** the step runs for each of our two drawings, each with its own copy,
  and a result word says "the pass's records differ between our two drawings" (compared
  on the GPU). Only when that word has answered who changes a record under a pass do
  the two drawings share one copy.
- **What left (in the layer 24 Dec; in the host with the stripped tree):** the host's bounded copy in front of our list
  (`keep_for_a_list`, the record kind of late address), for render passes and for
  dispatches. The record's address is the layer's own, as every other address of the
  game's memory in a list.
- Found beside it: `translation/rectangles.rs` allows 2^22 threadgroups in all for a mesh
  draw from a record; an M4 takes 1,048,575. C's file; to be set to the same bound.

**Read beside it, for the loading question (one build, not shown live):** a table of views
is bytes of the context's linear upload allocator, whose blocks are pages of one pool for
all contexts; a page is free again when the GPU has finished its last user, the title
counts the pages in use, and a thread that finds none waits (it does not fail). So a GPU
made slower, by the check for one, can slow every thread that needs upload memory. Whether
the streaming's uploads take their memory there is not read. The layer makes a table when
its pass holds none whose records equal what is bound: at most passes times banks more
than the title's own rule (about 6 % in seams76); reuse across passes of a context only if
the host's count without the layer shows a difference.

### WinMac's traces in `graphics-layer/`, each with the row it is deleted with

Listed 24 Dec 2026 after the user's rule "lets not inherit winmac tech debt we only need their
rdna to msl for shader" (docs/goal.md). Found by going through `pass/host.rs`, `pass/render_run`,
`pass/compute_run.rs`, `live/host.rs`, `live/compute_pass.rs`, `live/render_pass.rs` and
`metal4/src/arguments.rs`. Nothing of it is changed yet. Each is in our words, but it exists
only because WinMac does a thing its way.

| In `graphics-layer/` | Why it exists | Goes with the row |
|---|---|---|
| `ArgumentTableIndex` (resource heap 0, sampler heap 1, argument buffer 2, geometry draw 4 and 5), `HeapsOfTheLayer`, the layout rule of constants and addresses in `metal4/src/arguments.rs`, the 24-byte entry, the stride words, the table of pages (`metal4/src/memory_by_address.rs`) | the binding model of WinMac's translated shaders: a D3D12 root signature laid out as one argument buffer, two heaps indexed as D3D12 descriptor heaps, memory found by address through a table of pages | stays while the shader translation is WinMac's: it is the translation's contract, asked once (`layout_of_stage`, `programs_read_views`, `programs_read_memory`, `bits_of_the_stride_word`) |
| `RenderPipeline::completes_rectangles`, `SizesOfTheStages`, `GeometryDraw`/`GeometryDrawInfo`, `mesh_threads` for a pipeline that is no mesh pipeline of the game | WinMac draws the console's rectangle lists (and other geometry work) with an object and a mesh stage of its own making, and reads the draw's numbers in its own layout | `render_pipeline` |
| `RenderPipeline::vertex_buffer_bindings` | which buffer binding WinMac's vertex layout reads a slot of the game from | `render_pipeline` |
| `RenderPipeline::raster_sample_count` (WinMac patch 0101) | the sample count WinMac made the pipeline with, from the game's description of it; the area of a pass without a target takes it | `render_pipeline` |
| `RenderPipeline::picks_the_layer`, `memory_use_before_the_fragment_stage`, `memory_use_of_the_fragment_stage` (`MemoryUseOfStages`); `live::host` `reads_the_target`, `ReadsNotKnown` | facts of a program that only the translator knows today | stays with the shader pipeline as a question to it, in these words; not debt, but the answer comes from WinMac |
| `ViewOfTheHost` in `BoundTarget` and in the readers of views | the word the game hands a view to the host with is WinMac's D3D12 descriptor handle | `texture_of_target` |

Not WinMac's, though it may look so: the tables of views a pass makes with the game's own two
functions, and the lookup of a pipeline by key, are the game's bookkeeping, used because the
game's flush does not run for a taken draw.

#### Checks added for the gate and for description, each with what deletes it

All of these hold the layer against WinMac's own drawing or against what WinMac received, so
none outlives the host: the last of them falls with the row `insert` (step f of the order,
when no pass of a frame is WinMac's).

| Check | Where | Deleted |
|---|---|---|
| the two words "the most threads one record of a dispatch asked for" and "the most threads the dispatches from records of one list ran" (maxima kept by the kernel; the bridge says each when it has doubled, one line to stderr) | `metal4/native/metal4_pass_steps.m` (`mostThreadsOfARecord`, `mostThreadsOfAList`), WinMac patch 0096 | they check the two numbers of the bound of a dispatch (2^20 threadgroups, 2^27 threads a list) against what the game asks. Deleted when drives of the whole road have shown both maxima far below the bounds and the numbers are settled in "Still written down": the two words, their two bindings of the kernel and the bridge's two lines |
| the row "passes without a target, over the area of their first viewport" and the two reasons of draws left out "a pass without a target whose pipeline has more than one sample a pixel" (expected 0; Metal runs the fragment stage for each sample there) and "a pass without a target whose first viewport names no area of at most 16,384 a side" (expected 0) | `live/render_pass.rs` | the first with the report of passes taken (the row `insert`); the second with its refusal, when it is known what the console does at several samples; the third with its refusal, when a drive of the whole road has shown 0 and the three places are described: then such a viewport is an error of the run, not a pass left |
| the row "depth-stencil states made for the layer, one for each different description" (small by nature; states stand as long as the device and are never given back) | `live/render_pass.rs` | with the report of passes taken (the row `insert`) |
| the refusals `ViewportBeyondTheAreaWithoutTargets` and `SamplesNotThoseOfThePassWithoutTargets` of a later draw (no row of their own: the run without a check says a cut by its place and reason; expected 0) | `pass/render_run/draws.rs` | the second when pipelines are ours and made for the pass (`render_pipeline`); the first stays: Metal draws nothing beyond the area |
| the count "records of dispatches copied as zeros: beyond the budget of threads of their list" (one line of the bridge to stderr when it grows; expected 0) | the same files | stays as long as the budget does: it is how an emptied record is seen. Goes with the bridge, when the layer has its own queue and reports its own counts |
| the row "draws of ours under depth bounds that cut, tested by the list" | `live/render_pass.rs` | with the report of the passes of the layer, when the host no longer draws beside us (the switch `depth_bounds_pass` is deleted, 24 Dec: the bounds are told always) |

### What must be ours before a row can go

| Row | Before it can go | Early, while WinMac still draws part of the frame? |
|---|---|---|
| state beside the shaders (part of `render_pipeline`) | reading the game's own description of a pipeline. The key of a pipeline (`render/pipeline_key.rs`, equal to the game's 39,987 times) is that description for a context that was told no object; for a told object the description has to be read from the object, which is not located yet. Which part of the key holds which state has not been read field by field | **in part.** Depth-stencil, cull, winding, fill, depth clip and bias are set on the encoder in Metal (`FixedState`), so they can be ours with no change to who makes the pipeline. Blend, target formats, sample count and the vertex layout are inside the Metal pipeline: they are ours only when WinMac hands us the functions of a program and we make the pipeline, and the vertex layout also needs to know how the translated vertex stage takes its inputs |
| `compute_pipeline`, `render_pipeline` (the pipelines themselves) | our own store of pipelines made from functions of the shader pipeline; the programs WinMac replaces with its own (upscale, rectangles) need an answer of ours | no: with shaders (order 2) |
| `texture_of_target`, `bring_depth_textures_up_to_date` | our own textures for the game's, made when sga makes them (`resources/texture.rs` reads the facts); a texture is one object for the whole frame, so both sides must use the same one | no, not texture by texture: WinMac's passes read and write the same textures. Possible early only as "ours makes it, WinMac is given it", which is a new service of WinMac's in the other direction |
| `keep_for_a_list`, late addresses | our own mapping of the game's memory for the GPU | same as textures: the memory is shared by both sides' commands |
| records with bounded counts | our own bounded copy in front of a list | **yes**: it stands inside our list and needs only the mapping of the record's memory |
| `insert` and the notice | our own queue, command buffers and present | no: last. While one pass of a frame is WinMac's, its order is the only order |
| the Metal bridge | a native host of ours that owns the device | with `insert` |
| checks | nothing | they go pass by pass, as the passes they check become ours for good |

So the first guess holds for the encoder state and not for the rest: "the state beside the
shaders" is two things in Metal, and only the first can go early.

### The memory of the game for the GPU: the book (module delivered 26 Dec; no GPU case run by its author, not in a game)

One book answers "are these bytes memory the GPU has, and at which address": `src/memory/`.
It replaces the book of commit buffers in `metal4` (deleted with its native half and its GPU
case), the book of ranges in `pass/games_memory_for_the_gpu.rs` (only the question of a run
is left there), `live/commit_buffers_of_the_layer.rs`, the switch
`commit_buffers_of_the_layer`, and `CommitBufferAdoption` with everything the host counted
for it. There is no switch: the book stands when the layer is started and the host tells.

| file | what it does |
|---|---|
| `memory/pieces.rs` | which bytes of the game lie where in which buffer. A piece is a run of addresses at an offset of one buffer; bytes across neighbouring pieces are in one buffer only if the buffer is the same and the offsets go on. Taking addresses away cuts pieces; what is left stays where it was |
| `memory/typed_views.rs` | the texture buffers kept over one buffer, one for the same bytes, format and use, at most 65,536 |
| `memory/waiting.rs` | what was taken away, by the moment of the recording it was taken at |
| `memory/book.rs` | the rules, over a `Device` trait: a buffer over every part of a commit not yet in the book (refused parts counted by reason); a section is a buffer with pages of its own (in no residency set until read) and the game's views are pieces in it; an address is given only for bytes whole in one buffer, and the buffer is made resident before the address is returned; bytes that stand in several buffers or out of order get a buffer over their run (`memory/runs.rs`: which runs stand), which goes whole with the first byte under it; a buffer over a commit goes with the last of its bytes, a section when the game frees it, a texture buffer when a byte it shows goes; each is hidden from programs only when the lists recorded by that moment have run and given back to the device when the lists recorded up to the hiding have run too, texture buffers before their buffer; bytes of a section that stays are never hidden, and a view mapped where the same pages of the same section stand changes nothing (row "views mapped where the same pages stood already", which goes with the report `memory_of_the_game`) |
| `live/memory_of_the_game.rs` | the book in the game: what the host's loader tells (`MemoryToldToTheLayer`), what lists, the heap of views and the rays ask, `commits_may_have_run` (called by `AroundTheQueues`), the report `memory_of_the_game` |
| `metal4/src/library_memory.rs`, `native/library_memory.{h,m}`, `native/metal4_memory.{h,m}` | library entries 16 (buffer over pages, no copy, in no residency set), 17 (texture buffer over a buffer), 18 (texture of nothing, resident), 19 (sampler), 20 (a zeroed buffer of its own, in no residency set: a section); `NativeLibrary` is the maker of the heap of views and of samplers |

Rules that protect the Mac, each with a test of that name in `memory/book.rs`: no address for
bytes not whole in one buffer; residency before the address; nothing given back before its
lists have run, and once; a typed view's id is never 0 in the heap (`heap_of_views/book.rs`,
`typed_view_of`). The GPU reads the pages a buffer was made over whatever the game maps there
afterwards, so a list recorded before a release reads what was there.

**When a slot stops showing memory** (24 Dec, late). A list reads the heap of views when it
runs, and it runs only after the game submits it. Until then the layer took memory out of
the slots, the pairs and the table of pages inside the game's release or remapping, so a list
recorded just before read no bytes: about 77,000 slots in run 14, a suspect for the light
that flips (not proved to be it; right by itself). Now nothing is taken out at that moment.
What left the book is hidden when the lists recorded by then have run
(`memory_of_the_game::commits_may_have_run` → `heap_of_views::hide`: one pass over the slots
and one over the pairs for everything due, without the book's lock), found by what stands
in the slot, so a slot the game wrote anew is left alone; and given back when the lists
recorded up to the hiding have run. Not closed, as before: a slot is read and then written
without a lock of its own, so a write of the game's between the two can be lost to the
blanking, and a copy of a slot made between the pass over the copy and the pass over its
source keeps the entry. The second matters for the Mac only if the game copies a view of
memory it released several submissions ago at that instant; a lock for each slot would
close both.

The same for textures. A texture the GPU writes that the game gives back
(`target_textures.rs`, `live/views_of_target_textures.rs`): the numbers of its views are kept
by the layer's texture, shown nothing when the lists recorded by the giving back have run,
and the texture is let go when the lists recorded up to that have run; a number is given
once, so a slot written anew is never touched. A texture of numbers of a written view on a
plane of depth (`live/written_depth_planes.rs`): its number in the heap is the record, where
a view can be made again, so the late hiding names the texture's id and leaves a slot that
shows another (`textures_in_the_heap::a_texture_is_shown_no_longer`); until it is hidden a
view made anew at that record shows the texture of the view before, not nothing. Not done:
the streamed textures still say their changes of levels to the slots at once.

Moments: something is taken away at `ListsOfTheGame::moment()` and goes back to the device
when `ListsRun::run_up_to(finished commit)` has reached it. Both come from
`platform::start::started()`; before the layer is started the moment is "before all lists".

GPU cases, built, to be run by the coordinator: `metal4/tests/gpu_library_memory.rs` (pages
unmapped after a buffer was made over them are still read through it; a typed view over them;
every texture of nothing and a sampler have an id), `metal4/tests/gpu_view_heap.rs`.

Open, known:
- **WinMac patch 0116 tells the book** (the loader's five calls; `local/recordings/patches/0116-*`),
  and nobody calls `platform::start` in the game yet: until it is applied and the layer is
  started before `memory_of_the_game::turn_on`, every draw that reads the game's memory is
  refused by name ("in no commit and no view of a section").
- When it is asked to tell, the host tells the commits that stand already. A **section the
  game took before that** has pages of the host's and is in no memory of the layer's: its
  views are counted ("views of no section of the book") and what reads them is refused. So
  the layer has to be started before the game takes its physical pages.
- A page the device refuses (no access) leaves its part of the commit out, counted. Pages the
  host's write watch holds read-only are made writable by the host while it tells the commit.
- The host still keeps buffers of its own over the same pages for what it still reads of the
  game's memory itself; 0116's message names each reader and who takes it away.
- A root buffer is found through the pair of its piece. One that runs over the end of its
  piece into the next view of the same section reads on in the same buffer, which is right
  only where the offsets go on; not counted.
- **What the rays take from here** (`rays::live::turn_on(base, memory, structure_named_by)`,
  called by nobody in the game yet): `live::memory_of_the_game::OnTheGpu` is the
  `GameMemoryOnTheGpu` of `rays/base_over_the_library.rs`, and
  `live::heap_of_views::structure_named_by` gives the game's address of the structure a view
  of a table names. The host says such a record as `RecordSaid::RayStructure { address }`
  (a view of dimension 11, the address from words 4 and 5 of its description; WinMac patch
  0117). Its slot holds nothing a program reads and is the layer's, so a table with a
  structure in it is clean; the address rides with the record through copies and through
  the records outside the heap (`heap_of_views/book.rs`, `Held::ray_structure`). The
  carrying in the book has no unit test: the book stands on statics of the running game.
- `heap_of_views/{book,hearing,report}.rs` use `use super::*` (kept from the split that only
  moved code); to be made explicit imports in a clean-up.

### The memory of the game: the design of the row `keep_for_a_list`, late addresses (history: the host's side as it was read on 24 Dec)

The plan (24 Dec), **[R]** read in source or headers, **[I]** inferred. Lines 1 to 9 rest on
one build and on comments in the host's `metal/memory.rs`; the loader's side of the game's
allocations (`winmac-hle`, `crate::shadow`, `alias.rs`, `poolheap.rs`) is not read yet, and
lines 2 and 11 can fall with it.

What the host does today (`crates/winmac-gpu/src/metal/memory.rs`, `pages.rs`):

1. [R] Every committed range of the game's GPU-visible memory is wrapped once as a shared
   Metal buffer over the same pages (`newBufferWithBytesNoCopy`), no copy. An address of the
   game becomes the wrap's GPU address plus an offset.
2. [R] A wrap covers one commit, because Metal refuses pages mapped without access; the game
   maps its GPU heaps one 64 KiB view at a time, so there are spans over runs of wraps.
3. [R] Addresses are resolved again at each submission; wraps are pinned while a list
   records, and an unmap is deferred or waits for the GPU. Any design needs this: the game
   frees memory while lists exist.
4. [R] All wraps are resident.
5. [R] The page table, the pair of heap entries for every wrap and naming on first use exist
   for the shader translation, whose programs reach a buffer only through an index into the
   heap of views. [I] A program that held a GPU address would need none of them.
6. [R] The rule of what is named and the map of written pages come from the host's D3D12
   path.

What sga says itself (docs/graphics-interface/layer-spec.md section 7; `graphics-layer/src/resources`):

7. [R] Memory comes first and a resource is placed on it. A buffer holds element count and
   stride, usage, a kind of memory for the game's allocator, whether it owns the memory, the
   address of its bytes and the GPU address.
8. [R] A texture holds the address of its memory, its kind, a description, a list of
   textures that share the memory, and whether it was placed or allocated on its own.
9. [R] Upload memory is one block with an allocator for every context.
10. [I] So the game says range, size, kind and owner when it makes a resource. A map built
    from that needs no "first draw that touches it", and the page race has no place in it.

A mapping of our own on Metal 4 (API names checked in the SDK headers):

11. [I] Buffers over the game's own pages without a copy, one for every block of the game's
    allocator, not for every commit or view. That works only once the loader hands out those
    blocks as ordinary committed memory: the open loader question of docs/goal.md.
12. [I] One `MTLResidencySet` for the blocks, changed when the allocator gives or takes one.
13. [R] Placement heaps and placement-sparse buffers exist. [I] They suit textures and
    memory of the GPU alone, not what the CPU must see as the same bytes.
14. [I] With the present shader back end the page table and heap pairs stay; with one of
    ours a fixed rule from the game's address to the GPU's would do. The user's decision.
15. [I] Replaceable one at a time: (a) the map of ranges, ours, read only; (b) naming by that
    map when a resource is made, which removes the race while the page table stays; (c) late
    addresses resolved by our map; (d) the wraps themselves, last, with the loader.

The first step and its proof (16 and 17 were built and are deleted again, 25 Dec, with
the check they served: `resources/memory_map.rs`, `live/memory_of_the_game.rs` and the
seams `buffer_release` and `memory_free` are gone, never compared in a run. What follows
describes them as they were; the map comes back with memory of our own for the game's
buffers, not as a check beside the host's):

16. `resources/memory_map.rs`, pure: ranges by kind and owner, alive and freed, with the
    moment each was made. BUILT.
17. In a run every `LateAddress` is asked of the map: inside with room, inside but short,
    freed, outside. BUILT (`live/memory_of_the_game.rs`, switch `memory_map`, with the seam
    of `buffer_create` watched); not yet in a run.
18. The host's "open addresses that found no memory" must equal our freed or outside, and
    what it mapped must be inside. A difference names memory the map does not know yet.
19. Only when that is 0 does (b) follow, as a patch that names from our map.

What is built reaches less than the plan (nothing compared in the running game yet):

- Filled from the game's function that makes a buffer, at every call. Textures are not in
  it: there is no reader of the size of a texture's memory. The game's allocations
  themselves are not in it.
- Frees (built 24 Dec, not yet in a run): the game's function that gives a buffer back ends
  the buffer's range, and the function that frees memory sga took is watched beside it to
  hold the reading against the game (by the reading every such free of a buffer's memory
  follows the buffer's release; the report counts the frees that do and those that do not).
  Switches `buffer_release` and `memory_free`, beside `memory_map` and `buffer_create`.
  Both are witnesses for this map: they note, then run the game's code with what the game
  passed and give back what it gave. They go when the difference they are here for is
  named, or when the resources module owns these ranges itself.
  - The function that frees is reached four ways in the description, each under a name of
    its own; it is watched only where all four name the same code, else the report says
    which way disagreed. What that is worth: discovery finds a function by its shape and by
    who calls whom, so the four names are one question asked four times, and their
    agreement says "one function of this shape is called from all four places", not more.
  - The buffer's release is known by its shape alone (one line of the answer key, authoring
    only) and is watched only where one function of the image has that shape.
  - The function that takes memory is not watched: its first instructions hold a branch, a
    seam cannot stand there, and the making of a buffer already tells every taking for a
    buffer.
- Whose memory: a bit the making of a buffer sets says the buffer owns its memory. A range
  on memory the caller gave ends with its buffer, and who frees the memory under it is not
  known: a list that reads such a range is counted apart ("on memory the caller gave"), not
  as cleared.
- The event looked for now has two steps, both counted and the first eight described with
  the place of the pass where the list came from a compared pass: a buffer made on memory a
  list recorded within the last 100 ms reads, and whether a buffer on that memory was given
  back after that recording. Still by the clock and the guess of 100 ms, not by the end of
  the comparison of that pass: the map does not hear when a comparison ends.
- A record is named by the host's object, so the map keeps the game's buffer for each
  object of the host it saw made.
- Second use, since the pass of ours before the host's showed that what a pass reads can
  change inside one command buffer (seams68): a buffer made on memory that a list recorded
  within the last 100 ms reads is counted, and the first eight are described. The layer does
  not see when the GPU has run a list; 100 ms is a guess. A lookup at the recording of a
  list cannot say "made after the list was recorded", so the question is asked from the
  other side, when the buffer is made.
- Every lookup is done, none sampled: one lock and a tree search for each open address.

How the game gives memory back, read 24 Dec in the instructions of the one build (static;
nothing compared in the running game; the rules are in the description since, with the
lead's yes):

- sga takes the memory it owns from one function (kind, bytes, alignment; three callers in
  the image: the making of a buffer, twice the making of a texture) and gives it back
  through one function (kind, address, no byte count; four callers: the two failure paths
  and the two releases). Both end in a virtual call of an allocator object picked by the
  kind. Memory inside the upload blocks only gives a use of its block back.
- A buffer is released at once: the host's object, the memory if the buffer owns it, the
  view of constants. sga has lists for delayed buffer releases and empties them every frame,
  but nothing in the image fills them. So waiting for the GPU is the caller's, above sga.
- A texture is released at once too, or its record waits in one of eight lists for 2 frames
  (one texture function) or 4 (the temporary texture of the copy); the function at the end
  of a frame runs one list. Frames of the game, not what the GPU has finished.
- The making of a buffer copies initial data with the CPU, at once, only into memory it has
  just taken. A buffer released and another made with data in the same range, while a list
  recorded before still names that range by a late address, changes what the list reads.
  Inferred; it has the shape of the one difference of seams68, and the map with these
  functions as its makes and frees would show or clear it.
- Memory given by the caller (streamed resources) passes neither function. For it the
  release of the buffer or texture is the only event sga has; who frees the memory under
  it is on the loader's side and not read.
- Reached by position: both memory functions from the making of a buffer (and again from
  the making of a texture, the same code), the texture's release from the function that
  makes textures, the place in the delayed lists from the copy. The buffer's release is not
  reached from known code; it needs a line of its own in the answer key and is then found
  by its shape. Tried with `describe` and `check` on a local copy: all located, none wrong.

### The finished picture: present, drawable, pacing and frames in between, all the layer's (24 Dec; built, no GPU case run, not in a game)

No switch. The game's present is the method +0x100 of its queue object, which is ours
(`platform/queue_object.rs`); `platform/present.rs` reads the planes (72 bytes each: resource
count at +8, resources at +16), asks the native host for the layer's texture of each plane's
first resource (`Display::picture_of`) and shows the plane with the most texels, the first of
equals. `Display::show` is one commit of the layer's queue behind everything committed before:
`seams_metal4_show_frame` takes the drawable, encodes the present list (one pass, one draw of
three vertices by `metal4_picture_program`, a few lines of Metal's shading language of our
own: the picture read with a linear filter, alpha 1), waits for the drawable in the queue,
commits, signals and presents. Nothing of it calls the host's bridge.

**Pacing.** The game allows one present in flight (its own semaphore) and waits once a frame
for a frame event of the interval it set. `platform/frame_event.rs` is that clock: an event
one interval after the one before, at once when that has passed. It is called by the device
object's wait (+0x280) when the device is ours (the base). The drawable holds a frame back
further where the display is slower. The host's pacing files are deleted (patch 0110).

**Frames in between** (`metal4/native/metal4_frames_between.{h,m}`; not asked by the game, by
the user). MetalFX's frame interpolator for Metal 4, called by our present. The upscale
copies its depth and motion aside behind a queue barrier and notes what the game says of the
camera and the frame time (words 10 and 11 of an upscale: near and far plane, vertical angle,
seconds since the frame before; read from the library's description, `translation/upscale.rs`).
The present gives the interpolator the finished picture, encodes the made frame into the same
command buffer and shows it in a drawable of its own, then the picture after half the time
measured between the two last presents (`presentAfterMinimumDuration:`). The first picture of a history makes none. Whether
frames in between are made is the native host's: it makes a `SeamsFramesBetween` or none
(nil without a valid code signature, or where the device has no interpolator for Metal 4).
- **Pacing**: the made frame stands half of the time MEASURED between the two last presents (at
  most half of 0.1 s, a choice), whatever time step the game says; `deltaTime` of the
  interpolator is the game's.
- **The game's interface stays out of a made frame**, since the game hands it over apart
  (27 Dec 2026, run planes1). Its present names two planes: the scene, and the interface alone,
  sRGB and multiplied by its alpha (`platform/present.rs` says which is which). The
  interpolator is given the scene as it is; the interface is laid over the made frame and over
  the picture at the end of the pass that shows them (`metal4_present.m`). Nothing is copied,
  and the game's own pass that laid the two together does not run. The host switches the
  second plane on (`xbox-host/src/start/interface_plane.rs`).
- Rows: "present" (`Presenting::report`) and "frame events of the game" in the layer's report.

**What the layer lays over a frame** (`metal4/native/metal4_overlay.{h,m}`; asked by the user,
not by the game; built 24 Dec, compiled, no GPU case yet). At the end of the present's pass,
over the picture and over a made frame alike, in the same commit: (1) the picture another
process of the user's writes into the shared file named by `WINMAC_METAL_PICTURE` (the trainer
menu, F4), in the form the host had: 4096 bytes of words (sequence, place, size, slot), two
slots of BGRA with colours multiplied by alpha, an odd sequence while it is written, the
drawable's size written back; (2) a counter, "frames shown / frames the game made" a second,
digits drawn on the CPU twice a second, top left. Both are drawn by the picture program's
second fragment function (texels as they are, blended over the target). The native host makes
a `SeamsOverlay` or none and gives it with the frame (`SeamsFrameToShow.overlay`). The
variable keeps the host's name because the menu's launcher sets it; it is deleted when the
menu has a place of its own in the layer's settings. No settings panels, no filters.

**Rows of the report `present`**, each deleted when a launch has shown it 0 over a drive or
when the frame book (module 8) carries it: frames the game presented; shown; not shown (no
plane with a picture of the layer's, the present list refused, no drawable, no pipeline for
the drawable's format, no command buffer); shown without the game's other plane; frames in
between (shown, made and not shown, a history begun, interpolators made, none for four
reasons). How a commit ended is the queue's to say (`firstError`), not a row here.

**Gone with the host's present and not rebuilt, since the game asks for none of it:** its
frame-rate counter and panels, its spatial scaler and filters, its second display queue, the
blend of a second plane.

**HDR** (`Options::wide_range`): the window's layer is then 10 bits of BT.2100 PQ. A plane says its
colour space (+40); one of PQ is drawn as it is, any other and the panel are turned from sRGB
into PQ with their white at the desktop's (100 nits in such a layer).

**For the first launch to look for** (not settled by reading or by a bounded GPU case):
which plane holds what when the game gives two (frame 1 of `local/recordings/vis1.txt` has two);
the scale filter the game asks in a plane (ours is linear); whether the interpolator takes
the game's depth format as it is (`gpu_upscale` proves it for Depth32Float only) and
whether the game writes depth or motion again between the upscale and the present (they are
copied aside at the upscale, so it would not matter); `nextDrawable` waits on the game's
submit thread, up to a second, while a drawable is free only when the display has shown one.

#### What the game asks at the present, and who decides what (read 24 Dec, nothing run for it)

The game does not present through sga. It calls `PresentX` of the D3D12 command queue, which
the host answers (`crates/winmac-gpu/src/queue.rs`, `present`): a count of planes, and for
each plane 72 bytes. The host reads three things of them: the frame token at +0, the count of
resources at +8 and their addresses at +16, and (only with its HDR switch) a colour space at
+40. In our runs the game gives one plane (the host's line "presented planes", seams156:
`planes=1`). By the public layout of that structure, as I remember it (the header is not on
this Mac, so the names are unchecked), the bytes the host does not read are a source
rectangle (+24), a placement on the display (+32) and a scale filter (+44). **What the game
puts there nobody has looked at.** One line of the host's at the first present would say; it
is the one fact here that reading cannot give.

| | follows from | decided by, now | one frame late? |
|---|---|---|---|
| the picture | the first resource of the game's one plane | the host, at the call: it hands the plane's texture to its present | no |
| its place in the drawable | the picture's size and the drawable's size, nothing else: the picture keeps its shape, as large as fits, in the middle, black around it. The game asks for the whole display; a window of another shape is ours to answer | the layer's native side, when it encodes the list, from the two textures (`seams_metal4_place_of_the_picture`). Before 24 Dec the host's arithmetic (`picture_viewport`), told to the layer after the frame | no longer. The list of a frame needed the numbers of the frame before, so the first frame and the frame after a change of size were the host's; now the list names no numbers |
| the filter | what the game asks in the plane's scale filter, if it asks (not read by anyone, see above) | the host's pipeline: nearest unless its `WINMAC_METAL_PRESENT_FILTER` says otherwise (nearest in every frame of seams156). It is seen whenever the drawable is not the picture's size | no; it is the host's until the present program is ours |
| the drawable's size | the window | the host (`fit_layer`), and stays so until the drawable is ours | no |

With the host's `WINMAC_METAL_ASPECT_16_9=0` the host stretches the picture over the drawable;
the layer does not follow that switch and keeps the picture's shape.

### The lives of the game's textures, counted (`live/texture_lives.rs`; built 24 Dec, not yet in a run)

Before the layer makes a texture itself, two things are counted, with nothing of ours in use:

- **Which case of the function that makes textures each texture took**, with what the game
  says the GPU does with it (`resources/texture_origin.rs`): on a ready resource of the host,
  plain memory the CPU writes or reads, placed at once in given memory, only an address, with
  an allocation of its own, or placed in memory given or taken by sga; each with "render
  target", "depth target", "written by programs" or none. Read from the texture after the
  game's function returned, from the marks each case leaves; the places are five rules of
  discovery. Consistent with the one build; nothing compared in the game.
- **The lives**: made (every call of `texture_create`) and given back (the game's function
  `texture_release`, a new watched seam), with how long the texture lived and what the host
  kept for its object at both moments (`ResourceChecks::resource_of`: a texture, plain bytes,
  nothing, or the texture holds no object). Also: most alive at once per kind, textures made
  again with no release between, and releases of textures not seen made.

Switches `texture_create` (in a mode other than passing through; it tells the making at every
call, whatever interval its own comparison of the facts has) and `texture_release`. Report:
`texture_lives`.

A limit shown by seams101: most releases of the streamed textures are not seen. "Only an
address" was made 75,539 times and seen given back 15,854 times; 46,876 times such an object
was made again with no release between, and 40,641 releases were of textures not seen made.
So those textures leave by a way that is not the function watched (and many were made before
the watch was on). Left open: the textures the GPU writes, the ones the layer is to make
first, are few and steady (about 1,190 made, 9 given back in that run) and are seen.

What it does not show: when the host makes or drops its Metal texture (no word of the host
tells that; its resource is what is asked), what becomes of the host's resource after the
release, and textures whose last holder lets go through the delayed lists without the
function watched here (they stay "alive now").

### The streamed textures, counted, and a trial of what they are to stand on (26 Dec)

Nothing of the streamed textures is the layer's yet; they wait for the argument tables
(`../TEXTURE-LOADING.md` part 7). Two things were built for the plan:

- **Deleted 26 Dec with the host's loading (the switch, `live/streamed_textures_alive.rs`, its rows); what it counted is in `../TEXTURE-LOADING.md` 7.8.** `streamed_textures_alive` (switch of that name, any mode; `live/streamed_textures_alive.rs`
  on `resources/streamed_textures.rs`): at every writing of the report it walks the game's own
  tables of files, records, slots and classes and counts the streamed textures alive, by
  format, size and levels, with how many pieces of each the game shows, the bytes of those
  pieces, and the most over the looks. No seam, no call into the game, no texture followed,
  nothing asked of the host; the tables are the game's also while the host runs its
  transcriptions of the streaming functions. The places are 24 rules of discovery in four
  functions found by their shapes (`answer_key_more.h`); none of the four is among the
  functions the host replaces. Consistent with the one build; what a piece is (every piece but
  the last one level, the last the rest) is partly inferred and said so in the module.
  *Goes when* the pool of pages and the limit between sparse and plain are decided.
- **A trial of views of a placement sparse texture** ran once on the GPU (26 Dec, by the
  coordinator; 50 command buffers, 0.35 s, nothing different) and is deleted; it stood at commit
  `8b00f4ef`. Its answers are in `../TEXTURE-LOADING.md` 7.7. The layer's own test of streamed
  textures comes with their code.

**Step 1 of the streamed textures: the pool and a texture's life, Metal side (26 Dec; built,
not run on the GPU).** `../TEXTURE-LOADING.md` part 9 has the steps. Nothing of it is used in
the game yet, and the host's native library does not link it yet.

- `metal4/native/metal4_tile_heaps.m`: what the device says of tiles at a page size (whether
  it gives pages of a heap to a texture at all, the bytes of a tile), and a heap of whole tiles
  made, or nil where the device refuses it.
- `metal4/src/tile_heaps.rs`: which tiles of which heap are whose. Heaps of one size, begun
  when the tiles run out and ended when the last tile comes back; runs of tiles, first fit. A
  heap the device refused is forgotten and asked for again at the next need. No Metal object.
  The size of a heap (256 MiB by the census) is given by whoever makes the bookkeeping. A run
  is given back by the caller only after the last list that could read it; that order is not
  kept here.
- `metal4/native/metal4_streamed_textures.m` with `metal4/src/streamed_texture.rs`: a texture
  made once from four words; **plain with all its memory where the device says all its levels
  take no more than one tile, sparse otherwise**; pages given to a level (the tail as its first
  level) and taken; the view from a level. Flat textures of one layer only: whether the game
  streams any other kind is not counted yet, and one would not be made.
- **A device that does not give pages of a heap** is asked for and reported: a texture larger
  than a tile is then not made, with a status of its own. **What stands in for it there (a
  plain texture with all levels) is not built.** What an M4 answers is not known.
- The page size is an argument of the native side (16, 64 or 256 KiB) and one constant of the
  layer's, 16 KiB (below). This device makes all three formats tried at 16 and at 64 KiB.
- Test: `metal4/tests/gpu_streamed_textures.rs` on `metal4/native/test_host_streamed_textures.m`
  (own device and queue; every command buffer waited for, 3 s, the process ends if one hangs;
  no more than 100 command buffers; a few MB). For RGBA8, BC1 and BC7 at 1024 by 1024: tail and
  one finer level given tiles, written and read back byte by byte; the finer level's tiles
  given to a second texture; the heap ended with its last tile. A texture of 44 KiB is plain,
  one of 87 KiB sparse. Descriptions that are not made. **A heap the device refuses** (2^48
  bytes): no handle, no byte allocated, the bookkeeping without a heap. No GPU:
  `metal4/tests/native_streamed_texture_header.rs` and the tests of `tile_heaps.rs`.

**The page size of the streamed textures: 16 KiB (decided 26 Dec).** One named constant,
`STREAMED_TEXTURE_PAGE_SIZE` in `metal4/src/streamed_texture.rs`, held against what the device
says at the start (`what_the_device_lacks`). The measurement it was chosen by ran twice and is
deleted; its numbers and the decision, which went against the letter of one of its two rules,
are in `../TEXTURE-LOADING.md` 7.9.

**Step 2 of the streamed textures: the untile (26 Dec; no GPU, no game).**
`src/resources/tiled_levels.rs`: where the elements of each level of a streamed texture lie in
the game's memory, for the two modes the game's description function chooses between (blocks
of 4 KiB in the standard pattern, blocks of 64 KiB in the display pattern), with the tail the
small levels share and the order smallest first; and the copy of one level into plain rows,
from memory that may end with that level. Flat, one layer, one sample; elements of 1 to 16
bytes, texels or blocks of four by four. The rules are AMD's address library's (MIT), taken as
the host's source states them. Held against the host's implementation outside the repository:
22,890 layouts, 1.1 thousand million elements, all equal; eight of them stand in the tests
with their numbers. Not shown by that: which mode a class has (the flag of its description,
a rule of discovery in step 4) and the bytes of the running game (step 4's comparison). The
copy goes element by element; nothing was done for its speed.

**Step 3 of the streamed textures: the game's calls, found and heard (26 Dec; not yet in a
run).** Six functions of the game by discovery (the sixth, the drop, since delivery 2 of step 4), each a seam of its own name
(`live/streamed_texture_calls.rs`; what they are called with is read in
`resources/streamed_views.rs`):

| seam | the game's function | heard |
|---|---|---|
| `streamed_slot_take_in` | takes what a request brought into the record's slot: the slot's first texture, or the memory of a carrier | around the game's code: the slot's texture before and after |
| `streamed_levels_swap_in` | shows the levels a finished read brought | counted |
| `streamed_view_rewrite` | writes the view's record again from a first level (one number of a level means "the last") | at entry: the texture, the level |
| `streamed_view_from_level` | goes on to the rewrite, or, where the texture's count of bytes is zero, copies the ready record for "nothing" into the view's place with two stores of its own | at entry, by the same question: "nothing" |
| `streamed_slot_give_up` | takes the texture out of a record's slot, frees the slot, returns the texture | on return |

- **The place of the "nothing" record** is the fourth: no call is made for it, so the layer
  hears it at the entry of the function that writes it and asks what that function asks. The
  stores come after; a layer that is to act behind them runs the game's function first.
- **When a texture becomes known (the rule, set after seams158):** at the first take-in or
  swap-in that names it, which is when it is first to get levels. A texture never filled is
  not the layer's, nor is its release.
- **The slot's texture is older than that** (read in the one build). The game's function that
  takes a hold on a record makes it, when the record has no slot yet: a slot from the free
  list, a texture from the class's description with no memory, stored into the slot by one
  store in that function's own code. It has nine callers and runs at every hold, so it is no
  seam. Other writers of a slot's texture found: three stores in the take-in for a slot that
  is empty when a request comes (a second road that takes a slot without a texture; it ran in
  neither run), and the give-up, which clears it. The table's pointer is stored once: no
  growing, no copy. Limit of the search: stores within 0x70 bytes after each of the 55
  references to the table's pointer; a writer handed a slot's address from elsewhere would be
  missed.
- **Not a seam: the making of textures.** After the slot's own, what the game makes for a
  record is a carrier: a texture made to hold new memory, from which the slot's texture takes
  memory, count of bytes and the host's object, and which the game then destroys in place
  without its function that gives a texture back. `streamed_texture_make` stays in discovery
  only as the witness of five fields of the class table.
- **seams155** (first form, heard `streamed_texture_make`): 1,821 makes at 23 addresses, the
  carriers. **seams158** (take-in heard): 519 take-ins, at every one the slot held its texture
  already; 519 swap-ins; 715 alive in the tables, 494 with pieces, 221 never filled. In both
  runs every texture that shows pieces agrees with the tables in its first level (1,931 of
  1,931; 494 of 494).
- **Counts:** known first by a take-in or by a swap-in; what a take-in found in the slot;
  swap-ins; views written (finer, coarser, the same, the first time, after nothing, nothing,
  and of a texture not heard before, which must be 0); slots given up; given back; alive now
  and at most. At every writing of the report each texture in the game's tables is held
  against what was heard: the first level the tables show against the level heard; "has
  pieces and was not heard" must be 0; "shows no piece and was not heard" are the never
  filled. The look is from another thread, so a few may differ while the game streams.
- **To turn it on:** the five names and `texture_release` in the switches (any mode), and
  `streamed_textures_alive` beside it for the census. **Only with the host's switch for its
  own streaming off:** with it on the host runs its transcriptions and nobody calls these
  functions. So it is for a run cut short (`../TEXTURE-LOADING.md` part 9).
- **Read in the one build only:** the five places, the words they take (none more than the
  four of the registers), what a carrier is and how it ends. `seams check`:
  all located, each alone of its shape, three new fields right. Nothing compared in the
  running game; the run says whether the calls come as read.
- Goes when step 4 acts at these calls; the seams stay, the counts go.

**The place in the queue for a list that belongs to no list of the game's (26 Dec; WinMac
patch 0080; not yet in a run).** Read first, as asked: the upscale, the copies and the passes
all put their work into the stream of a list object of the game's; the present has one list a
frame at the showing. None carries a list at another moment. But the host's own uploads of
textures do what is needed: a stream of their own, submitted at once. The host's stream takes
a list of ours anywhere, so the patch is two small functions in the host's Rust made of those
two parts, and nothing in the bridge: no ABI number is used (67 was set aside). The layer's
word for it is `pass/list_of_its_own_host.rs`. Shown in the game for a list with no command
(seams163 and seams164, the switch `lists_of_their_own`: 28 handed over, 1 not taken before
the device was up, 27 committed, none not behind the one before). **Deleted since
(delivery 3 of step 4):** `live/lists_of_their_own.rs`, its switch and its row; the streamed
textures count their own lists. Not shown by it: a commit from a thread of ours beside the
game's, and a list with work in it; the cut run of delivery 3 is what shows those.

**Step 4 of the streamed textures, begun: the book (26 Dec; no GPU, no game, wired to
nothing yet).** `metal4/src/streamed_texture_book.rs` decides what the three calls of the game
mean for a texture of the layer (`../TEXTURE-LOADING.md` 7.10): made at the first view written
from a level and never again; the levels between a finer first level and the one held are
brought; levels leaving keep their tiles until the last list from before has run, and are
kept without a new bringing if they are wanted again before that; the texture ends after the
giving back and its last list. A cap of bytes of its own: a texture past it is not made and
counted in capitals, each time. It makes nothing and touches no Metal object. Still to build,
in this order then: WinMac patch 0080 (the place in the queue for a list of ours; built, see
above); the texture, its staging, one change of mappings a texture, the blit and the letting
go (delivery 2, below); the check against the host's texture (the witness) with the CPU
comparison beside it for our blit, counted by road A to F and by class of layout (delivery 3);
the changes a frame and the time to the end.

**The game draws with them: `streamed_textures_of_the_layer=answer` (26 Dec; built, unit
tests pass, the host with patch 0107 compiles; NOTHING OF IT RAN, not in the game and not on
the GPU).** `../TEXTURE-LOADING.md` 7.17. Since patch 0111 the host asks nothing and answers
nothing: the layer's own heap takes the entry (`live/textures_in_the_heap.rs`), and a pass the
host still draws reads nothing there. An
entry holds when the list that brought its levels has run and leaves levels before their
tiles are taken (`HearsTheEntries`, told inside the call; the row "entries of views changed
when their list had run", and "entries put on a coarser view or on nothing before their
levels left"). No cap on the bytes in this mode. Must be 0: "ENTRIES OF A ROUND DROPPED".
"RECORDS THE HOST ASKED OF: A STREAMED TEXTURE THE LAYER HAS NOT" counts what the host still
makes (the volumes, a level too large, formats without a line, and a view written before a
take-in named its texture). Needs the host's own streaming off, as the rows below. Read in
the one build only: the two places `streamed_texture_view` and `streamed_view_record`, and
that the record's address is what the game hands the host as the place of the view. Goes:
see the row `StreamedTextureAnswers` in "What we take from WinMac".

**Step 4, delivery 2: the texture of the layer beside the host's (26 Dec; built, its unit
tests pass; NO GPU test of it was run by its writer, and nothing of it ran in the game. It is
not driven before delivery 3, the check against the host's texture, exists).** Switch
`streamed_textures_of_the_layer`. Nothing reads these textures: the host's stay what is drawn
from.

- **What the game says, and what the layer does there** (`live/streamed_textures_of_the_layer.rs`;
  the hooks are step 3's in `live/streamed_texture_calls.rs`, which now also hears the drop,
  seam `streamed_levels_memory`, and `live/texture_lives.rs` for the giving back):

  | the game's call | in the game's call, on the game's thread | later, on the bringing thread |
  |---|---|---|
  | take-in, swap-in | the texture is named: from now on it is one of ours to know | nothing |
  | the view is written from a level | the description is read once a texture (format, extent, levels, tiled mode, memory), the book says which levels to bring, one note is put down | the texture is made if it is the first time, tiles are given, the levels are untiled from the game's memory into staging, one list copies them |
  | swap-in and drop at entry, giving back | the texture's memory is about to change: its notes not yet brought are untiled here, into memory of ours, and the call waits if the bringing thread is reading that very texture | the copy of those bytes |
  | the view is written as "nothing", giving back | the book is told | tiles, then heaps and textures, go when the lists that could name them have run |

- **The device is asked at the first work, not at the start** (since seams176, where the
  host had no device yet when the game started and "none yet" was read as "cannot": nothing
  was made). `StreamedTextureMaker::tile_measures` gives nothing while there is no device
  (WinMac patch 0091); the bringing thread asks when something is noted, and what is noted
  waits as any note does. No round runs before that, so the check counts none of that time.
  A device that truly lacks pages of a heap or tiles of the page size ends the layer's
  streamed textures: the row "ENDED, VIEWS NOT NOTED: ..." in capitals counts every view
  from then on. Row "rounds with something noted before the host had its device"; both rows
  go with the host's device (our own is there from the start).
- **On which thread the list is made and committed:** one thread of the layer's own ("seams
  streamed textures"), never the game's. It takes the notes, makes textures and heaps, changes
  tiles, records one list for all levels of a round and commits it through
  `ListOfItsOwnHost::commit`. The game's call makes no object of the device and commits nothing.
- **What orders it before the first list that could read the texture:** in this step nothing
  reads it, so nothing has to. The order that exists is the queue's: the change of tiles is
  given to the queue before the list that copies into them, the list carries a barrier against
  the stage of resource state, and every commit has a number of the host's that rises. Step 5
  hangs on exactly this: an entry may name a level of ours only behind the number of the
  commit that brought it (`Written::list`), which the book already keeps for each texture.
- **What goes when:** staging when the list that read it has run; tiles of levels that left
  when the last list committed before the leaving has run; a heap or a texture one step later,
  behind an empty list committed after the change that took its tiles (Metal 4 keeps nothing
  alive for a committed buffer). A texture at the address of one given back is a new one.
- **The tiled mode of a texture** is read from its description by three new rules of discovery
  on `texture_describe` (`texture_description_layout_flags`,
  `texture_layout_flag_of_no_mode_said`, `texture_layout_flag_of_large_blocks`; read in the
  one build, held against 3,838 textures on disk by the tool of step 3, not compared in a
  run): the two tiled modes are ours, a texture with no mode said is refused and counted.
- **The cap:** 1 GiB of tiles of its own (`CAP_BYTE_COUNT`); heaps of 256 MiB; at most 64
  bringings a round. A texture past the cap is not made and counted in capitals each time.
- **The Metal side** (`metal4/src/streamed_textures_of_the_layer.rs`; knows nothing of the
  game): `StreamedTexturesSaid` (what the calls mean; no device) and `StreamedTexturesMade`
  (the device's objects, through `StreamedTextureMaker` and `ListsOfTheLayer`). One change of
  mappings a texture (`seamsChangeTheTilesOfATexture`). The blit is the list's own
  `CopyBufferToTexture`; the encoder now knows the stage of resource state.
- **GPU tests, bounded, written and compiled, to be run by the coordinator only:**
  `metal4/tests/gpu_streamed_textures.rs` (changed with the test host) and
  `tests/gpu_streamed_levels.rs`: the two halves driven as the game would, tiled bytes made
  up by the test for RGBA8, BC1 and BC7 in both tiled modes, every level read back by a list
  of the test and held against the plain rows. Its bounds stand at its head: 3 s a command
  buffer, at most 120 of them, heaps of 64 tiles, a cap of 64 MiB, the first GPU error ends it.
- **The rows of the report** (all under `streamed_textures_of_the_layer`): textures named,
  noted, made; "NOT OURS" by reason (flat with N layers, a volume, one row of texels, more
  than one sample: each a row of its own since seams182; no mode said, no memory, a
  format with no line, by sga's number of the format since seams178); "NOT MADE BY THE DEVICE", "NOT BROUGHT" and "NOT LET GO" by reason, in capitals where
  it is a fault and not the cap;
  changes of tiles, levels and bytes brought, lists committed; "untiled inside the game's
  call" and "the game's call waited"; what is alive now and what waits for a list.
  **What deletes them:** the switch goes when these textures are the ones drawn from (step 5)
  and the row is on by default; the rows "untiled inside the game's call" and "the game's call
  waited" (each with its microseconds in all and its longest, since delivery 3) go when the
  read is ours (way B) and no memory of the game's is untiled; `streamed_textures_alive` and the counts of `streamed_texture_calls` go in step 8.
- **TAKEN, NOT READ:** that the memory of a texture begins where the tiled layout begins,
  whichever levels it holds (`../TEXTURE-LOADING.md` 7.10). Delivery 3 is what can see it.
  Also not shown anywhere: that the host's bridge may be called, and a commit made, from a
  thread of ours beside the game's (the change of tiles takes the host's lock of commits; the
  rest is the host's own paths for its uploads, read in its source only).

**Step 4, delivery 3: the check against the host's texture (26 Dec; built, its unit tests
pass; no GPU and no game run by its writer. The cut run is the coordinator's).** Switch
(Deleted 26 Dec with the host's loading: the switch, the file, patch 0087's services and their rules of discovery.) `streamed_levels_against_the_host` (`live/streamed_levels_against_the_host.rs`), a check
apart from the layer; it needs `streamed_textures_of_the_layer` on.

- **The witness is the host's own texture** for the same resource of the game's. After a view
  of the game's is written, one list of the check's reads every level the view shows back
  from the layer's texture and from the host's; the bytes are compared on the CPU. "Equal" in
  the rows is equal to the host's. Beside it, for the levels that view brought, the layer's
  bytes against the rows it untiled: the check of our blit only, since the same reading of
  the game's memory is on both sides of it.
- **The moment both hold a level:** ours behind our own list, which the queue orders before
  the check's; the host's two of its frames after the same texture of the host's first showed
  every level as given to an upload. The host says "given to an upload", not "in the queue";
  the two frames stand for that (read in the host's source: its uploads go to its submitting
  thread in the frame they are taken. NOT shown by a run; a level read too early would count
  as different, not as equal).
- **Not compared, with the reason, and never counted as equal:** the host's texture held fewer
  levels; the host had given no bytes for a level in time; the host had no texture in time;
  the host's texture has a format of other elements; the view was written again before both held
  the levels, or while they were read; the layer's texture did not hold them in time; no
  staging or no place in the queue for the check. "In time" is 400 rounds of the bringing
  thread. A host's format that is another of the same elements (the second form of a block
  format) is compared as bytes and counted.
- **By road** (A to F, `../TEXTURE-LOADING.md` 7.10), told from the game's own words: a
  take-in whose request has no piece, with the pieces it wants against the pieces its class
  keeps as one set (A up to a set, B beyond); a drop (F); otherwise the first level before and
  after (more pieces: C up to a set, D beyond; not more: E). Three new rules of discovery on
  `streamed_levels_memory` give the bits (`streamed_request_pieces_wanted_shift`,
  `streamed_request_pieces_had_bits`, `streamed_class_pieces_in_a_set_field`; read in the one
  build only). Every road has its rows "views written" and "views compared" from the start,
  so a road that never ran reads 0. D that comes from a set is told as D; E is every view not
  finer than the one before that no drop began.
- **A sample, one view a class and a road first** (since seams178, where 5 views of one road
  and 2 classes of 103 were compared and 64 waited): a view whose class of layout (format,
  extent, levels, tiled mode) or whose road has no view compared or waiting is a first one.
  Further views of a road and class, up to 4, take only places nobody needs. Where the check
  is full, a first view takes the place of a further one, else of the view that has waited
  longest, from 40 rounds on; the view that went is counted as not compared with what it
  waited for. At most 256 wait or are read at one time: a waiting view holds only the rows
  staged for it, kept up to 64 MiB in all (beyond that a view is compared with the host's
  only and its row for our blit says so), and nothing of the device. Rows "classes of
  layout seen", "with a view compared", "with no view compared and one waiting now", and
  "views waiting now for ...": the layer's texture, a texture of the host's, the host's
  texture to hold the finer levels, the host to give bytes, or the two frames.
- **The sorts whose beginning of the memory is shown:** a view compared equal with the host's
  texture that does not begin at level 0 shows where its levels lie from the beginning of a
  memory that holds a part of the chain only. Rows "views compared with the host's texture,
  <texels or blocks> of <n> bytes, tiled in blocks of <4 or 64> KiB, <with or without> a
  tail, from level 0 / from a later level" count them by what differs in that. seams182
  compared 15 classes (256 levels, all equal) but had no such rows: which sorts they were is
  NOT KNOWN until a run with them.
- **Counts for step 5** (`docs/textures/texture-loading.md` 7.15), each deleted when a drive has answered it:
  - The count "first named" (switch `streamed_textures_first_named`) is deleted: seams196
    answered it. 11,161 streamed textures that show pieces never stood in a slot of read
    views at a fill, 3 did. They are named by number (`docs/textures/texture-loading.md` 7.15 point 6).
  - In the check against the host's texture, by road: "views written while the host had a
    texture for the object" and "... had no texture ...". Deleted with that check.
  - In `streamed_texture_calls`: "view rewritten: in the order of the texture's components"
    and "view from a level asked: ..." with their rows in capitals for any other order (the
    number from discovery, `streamed_view_order_of_the_texture`; read: every direct call
    passes it). Deleted with the counts of that file (step 8); the rule goes with them.
- **A view a first level and its entry** (`graphics-layer/metal/src/streamed_textures_of_the_layer.rs`
  `show`, `entry_of`; WinMac patch 0097, ABI 70, row `StreamedTextureMaker` of "What we take
  from WinMac"). Rows of the layer: "views made, one a first level of a texture", "entries of
  views changed at a commit", "NOT SHOWN: ..." by reason, and "from a view's rewrite to the
  commit of the list with its levels: microseconds in all / the longest": the one wait of ours
  between the game's showing of a level and a draw that finds it. Nothing reads the entries
  before the heap of views is the layer's. The time rows are deleted with the two beside them
  (the game's call waited, untiled inside the call) when the read is ours.
- **Textures of layers** (26 Dec; `resources/tiled_levels.rs` `untile_level_of_a_layer`,
  `graphics-layer/metal` description with a layer count, WinMac patch 0100 for the fifth word, which
  has to go in with the commit). The flat code with a layer in three places: the layout, the
  change of tiles, the blit (`docs/textures/texture-loading.md` 7.16). Rows: "described: flat with N layers,
  sga's kind number K" (which numbers textures of layers have: a cube is not told apart
  yet; deleted when a run has said it), "NOT BROUGHT: A LAYER THAT LIES PAST THE BYTES THE
  GAME COUNTS FOR THE TEXTURE" (deleted with the other "NOT BROUGHT" rows, step 8), and
  "NOT OURS: a volume of W by H by D, ..." in place of "a volume" (deleted when volumes
  are built or left for good). The GPU trial of sparse kinds is deleted; its answers are in 7.16.
  Nothing of it was run in the game.
- **The count "first named"** heard one bind method of five in seams190, was moved to the
  fills, answered in seams196, and is deleted with its switch, rows and lines.
- **A second check on the CPU came and went** (the host's untiler on the same memory, WinMac
  patch 0094): in seams184 it compared 23 classes where the host's texture gave 22, because
  the host knows a streamed texture's resource only once a slot names it. Deleted, with
  patch 0095 taking the host's word out. The remaining classes are held at the first use
  (`docs/textures/texture-loading.md` 7.15).
- **The host's word, deleted 26 Dec by patch 0114** (WinMac patch 0087, no ABI change; `host_checks::StreamedTexturesOfTheHost`):
  the texture there is for a resource, looked up without making or touching one, kept alive
  until let go; its format, first level, levels given to an upload; the host's frame number.
- **What deletes it:** all of this goes when the streamed textures of the layer are the ones
  drawn from and a drive has shown every road and class equal: the file, the switch and its
  rows, patch 0087 with `StreamedTexturesOfTheHost`, `HearsTheBringing`, `RoundEnded` and
  `described_for_a_check` in the layer's file, `texture_with_its_levels` and `number_of` on
  the Metal side, the three rules above with `pieces_of_a_request` and
  `pieces_of_the_class_of`, and `streamed_format_of_a_metal_number`.
- **In the layer since this delivery:** how long the game's calls waited for the bringing
  thread and how long they untiled themselves, each in microseconds in all and the longest
  once (rows of `streamed_textures_of_the_layer`).

### The textures the GPU writes are the layer's own (24 Dec; built, GPU cases built and not run, never in a run)

- **Which.** A texture the game makes that `translation::target_textures::target_texture_of_the_layer`
  describes, placed in memory given or taken, sharing its memory with nobody. Everything else is
  refused with a named row (`live/target_textures_of_the_layer.rs`), and said so to `TEXTURES`.
- **Made.** `target_textures.rs` is the book (`TargetTextures<M: TargetTextureMaker>`): the texture
  by the game's object, made by library entry 21 and resident from its making; a view of the whole
  texture in another colour format of equal texel size (entry 22), made at the first pass that
  attaches it and kept with the texture. A depth texture is one texture in one format.
- **Attached.** `live/pass_targets.rs` and `live/clears_read.rs` put the texture and its format, or
  the reason there is none, beside every target (`TextureOfATarget::attached`);
  `pass/render_run/targets.rs` refuses a pass on a target without one
  (`TargetsRefused::NoTexture`) and keeps the colour formats for the pipelines of its draws.
- **Gone.** When the game gives its texture back the layer's goes at the moment of
  `ListsOfTheGame` then, and is let go once the lists up to it have run (`commits_may_have_run`).
- **Said to others.** A colour texture stands for the game's in `live/textures_of_the_game.rs`
  (copies, present, the upscale), a depth texture as a colour one; a copy with a side of two
  planes is refused by name (`NoListOfACopy::ASideHasTwoPlanes`).
- **Read and written by programs** (26 Dec; unit tests only, never in a run).
  `live/views_of_target_textures.rs` is an owner in the heap of views (`OWNERS` of
  `live/textures_in_the_heap.rs`). The device calls `a_view_is_written(record, resource,
  description, written)` for every view on a resource (`platform/view_records.rs`), after it
  wrote the record and before the heap hears of it. The resource is the object the device made;
  the game's texture that keeps it is noted at the texture's making. What the view shows is the
  rule of `translation/views_for_programs.rs`: levels, slices and format from the ten words of
  the description; the texture itself where the view is all of it, else a view made by entry 22
  and kept by the book with the texture. Each (texture, view) has one number, whose entry is said
  once; the record the heap hears next on that thread is the owner's by that number (a note of
  the thread, taken when asked). When the game gives the texture back every number of its views
  shows nothing in every slot, before the book lets the texture go.
  A cube and cubes in layers are views of Metal's cube types over six slices, or sixes of
  slices, of the texture, which is a flat texture in layers whatever sga's kind of it is (entry
  22; GPU case `six_slices_of_a_texture_in_layers_are_seen_as_a_cube_and_twelve_as_two`, run
  with Metal's checking on). The least level a view lets be read stands in the entry's third
  word as a float counted from the view's first level; the same part with another least level
  is another number.
  **The stencil plane** (a read view of the second plane, or in format 22 or 120, of a depth
  texture with stencil; 12 such views in run 23, in the tables of the sun's light, the
  gathered light and the exposure) is a view of the same texture in Metal's format of the
  plane, whole numbers without sign. The console's list of formats names the two formats
  with nothing in the first component and the plane in the second (green); Metal has it in
  the first, so the view is made with the first component read as the second
  (`TargetPixelFormat::StencilInTheSecondComponent`, `MTLTextureSwizzleChannels` in
  `native/library_target_textures.m`, library version 17). `records_said` says such a view
  is of whole numbers. Not run on the GPU; not checked there: what the view reads while
  its texture is the depth and stencil of the pass that reads it.
  Refused by name and counted (report "the views of the textures the GPU writes"): a view that
  reorders the components, a least level that is no number, the stencil plane of a format
  without one, a depth texture
  in a format that is not the reading format of its depth plane, a written view of a texture
  not made for programs to write. A written view of a plane of depth is left to
  `live/written_depth_planes.rs`.
  Read in the game's code (the one build): its maker of read views takes the shape from the
  texture's kind and layers, the least level from a whole number of the caller's, and the order
  of the components from a word of the caller's or the texture's (2 for the texture's own
  order). Fifty-five functions call it; which of them ask for another order of a texture the
  GPU writes was not read, so that stays a refusal until its row counts one.
  That a program declared for numbers reads a depth texture through an entry is held by
  `metal4/tests/depth_read_cases` (in `gpu_pass`).
  Not proved: that the game makes no view of a texture inside the function that makes the
  texture (such a view would find no texture noted and show nothing of these); that the
  translated programs clamp by the entry's third word (`docs/graphics-interface/layer-spec.md` says they read it).
- **NOT DONE.** The rule for a view in another format is proved only by the bounded GPU case
  of an sRGB pair.
- **GPU cases** (`metal4/tests/gpu_library_target_textures.rs`, two; `gpu_library_memory.rs`, the
  depth-stencil state): built, to be run by whoever runs GPU cases.

### Depth targets in one form and the planes programs write: what was read before the layer made them (C, history)

**Depth targets in one form, the compare step (25 Dec, built, not run).** A texture the
game says is a depth target and no render target gets one description
(`translation::target_textures::depth_target_texture`): Metal's depth format of the same
layout (`target_formats::pixel_format_of_a_depth_target`, WRITTEN DOWN as the colour table:
sga's 39 and 40 to 32 bits of depth, 53 and 55 to 16 bits, 19 and 20 to 32 bits with a
stencil plane; 24 bits of depth have no line), drawn to and read by programs, seen in
another format only with a stencil plane (the view of the stencil alone), private, one
sample, rows and columns. Refused and counted: one the game says programs write (Metal
lets no program write a depth format; this is the case the host answers with a second
texture and copies between the two), more samples, another kind of texture, another
format. With the same switch as the colour targets. seams128 (compared in the running
game): 35 depth targets of the kind, 16 equal to the host's in every field, 19 differing
in the usage alone, by intent (the host asks for views in other formats on every depth
texture, ours only with a stencil plane). Since then depth targets are offered like the
colour targets (built, not run); the comparison (`live/comparing_textures_the_host_makes.rs`)
is left for the mode that only compares. The first use of a kept texture now sees depth
targets cleared and drawn into; a kept texture read before it is written is named in the
report.

**Depth targets the game makes with the right to be written by programs (316 in seams128).**
Since 26 Dec they are depth textures of the layer's like the others (the refusal is deleted; below, "Depth in one form"). Before that they stayed the host's, which makes a second
texture for each (its log of seams128: 316, of them 312 of 16 bits of depth in nine shapes
from 128 by 128 in 6 layers to 2048 by 2048, and 4 of the size of the screen). What a check
of the layer counted of them in the running game, before it was deleted with its switches
(seams130, seams133, seams136): the state of writing by programs was asked of 8 of the 316;
24 were ever bound in a written view, every one of them also the target of a pass; 42 were
read by programs and never written. Three programs write them: one copies depth into every
texture of sga's format 55, one scales depth up into format 40 at 2304 by 1440, two write
the planes of the one texture of format 118. The numbers and the design from them are in
`docs/textures/texture-memory.md` ("Depth targets programs write").

**An offer stands with less usage than the host asks (25 Dec, built, not run).** In
seams130 the 19 depth targets without a stencil plane were not taken: the host asks for
them with the usage of views in another format, ours leaves it out, and the offer ended on
the difference. Read in the host's source, not compared in a run: it makes every view of
such a texture in the texture's own format (target views and views programs read alike;
the one view in another format is the stencil's, of a texture with a stencil plane, which
ours has the usage for). So where the host asks for exactly that usage on top of ours and
nothing else differs, the layer's texture is given
(`Counted::WordsGivenWithoutAUsageAsked`).

**A view programs write on a plane of a depth texture (26 Dec; the rule compared in the
running game, the design waits).** Decided: such a view is for the layer a texture of numbers in the format the
game gives the view, alive around the dispatch, the plane copied in before and back after
in the same list; no program is recognised. The game says which views these are where it
makes them: the maker of a written view on a texture, known by its shape alone
(`written_view_make`; in this image exactly one function has the shape). Discovery
witnesses in it where the description keeps format, plane, mip and layers, and the maker's
own numbers for the three conversions (`resources/written_view.rs`): the first plane of a
depth of 16 bits, with or without stencil, becomes numbers of 16 bits; of a depth of
floats, floats; the stencil plane, numbers of 8 bits. Compared in the running game by a
report at the maker, deleted since (seams140): 1,089 views made as the texture is and 317
as numbers (format 55 to 56: 312; 20 to 41: 2; 40 to 41: 1; the depth plane of 118 to 56
and its stencil plane to 62: 1 each), none outside the rule. The rule and its witnesses
stay in discovery; nothing in the layer reads them yet.

The two copies are one command each: a box as bytes with the plane on one side
(`seams_metal4::list::Command::CopyTextureBoxAsBytes`; GPU cases in
`metal4/tests/depth_plane_cases`, run on the GPU with Metal's checking on, but for the
case of a pass before the list, built and not run). The order they need, from Metal's
documentation, with a case each for the two towards the queue: inside the list's encoder,
blit before dispatch for the copy in and dispatch before blit for the copy back; towards the
queue, the copy in waits for fragment work before it (a pass that drew into the depth
texture) and fragment work after the list waits for the copy back (a pass that tests
against it).

**The 316 waited until the layer fills the argument tables itself** (decided 26 Dec). It
does now: the host stages nothing and keeps no two forms for a list of ours. What the rule,
the two plane copies and the design need is an entry of ours in a table of ours, so that
the layer says which texture a written view's entry names for the length of one dispatch:
a line in `live/textures_in_the_heap.rs::OWNERS` for these textures. Until it stands they
keep the refusal above.

Format 118 (a depth of 16 bits with stencil; one texture, 1344 by 840) stays the host's
until `render_pipeline` is ours: the host makes it as Metal's depth of floats with stencil
(read in its log of seams133: Metal format 260), its pipelines are made for that format,
and numbers of 16 bits are not the bytes of a float plane. In a layer without the host it
is two textures, a depth of 16 bits and a stencil of 8.

### What the queues stand at, and the line of a standstill (B, 24 Dec)

Unit tests only; not yet in a run.

- **Why:** run 6 and run 7 stood still in the world: the game's render thread spun in its
  wait for a fence (it reads the value at the address the fence object names, with no time
  limit), its submit thread slept, and the game's own watchdog ended the run after thirty
  one-second rounds without a heartbeat (read in the one build that exists). The layer held
  a signal it had not paid (repaired in `submission/submitter.rs` and
  `platform/game_queues.rs`), and its report said nothing of it.
- **The report part `queues_of_the_layer`** (`live/queues_of_the_layer.rs`): a `watched` row
  of counts and a line `state queues_of_the_layer: ...` of words. Of the Metal queue: commits
  made and run, and the first error of a commit in Metal's words. Of each queue of the
  game (`submission/state_of_the_queues.rs`, read off the order): lists and signals handed
  in, entries taken, entries waiting, what the first of them waits for (a value in the
  game's memory with what is there now, or a fence) and since when it was handed in, and
  the fence signalled last with the value asked and the value it stands at. Of the native
  library (`metal4/src/native_library/calls_inside.rs`): calls inside it now, pipelines
  being made among them. The number of pipelines that wait in front of the maker is the
  host's; the layer sees a pipeline when `PipelineOfTheLayer::make` is called.
  Three rows in capitals say whether the game closes a list on another thread than the one
  that recorded it (`submission/lists_of_the_game.rs`, `OutOfOrder`): a render pass or a
  run of dispatches is held by the thread that records it (`live/render_pass.rs`,
  `live/compute_pass.rs`, thread-local) and goes into its list when that thread does
  something else or closes the list; a close on another thread finds nothing, and the
  pass is put late: after the close (it still runs, last), or after the submission (it
  runs with the list's next submission, or is dropped when the list is begun anew). All
  three 0: the assumption holds and *the rows go*. Any above 0: passes are to be held by
  their list, not by their thread, and the rows go with that change.
- **Never waits:** the queues are read with a try of their lock; while a call holds them
  (a commit being encoded) the line says so, and the calls inside the library say which.
- **The line on stderr** (`live/standstill.rs`): once frames have been shown and none has
  come for 5 s, and after every 5 s more, `seams: no frame shown for N s, the last was
  frame F: <the state line>`. The same thread says the first error of a commit when Metal
  reports it; before, an error was read only when something was handed in or owed
  (`the layer commits nothing more: GpuError: ...`).

### The frame book (C, 26 Dec; module 8)

Unit tests, and one bounded GPU case run with Metal's debug layer; nothing ran in the game.
`src/frame_book.rs` with `frame_book/described.rs` and `frame_book/written.rs`. It describes
what the layer commits, never a comparison.

- **Where it hears:** in `platform/metal_queue.rs`, where every piece of work is committed
  and where a frame is shown. Nothing of the game is read. The book's lock is taken by a
  committing thread only.
- **Always on, in the run's report (`frame_book`):** for the frame shown last and for the
  run: render passes, compute pieces, upscales, words, bytes carried with the lists, targets
  cleared, draws (and of them those whose counts the GPU reads, and mesh draws), vertices,
  instances, triangles, pipelines set, barriers, dispatches and threadgroups, copies by kind
  and bytes copied between buffers, ray commands, steps. The counts are made by the
  recorders of `metal4` as each command passes them once (`metal4/src/counted.rs`,
  `RecordedList::counted`): a match and an addition a command, and an addition of the sums
  a piece at the commit. No list is read back for it. The row also says the microseconds
  the book itself took.
- **One whole frame as text:** with `SEAMS_FRAME_BOOK=<file>` in the environment, whenever
  that file is not there at the end of a frame the next frame is written to it; delete the
  file for another. Every piece in commit order with:
  - **the place in the game** a pass was begun at (`live/places_of_passes.rs`; the word goes
    with the list, `RecordedList::from_the_place`, set in `live/render_pass.rs`);
  - **its targets**, each with size, layers, levels and Metal's number of its format as the
    layer's book of target textures says them by the handle when the file is written, and
    what happens at start and end; a handle the book does not hold then is said so;
  - its counts and the distinct pipelines it sets (the list is read back for the targets
    and pipelines, for a whole frame only);
  - **its time on the GPU**, begin and end in milliseconds from the frame's first piece:
    the commits of such a frame are committed timed, the GPU notes its clock in front of and
    behind each piece (`MTL4CounterHeapTypeTimestamp`, `writeTimestampIntoHeap:atIndex:`,
    library entry 57, library version 9). The file is written when the GPU has run them
    (at most 30 frames are waited, a number not measured). The frame's busy time is the
    intervals laid over one another, not their sum. While no frame is written down no heap
    is made and no timestamp is written;
  - then the frame's sums, then **what was left out by name**: every row of the run's report
    that grew while the frame was recorded, refusals (rows in capitals) first. Those rows
    are counted where a list is recorded and the frame is cut where lists are committed, so
    a row can belong to a neighbouring frame.
- **Not in it:** the vertex and the fragment work of a pass apart (Metal gives it on the
  render encoder, `writeTimestampWithGranularity:afterStage:intoHeap:atIndex:`; the clock
  is read around a piece here); a place for a compute piece or a clear (only
  `render_pass.rs` gives its lists one); JSON.
- GPU case: `metal4/tests/gpu_library.rs`,
  `a_timed_commit_gives_the_gpus_clock_around_each_piece_once` (run 26 Dec, passed).

### Pictures of a frame, in the frame book (C, 26 Dec; first form: targets of render passes)

Unit tests; the native library compiles with the change; the one GPU case is written and
NOT RUN; nothing ran in the game. A tool for finding where a frame goes wrong. It goes, with
its rows and its request file, when the picture of the layer is right in play and the
coordinator says no fault needs it; the copy of a depth plane into a buffer goes with it.

- **Asked by a file**, only where `SEAMS_FRAME_BOOK=<book>` is set: `<book>.wanted`, looked
  for once a frame (one read that fails), taken away when read, so it may lie there before
  the game starts and be put there again in play. One request at a time; a second while
  one waits or runs is counted and left out. One line:
  - `every target` or `every target after <count> draws`: the next frame the book can write
    whole, once a frame of more draws than the count was shown, is written to
    `<book>.frame<number>`; behind every render pass each target the pass stores is copied
    out, said in a line of the pass (`held behind it:`) and written as
    `<book>.frame<number>.pictures/<piece>_<place>_<target>_level_layer_metal<format>.exr`:
    OpenEXR, not compressed, floats of 16 bits where they hold every value and of 32 bits
    else (`frame_book/exr.rs`); Preview opens them, and any tool for such files sets the
    exposure. Two requests in one run give two books that can be laid side by side by place.
  - `every target of <frames> frames` (with `after <count> draws` behind it or not): that
    many frames in a row, each in a file `<book>.frame<number>` of its own: one line for
    every piece (`piece 0012 from +0x...: render pass`, `compute`, `upscale`) and one for
    every target with its numbers, taken over all texels; the pictures in
    `<book>.frame<number>.pictures/` are small, every n-th texel of every n-th row, about
    320 wide. It does not use the book's whole frame (which waits for the GPU's times
    between two frames): no times and no counts in these files.
  - `watch <frames> <place> <place> ...` (places as the book says them, `+0x...`): for that
    many frames, lines only, in `<book>.watched`, for the targets of every pass from one of
    the places; at most 48 copies a frame (not measured). A target the pass keeps at its
    start is also copied in front of the pass, and the line says whether its bytes are the
    ones the last copy of that level and layer saw (a hash of the bytes), by frame and piece.
  - `inputs of <place> [<place> ...]`, with `for <frames> frames` and `after <count> draws`
    behind it or not, in this order (`frame_book/inputs.rs`): what the first draw or dispatch
    of a frame recorded at each place READS, written to `<book>.inputs`. A place is a pass's
    for its draws and the call's for a dispatch, as the book says them. Said: the pipeline
    object; every root constant word; every root buffer with its address and its first 1,024
    bytes as hex words and floats; every table slot by slot as the layer's heap of views
    holds it (`live/heap_of_views/said_of_slots.rs`): the mark and its reason, a buffer with
    its address for the GPU, size, stride word, the game's address and its first 256 bytes,
    a texture with its owner, the owner's number, its handle, and its size and format where
    the owner is the views of target textures. What shows nothing, is marked or cannot be
    read stands in capitals. The bytes are the CPU's when the piece is recorded
    (`live/inputs_of_a_piece.rs`, read only where the system says the pages can be read);
    the GPU may see later bytes. Limits: the slots of a table are those a fill or a build
    was heard writing (a table nobody was heard writing has its first slot alone), at most
    256; no name of the translated program (the layer knows the pipeline by the game's
    object); no size or format for a streamed texture or a plane of depth; the samplers,
    vertex buffers and targets are not said. While no request is on, who records asks one
    flag. Nothing of it ran in the game.
- **The views of two marks, through the whole run** (`frame_book/marked.rs`): "a buffer with
  no size of an element" and "a texture none of the layer's owners has". Rows `marked: kind
  n, ...` of the report `frame_book`, and the same at the end of a request for inputs in
  `<book>.inputs`: for the 32 kinds a table was staged with first (a kind made and never
  staged is counted, not said: in run 23 the streamed textures' views of single levels
  used up the kinds; 2,048 kinds are kept), each way one was made with how often, and each
  place that staged a table holding one with how often (at most 8 of each a kind). A way
  of making says: a read or a written view, on a resource or of memory at an address (both
  of the device's ways are followed, and a record that lies outside the heap too); the
  resource's dimension, size, levels, format, samples, layout, flags; the view's words
  (`platform/view_records.rs`); and what each owner of textures said of it
  (`live/owners_asked.rs`): which texture of the game's has the resource and whether an
  owner said a texture for it, why the textures the GPU writes made none, what their
  views said of this view (a number, on no texture of theirs, REFUSED with the reason,
  its texture went), and whether the view was made inside the game's building of a view
  and what the streamed textures said of that view. A kind staged whose making nobody
  heard says so in capitals. A slot of a table
  is a copy that keeps of its view only the four words a program reads as numbers, so a
  kind is the views of the same four words; a buffer without a size of an element reads
  as four zeros, so those are one kind with every way they were made. Not said: the usage
  and the memory kind of the game's resource (the device is told neither). Cost, ONLY WHERE
  A FRAME BOOK IS NAMED (`marked::follows`; without one nothing is followed and the rows
  are not there): a look at the mark for every record made, a place noted for every draw
  and dispatch, and a walk over the table at every staging of a table with one of the two
  marks. All of it goes when the two marks are at 0.
- **A line says**, for each component: the least, the middle and the greatest of the finite
  numbers, and in capitals how many are no numbers or infinite. Fractions as fractions,
  whole numbers as themselves, floats as they are, sRGB not made linear
  (`frame_book/texels.rs`). The depth plane is read as the floats (or the 16 bits) it holds.
- **How it is copied** (`platform/pictures_of_the_queue.rs`, decided in
  `frame_book/pictures.rs`): a commit with something to copy is committed piece by piece;
  each copy is one commit of its own (`CopyTextureToBuffer`) that is waited for, at most
  five seconds (not measured), into shared memory made for that commit of the game's, as
  large as its greatest copy and at most 96 MiB (not measured), and given back at its end.
  The number the submission hears is that of the last copy, so what the pieces name is held
  until the copies have run. A copy not seen to run stops the request, and its memory is
  not given back (the GPU may still write it): counted.
- **Off:** one load of a flag a commit; no other path.
- **In `metal4`:** a texture of depth may be copied out into a buffer, its depth plane as
  bytes (`metal4_buffer_copies.m`; `MTLBlitOptionDepthFromDepthStencil` for the format with
  stencil, as `MTL4ComputeCommandEncoder.h` asks). Into a texture of depth nothing is copied
  from a buffer, as before.
- **NOT COPIED**, said in the line or counted (rows `pictures: ...` of `frame_book`): the
  stencil plane; a texture of samples; the packed formats of 16 bits; a level of more bytes
  than a copy brings; a target that is not in the book of target textures (the back
  buffers); a target the pass discards. **Not there yet:** the small buffers dispatches
  write, and what a pass or a dispatch only reads.
- **What dispatches write:** while a request waits or runs, the recorder of dispatches
  (`live/compute_pass.rs`) says with each run the textures of the layer's behind the written
  views of its dispatches, each with the place its dispatch was called from
  (`live/textures_dispatches_write.rs`: the views in the context's slots by their records,
  and the written slots of prepared tables, both through the heap of views; of the owner
  "the views of the textures the GPU writes" alone). The list carries them
  (`RecordedList::with_the_textures_its_programs_write`, not sent to the native side) and
  a compute piece now has the place of its first dispatch. They are copied behind the run,
  not behind each dispatch: the first level of the first layer, or of every plane of a
  volume (planes one under another in the picture), named `written <n>`. A run recorded
  before the request was read says none. Consistent with the one build only; not seen in
  the game.
- GPU case, written, not run: `metal4/tests/gpu_library_target_textures.rs`,
  `the_depth_plane_of_a_depth_texture_with_stencil_is_copied_out_as_floats` (one clear of 64
  texels and one copy).

### A commit that goes wrong is named, and records beyond a bound are in the report (runs 28 to 30; built, not run)

**The two faults.** (1) Runs 28 and 30: one commit ended in a GPU timeout
(`kIOGPUCommandBufferCallbackErrorTimeout`) after two to four minutes of driving, with and
without the slots that follow memory; nobody could say which commit. (2) Runs 25 and 29: a
call into the native library came back with the status 0xC0000005, an access violation
inside the native code, which Wine hands to the caller with the native stack gone; the
message said "no such entry". Run 29 repeats it with `every target` asked while textures
stream in.

**What is said now.**
- *An error of a commit*: the native queue keeps the number of the commit whose feedback
  brought the first error (`SeamsLibraryProgress.failedCommit`); `platform/commits_kept.rs`
  keeps the pieces of the last 512 commits (kind, place, words; a choice, not measured);
  the line "A COMMIT ENDED IN AN ERROR" and "the layer commits nothing more" say
  `commit N of K pieces: 1 render pass from +0x… (… words), …` in front of Metal's words.
  **Metal 4 does not say which piece did not finish**: `MTL4CommitFeedback` has the error
  and two times, nothing by encoder (header read, macOS 26 SDK). To narrow it further, the
  same scene with the frame book's pictures commits each piece alone.
- *A fault inside the native code*: the encoder writes where it is into four words of the
  commit's own words as it goes (`native/metal4_where_a_commit_is.h`: the piece, the word
  its command begins at, the command's kind, the last handle looked up; a few stores a
  command), and `NativeLibrary::commit_timed_or_not` reads them when the call does not come
  back with 0 (`native_library/commits_said.rs`). Every other entry names itself and the
  status. Nothing is retried or skipped: the process still stops there.
- *Records of counts* (`live/records_bounded_on_the_gpu.rs`, report "records of counts
  bounded on the GPU"): the counts the step kernels always kept on the GPU and nobody read
  (beyond a bound, beyond the budget of the list, rows above 65,535), the greatest row of
  mesh threadgroups within the bound, and the first eight found with the place of their
  piece and their numbers ("first difference" line). The place reaches the kernel as a
  word in the commit's upload block (`addressOfThePlaceOf:`). If mesh records hold
  garbage (shards, a draw of up to 1,048,575 threadgroups), these rows show it in one run.

**The coordinator's reading of the crash (a list let go between the pieces of one submit),
checked by reading, not found.** What a list names is let go by moments of recording, not
by commits: `submission/lists_run.rs` is told a moment has a commit only under the
submitter's lock, when nothing submitted waits, with the last commit of the whole
submission, copies included (`pictures_of_the_queue` returns `queue.last_commit()`). The
paying thread calls `commits_may_have_run` at any time, which only reads what was told.
The native `giveBack` counts one commit ahead, which is enough only because Rust gives
back after the moment has run. So the entry and the handle that faulted are not known;
the next such crash names them.

**Answers on late-filled memory** (the per-thread allocation the cull's arguments lie in):
nothing of the game's memory is read or copied when a dispatch or draw is recorded. The
record of a dispatch and of a mesh draw is read by the GPU, by a step in front of its
dispatch or its pass, at the layer's address of the game's pages; root buffers are a pair
of slots and an offset; tables are slots; only the constants are words, and those the
game gave its context by value. What is fixed at recording is the address, and a view's
length as it was when the game wrote the view. All steps of a pass run in a compute pass
in front of it, behind a queue barrier against earlier dispatches, also where a pass goes
on in a list of its own, so each pass copies the records as the work before it left
them. That barrier now also names aliased memory (`MTL4VisibilityOptionResourceAlias`),
as every other barrier of the layer does: the step reads the record through the layer's
buffer over the pages, the dispatch may have written it through another.

### The freeze of runs 23 and 24: a circle in the list of a view's copies (repaired; not run)

Run 24 stopped at frame 12297 (run 23 very likely the same at 6413): no frame for 30 s, then
the game's own watch ended it. A sample of the threads showed the thread of the streamed
textures walking the copies of a view's own slot for ever with the lock of the textures
held (`heap_of_views::book::write_again_the_slots_showing`), and everyone else waiting.

Cause (`live/heap_of_views/copies_of_slots.rs`): taking a slot out of the list it was in
and putting it in another were two steps with nothing held for the slot between them. Two
threads writing ONE slot at once both took it out and both put it in: a circle in one list,
or one slot's links followed by two lists.

Repair: who writes something else at a slot holds the lock of THAT SLOT
(`CopiesOfSlots::write`, a kind of lock of its own) from before the slot leaves its list
until what it holds is written and it stands in the list it belongs to; `put_in` takes
only such a slot. Order of the locks everywhere: the slot being written, the textures, an
own slot. So what a slot holds is of the list it ends in, also against a record made there
and against "shows no texture". The test writes the same eight slots from six threads and
gave the circle within 20 ms with the slot's lock left out.

Not settled, and no danger to the lists: a slot read as the source of a copy while another
thread writes something else at it.

### Second views of textures programs write: whole numbers read as floats with a shared exponent (built; not run)

Run 23 was dark: the sun's light, the gathered light, the surface lighting, the exposure
and the sky read slots marked "a texture none of the layer's owners has". The stencil
plane and format 86 (above and below) were two causes, and run 24 showed them repaired:
characters and sunlit ground are lit. The sky, the bounced light and everything in shade
stayed black, and the marked rows of run 24 (book 24, `b.inputs`) named the one cause left:

- The game writes some textures as whole numbers of 32 bits through the view the texture
  keeps and READS THE SAME MEMORY through a second view it builds, of format 67 (floats
  with a shared exponent, 9/9/9/5 bits, 32 bits a texel too). Seen: 32 by 32, 192 by 108,
  1344 by 840, 2048 by 144 with four levels, 2304 by 576, 1280 by 320, 504 by 316, 2048
  by 2048, a cube of 128 and volumes of 42 by 27 by 64 and 128 by 128 by 8.
- The game has the device write that second view as a view of MEMORY AT AN ADDRESS (+0x230),
  with a description of what lies there instead of a resource, from inside its builder of
  views. Nobody owned such a record. 3,012 buildings of a view beside the kept one of a
  texture the GPU writes were counted in run 24.

The rule, general and not of format 67 or of these sizes (`live/views_of_target_textures.rs`,
`a_view_of_memory_is_written`, told by `platform/view_records.rs` before the heap hears of
the record):

- The texture is the one whose view the game is building on that thread
  (`streamed_texture_calls::texture_of_the_view_being_built`): the building call names it,
  nothing is searched by address. Outside a building, or for a texture that is not one the
  GPU writes with a texture of the layer's, the view is left to the other owners.
- The view must name its texture's memory whole: the same first byte (the address of the
  object the device made), the same width, height, layers or depth, levels, and volume or
  not. Else: "REFUSED: a view of memory that is not its texture's", counted in the report
  of the owner, with both sets of numbers for the first one.
- Then it is a view like one on a resource: format, shape and levels from its ten words
  (`translation/views_for_programs.rs`), made by the book of target textures as a Metal
  view of the same texture (same bytes a texel, else refused), a number of its own in the
  heap of views that shows nothing once the texture went, exactly as the kept view's. A written view of memory at an address (+0x238) takes the same way.

Metal, read in Apple's documents (`makeTextureView(pixelFormat:)`, `MTLTextureUsage`) and
`MTLTexture.h`, not run: all colour formats of 32 bits may be seen as one another; a view
of another component layout needs the usage "pixel format view" at the making, which the
layer gives every colour texture the GPU writes; the view shares the storage, no copy. The
documents name no limit by type of texture (flat, layers, cube, volume) and none for the
atomic usage. The cost is in the usage, paid already: no lossless compression of the
texture (the atomic usage alone costs the same). What only the GPU can say is the case
`metal4/tests/gpu_shared_exponent.rs` (flat, six layers seen as a cube, a volume; a
texture made with read, write, view and atomic; WRITTEN, NOT RUN).

Order: Metal 4's barriers name stages, not textures or views. Each list of the layer
waits for every stage of the queue before it (`metal4_work.m`; the building of ray structures
only where it reads them, `waits_for_ray_structures`), and inside a list the
game's own barriers between a writing and a reading dispatch are sent as they come. So a
write through one view and a read through another of the same texture are ordered like
any two uses of one texture; nothing is kept by view.

NOT BUILT, on purpose: the other way round, a second view of a STREAMED texture ("VIEW
BUILT: NOT THE VIEW THE TEXTURE KEEPS, OF A STREAMED TEXTURE OF THE LAYER'S", 390 in run
24). None of the kinds staged in book 24 is one of them.

### Written planes of depth around a dispatch (C, 26 Dec)

Unit tests and reading of the one build; nothing ran in the game, and the one GPU case is
written and not run.

A view programs write on a plane of a depth texture is shown to programs as a texture of
numbers of the layer's own, and a dispatch that has such a view in its tables copies the
plane into it before and back after.

| Piece | Where | How it is held |
|---|---|---|
| the texture of numbers | entry 56 of the layer's native library (`TEXTURE_PROGRAMS_WRITE`, library version 8; `metal4/src/native_library/textures_programs_write.rs`, made by `seamsMakeTargetTexture`) | resident from its making; the book of written planes holds it and lets it go with the view or the depth texture; given back when the lists recorded by then have run (`live/given_back_after_lists.rs`, also what the copies' staged buffers use now) |
| what the slot of the view shows | the book is an owner of textures in the heap of views (`live/textures_in_the_heap.rs`, `OWNERS`): nothing until the texture is made, its id from then on, nothing again from when it is let go; every copy a fill made is written with it | never the id 0 |
| when it is made | at the first dispatch that has the view in its tables (317 such views made and 24 written in a drive) | once for a record, under the book's lock |
| which views a dispatch has | `live/compute_pass.rs`, `written_planes_of`: the views in the context's written slots for a table made from a layout; for a table other code prepared, what the heap of views shows at the written slots of the program's layout for that bank (`heap_of_views::texture_shown_in_a_table`) | |
| the copies | `ComputeRun::copies_given_whole`: in front of the dispatch and behind it, waiting for all the run holds | |

A dispatch that cannot have its planes is not recorded and is counted in capitals by reason
(`DISPATCH REFUSED: ...` in the report `written_view_make`, `LEFT TO THE GAME: A WRITTEN PLANE
OF DEPTH IS NOT COPIED` in `compute_passes`). The road "runs as before without a maker" is
deleted: the route takes a maker, not maybe one.

Only consistent with the one build, not compared in a run:

- The record the heap of views hears being made while the game's maker of written views
  runs, on that thread, is the view's own. Held against the view after each call and counted
  in capitals where more than that one record was made (`A RECORD THAT IS NOT THE VIEW'S ...`).
- The program's layout of a bank says where things stand in a table other code prepared for
  that bank. Read: the game's flush takes the layout word of every bank with a table
  parameter before it looks whether a table was prepared, and the binding of a prepared
  table takes its bank from the table object's own layout word.

NOT COVERED: a draw whose program writes such a view. Its slot shows the texture of numbers
(or nothing while none was made) and the plane is not copied. Nothing counts it.

GPU case to run (bounded, one texture of 4 by 4 in three layers): `metal4/tests/gpu_library.rs`,
`a_texture_programs_write_is_made_with_an_id_and_none_of_a_description_that_writes_nothing`.

### The game's copy function answered whole (C, 26 Dec)

Read in the code of the one build and proved by unit tests of the logic; nothing ran.

One function of the game makes every copy of buffers and textures, for both kinds of context
(`copy_body`; `copy` and the method `copy_resource` lead into it). With the point
`copy_answered_whole=answer` of its seam the layer answers the call and **the game's function
is not run** (`live/copy_pass.rs`, report `copy_answered_whole`).

| What the game's function does | Who does it now |
|---|---|
| opens a list where the context has none | the game's opener, called on the list block as the function calls it |
| sends the barriers the context has gathered | the game's sender, called the same way |
| asks the device's list for the copy (three of its methods) | a list of the layer's, put at this point of the game's list (`PassHost::insert`) |
| stages bytes of the CPU's memory: scratch of the context given back at the end, or above a size a buffer made, locked and destroyed for the call | a buffer of the layer's own library, given back when the lists recorded by then have run (`ListsOfTheGame::moment`, `lists_run`) |
| asks a function of the game where the rows of a texture in plain memory lie | the same function, called (`copy_parts_describe`, `copy_part_place`, found where the copy function calls them); the record it fills is read by four witnessed places |
| writes state into the context, counts | nothing: it writes none and keeps none |

| The game asks (a drive, seams202) | Made as |
|---|---|
| memory of the CPU to a buffer, 22,263 | the bytes into a buffer of the layer's own, one copy from there |
| buffer to buffer, 623 | one copy between the buffers the book of the game's memory holds |
| texture to texture, one format 10,486, two formats 1,420 | the list `pass::copy_host` makes, the textures from `textures_of_the_game` |
| a texture in plain memory on one side, 3,118 | one copy for each part between the texture and a buffer of the layer's own, see below |
| memory of the CPU to a texture, 0 | not made, counted |

**A buffer of constants** keeps in its address word the place of its record of constants
(read in the code that makes a buffer: with the usage of constants it takes a record from
the game's stock, has the device make a record of constants of its address and size there
at +0x88, and keeps that place). The game's copy function hands its list, for either side,
the object the device made for the buffer and a place inside it, so the bytes begin where
the game placed that object (+0x428), which the object says (`resource_object::said_of`):
`copy_function::asked_byte_copy` takes that address for a buffer of constants. Run 8 counted
these copies as not made. Not compared in the running game: that the address the game
placed the object at is the one its record says (the same register in the code read).

**A texture in plain memory for the CPU on one side** (a buffer of the game's in the upload or
read-back heap that sga calls a texture). The book of the game's memory holds no buffer for
such rows (run 14: 21,988 asked, none made), so each part goes through a buffer of the
layer's own, made with the bytes between the part's first and last texel:

- rows INTO a texture of the GPU: the rows are put into the buffer when the copy is asked,
  as the bytes of a copy from the CPU's memory are; the buffer goes back once the lists of
  then have run (run 14: formats 28, 29 and 41, 64 texels wide, about one each a frame);
- a texture of the GPU INTO rows: the list writes the buffer, and `live/rows_read_back.rs`
  writes the rows by the CPU once that list has run: before a fence of the game's is paid
  (`platform/around_the_queues.rs`), before a lock of such a texture for the CPU returns
  (`live/locks_for_the_cpu.rs`), and at the next copy asked. Only the texels of the copy
  are written, row by row: between the rows of a copy narrower than its texture lie texels
  it does not touch. What waits for a texture is dropped when the game releases it
  (`live/texture_lives.rs`), under the lock a write is made under, so nothing is written
  into memory the game has freed. Report `rows_read_back`; its row in capitals counts a lock
  that came before the list had run (the rows are then as they were: it does not wait).
  Who asks is not read yet (the game's copy function has 77 calling places): the report
  counts each read back by the place its call returns to and the texture's shape, at most
  32 kinds. Those rows go when the readers are named here.

**Where the rows are.** The memory word of such a texture is 0 (run 20 crashed on it at the
first copy). Read in the game's function that opens a lock: for a texture it asks the object
the device made for the bytes (method +0x40, `platform/resource_object.rs`) and adds the
first byte of the part. The copy takes the same address (`resource_object::said_of`, in
`copy_pass::memory_of_a_texture_in_plain_memory`); a texture without an object, or an
object without bytes, is refused with a count of its own.

**Every buffer of the layer's own a copy names is made resident when it is made**
(`copy_pass::buffer_of_the_layers`). Until 24 Dec the buffer staged for a copy from the CPU's
memory was in no residency set (42,397 such copies in run 14): what the GPU read from it
was not looked at. Giving a buffer back takes it out of the set.

Nothing of the two directions ran on the GPU yet: no case, no game. Owed: a bounded case
with a texture, rows in and rows out.

**Not made, each counted in capitals by its reason:** a buffer of constants the device made
no object for (the game's function would hand its list no object either); bytes the book of the game's memory does not hold whole in
one buffer; a texture nobody has (`textures_of_the_game`); rows of a texture in plain memory
with more than one mip or layer (the game's function places a part by its number among the
parts described, so it is asked only where that is the texture's own); rows with two formats;
both sides in plain memory; memory of the CPU to a texture.

**In a file of the lead's:** `memory/book.rs` and `live/memory_of_the_game.rs` got
`buffer_bytes`, the buffer and first byte for bytes of the game, beside `for_the_gpu`.

**What it deleted (26 Dec).** The three points that made a copy in the host's place
(`copy_made_by_the_layer`, `byte_copy_made_by_the_layer`, `row_copy_made_by_the_layer`), the
check `copy_compare` of the layer's side, the three notices in `coexistence/` and
`pass/byte_copy_host.rs` are gone. Of the host the layer still asks one thing for a copy, the
texture of an object nobody of the layer's has (row `texture_of_an_object` above). The switch
`copy_answered_whole` goes when the game starts on the layer's own lists: from then the seam
answers without being asked, and the watch beside it (`copies`, `buffer_parts_in_copies`,
`copy_forms`) goes with the host's lists. The comparer on the GPU is gone too
(`metal4/src/copy_compare.rs`, `native/metal4_copy_compare.m`, the test host's half): the GPU
cases of the copies (`metal4/tests/copy_cases`) read what a copy wrote back on the CPU.

**Read after the delivery, in the code of the one build (26 Dec; nothing ran):**

- *The list the game's opener gives is begun anew before it is the context's.* The opener
  takes a list from one of two stores of the game's (one shared, one ring of the context's)
  and on both ways calls one small function that calls the list object's own method for
  beginning anew, the place `platform/list_object.rs` answers as `BEGIN_ANEW`; only then is
  the list written into the context. Whether a context can hold an open list that came
  another way was not read, and the copy no longer rests on it: the moment a buffer of bytes
  waits for is asked after its list is put, so the list counts for it however it was opened.
- *The two functions for the place of a part.* `copy_parts_describe` calls nothing and writes
  three 16-bit words into its record. `copy_part_place` writes its record and calls the
  game's function for the layout of a texture in memory, which is not without effect: it
  takes a lock of the game's, looks the description up in a store of layouts the game keeps
  for the whole process and adds what is missing, and **for a description it has not seen it
  asks the console's layout library** (`xg_xs.dll`: `XGCreateTextureComputer`, then two
  methods of the object it gets, the layout and the release). The game's copy function does
  all of this on the same thread, so the layer calling it is no new kind of call; but the
  library is the host's (row above).

### Textures with bytes of the game's memory, and depth in one form: the module as delivered (C, 26 Dec)

**Nothing of this ran in the game or on the GPU.** Proof is unit tests, the game's code read
in the one build, and a comparison of layouts outside the repository. The page is
`../TEXTURE-LOADING.md` 7.18.

| Piece | Where | Held by |
|---|---|---|
| a line for every console format Metal holds (63), and the 9 it does not, named | `translation/streamed_formats.rs` | unit tests; WRITTEN DOWN from the console's published list and `MTLPixelFormat.h` |
| every layout of the description: rows, blocks of 256 B, 4 KiB and 64 KiB in both orders, volumes in thick blocks of 4 KiB and 64 KiB | `resources/tiled_levels.rs`, `tiled_volume.rs`, `levels_in_rows.rs`, `streamed_levels.rs` | 129,010 layouts (94,276 of volumes, 23,478 of rows, 11,256 of flat blocks) held against the host's implementation outside the repository, 0 different |
| the mode of a texture read where the game decides it (`texture_describe`): flags, the mode's byte, the value that leaves it to the console's library | `resources/streamed_levels.rs`, four rules of discovery | read in the one build |
| a texture whole at its making (only an address, or placed at once in memory handed in; the GPU writes none of it) is the layer's from the building of its view; a new one where one stood replaces it | `live/streamed_texture_calls.rs` (`texture_view_build`, `streamed_requests_decide`), `live/streamed_textures_of_the_layer/notes.rs` | unit tests; the two functions are found by their shapes, each once in the build |
| levels that found no room wait and are brought when something is let go or a second has passed, coarsest first | `live/streamed_textures_of_the_layer/bringing.rs` | unit test |
| the maker is the layer's own native library | `metal4/native/library_streamed_textures.{h,m}`, `metal4/src/native_library/streamed_textures.rs` | built with the GPU tests; one bounded case written and not run: `gpu_library`, `a_volume_is_made_filled_from_a_staging_and_viewed_from_a_level` |
| a depth target programs write is the same one depth texture | `translation/target_textures.rs` | unit test |
| a written view on a plane of depth: a texture of numbers made at the first fill, the two copies around the dispatches, kept by the view's record and gone with the view or the depth texture | `translation/written_depth_planes.rs`, `live/written_depth_planes.rs` (seam `written_view_make`, rule `written_view_record`) | unit tests; the copy command and its order were run on the GPU before (`depth_plane_cases`) |

**Not kept, and why.**
- **Format 118 (a depth of 16 bits with stencil) is not made.** Whether the one programs write
  is ever a pass's target (answered 26 Dec from reports of runs): It is: in eight drives (seams133 to seams140, report
  `states_asked_of_depth_targets`, a check since deleted) the one texture of format 118 made
  with the right to be written by programs was seen among the targets of a pass at the pass's
  start, and in views programs read and write; it was never seen cleared. Compared in the
  running game, not read in the image. So it cannot be textures of numbers for good. The form right in both cases is two
  textures (a depth of 16 bits, a stencil of 8) with the written views as above; the views
  take either (`texture_of_the_plane` is asked by plane). What is missing is not here: a pass
  that attaches a second texture for the stencil (`metal4/src/render_pass.rs`,
  `metal4_pass_targets.m`, `pass/render_run/targets.rs`) and a book of target textures that
  keeps a pair without the host's adoption.
- **The written planes are called** (26 Dec): see "Written planes of depth around a dispatch".
  A draw that writes such a view is not covered.
- **The host's upload and untiling still stand in its source.** Patch 0114 takes away its
  maker for our textures, the check's services, and every road to its loading from a read
  view of placed memory. The code itself
  (`metal/texture.rs`, `mips.rs`, `metal/mipcard.rs`, `winmac-formats/src/texture.rs`) is
  also reached by textures on resource objects that copies fill, so it was not cut out.
- **Textures placed in memory that nothing on the GPU writes** (26 Dec,
  `../TEXTURE-LOADING.md` 7.20; 317 made in seams171). With memory handed in at the making
  they are the layer's (rule `texture_given_memory`). With pixels or nothing handed in sga
  takes the memory and keeps no address of it: the layer's once the device's method that
  places a resource tells `the_device_placed` (object, address); until it does, nobody's,
  counted in capitals at the making.
  A copy on the GPU into or out of a texture of the layer's is refused by name and counted
  (below). The rows go with the reports of the layer.
- **The texture of an object of the game's: one place** (26 Dec,
  `live/textures_of_the_game.rs`, report `textures_of_the_game`). It knows every texture the
  game makes that has an object, with its size, from the making to the giving back; an owner
  says what stands for one (`stands_for`) or that it cannot be named whole
  (`is_refused_by`). The copies between textures and the copies of rows ask it, and it is
  the `Pictures` of the present (`TEXTURES`). Where no owner said a texture the host is
  asked last (`CopyHost::texture_of`, through `ask_in_the_end`): the textures the GPU writes
  are still made at the host from the layer's descriptions, and the layer holds no handle
  of them. That asking, and the line in `windows_entry.rs` that sets it, are deleted when
  those textures are made by the layer's own library and their maker calls `stands_for`.
  Where nobody has a texture the copy is not made, counted by name; the game's own copy
  function still runs, since it also opens the list and sends the barriers, and what it
  asks of a list is then nobody's to make.
- **Not built, counted where met:** the console's modes that mix bits another way (numbers
  16 and up); elements of 12 bytes (formats 6 to 8); more than one sample a texel.
- **Taken, not read:** that the view a texture is built with shows it from its first level;
  that the console's library chooses blocks of 4 KiB for a volume; the layers of a written
  view on a texture of one layer.
- **A view of a volume from a level** is asked of Metal as for a flat texture; Apple's header
  does not say it of volumes. The bounded case above asks it.

**Deleted with it:** the switches `streamed_levels_against_the_host` and
`streamed_textures_alive` with their files, rows and rules of discovery; the mode of the
streamed textures "beside the host's" with its cap; `TextureNotMade::DepthWrittenByPrograms`;
in the host, by patch 0114, what the table above and "Not kept" name.

**What is new and what deletes it:** the seams `texture_view_build`,
`streamed_requests_decide` and `written_view_make` are the layer's hearing and stay; their
report rows (the "view built" rows of `streamed_texture_calls`, the rows of
`written_view_make`) go with the reports of the layer.

**Writes of the CPU after a view is built (26 Dec, `../TEXTURE-LOADING.md` 7.19).** Two seams
heard, `resource_lock_open` and `resource_lock_end` (`live/locks_for_the_cpu.rs`, report
`locks_for_the_cpu`; rule `cpu_lock_resource`, 0x30 in the one build, witnessed where the
opening first reads the lock). The end of a lock of a texture of the layer's brings the levels
it holds again. The seams stay; the report's rows go with the reports of the layer, and its
row in capitals becomes an end of the game then. Not excluded by reading: a write through the
address in a texture's memory field by code outside sga.

**Written down (also under "Still written down"):** the table of formats; the console's
numbers of its modes (`TiledMode::of_the_consoles_number`, `VolumeMode::of_the_consoles_number`,
`MODE_OF_ROWS`, `MODE_THE_LIBRARY_CHOOSES`).

**Rules of discovery added** (all read in the one build, values printed by `seams discover`):
`texture_description_mode` 0x8, `texture_mode_left_to_the_library` 0xff,
`texture_layout_mark_of_a_mode` 0x100, `texture_layout_of_large_blocks` 0x10a (all in
`texture_describe`); `written_view_record` 0x18 (`written_view_make`, the store of the record's
address into the view); the functions `texture_view_build` and `streamed_requests_decide` by
shape. **Removed** with the check: `streamed_request_pieces_wanted_shift`,
`streamed_request_pieces_had_bits`, `streamed_class_pieces_in_a_set_field`.

**Textures programs write (built 24 Dec, not run; no patch).** The same adoption now
takes a colour texture programs write, whether it is a target too (323 and 2 made in
seams200) or not (391): the host asks the layer before it makes any texture the GPU
writes, so only the layer's rule changed (`translation/target_textures.rs`). Refused and
counted by reason, and so still the host's: a format Metal lets no program write, volumes
and other kinds, more than one sample, a format without a line. Where the host asks for
another usage than ours the offer ends as before ("adoption: offers ended, the host asked
for a texture that differs"), but for a usage that is less than ours: Apple's table of
23 October 2026 lets a program write the sRGB forms on every Apple family from 7 on, the
layer describes the 6,646 colour targets of format 29 a drive so, the host asks for them
without the writing, and the layer's texture stands for it. Which formats a program may
write and which take atomic operations is read in that table
(`seams_metal4::pixel_format`); Metal does not report the atomic usage back on the texture
it made, so the GPU case compares the rest), and the rows "of the kind: ..." say how many of each kind
there were. All of it goes with the host's own textures.

**The adoption step (WinMac patch 0052, bridge ABI 54; compared in the running game,
seams122: 120 offered, 120 taken, 6,927 compared passes with a target of ours equal, none
different, no GPU error).** Switch `target_textures_of_the_layer=answer`. The comparison of
what the host makes with our description (seams110, seams116, seams120: every field equal)
and the limit on the number adopted are deleted with that run; the host still tells of its
makings (`TargetTextureChecks::tell_of_textures_made`), which nothing of the layer asks
now and which goes with the next patch on the host's half. What is knowledge stands in the
layer (`live/target_textures_of_the_layer.rs`): which textures are of the kind, the whole
description a texture is made with, that a texture belongs to one texture object of the
game, from its making to its giving back, and that a new object on the same memory gets a
new texture. The texture is made by the layer's native maker from the layer's words, with
memory of its own. The host's half is three things and is thrown away with the host: an
entry that takes the made texture among its objects, a question to the layer before it
makes a texture the GPU writes, and letting go of what it keeps for a memory when the layer
says an offer begins or ends. Where the host asks for another texture than ours (more
usage, other levels) or the maker refuses, the offer ends and the host makes its own;
where it asks for a memory an offer once stood for and none does now, it makes its own;
each is counted. The host's eviction needs no change: it lets a target go only when no
texture of the game's of that size stands at the memory. Report
`passes_on_textures_of_the_layer` counts the compared passes apart by whether a colour
target of theirs was such a texture: equal, different, not compared. A texture that owns
its memory (the bit at which the game does not ask for sharers is that bit) belongs to the
kind. Not built: a clear of a new texture of ours. It is made inside the host's look-up,
which has no place in the order of the lists; a clear with a place in that order is the
layer's own clear list at the game's first pass on the texture, a step of its own.
*Replaced by:* textures the layer hands to its own lists itself, once the passes that
draw into them and read them are the layer's.

**Whose key an adopted texture has, and written views by format (24 Dec).** The host keys a
texture by memory address, shape and element size and, for a target, drops it only after 300
frames unused (the launcher in use sets `WINMAC_METAL_TARGET_EVICT` and `_ANY` to 1 by default).
The layer does not take that key over: a texture of ours belongs to one texture object of
the game, from its making to the game giving it back and the last list that names it having
run. A new object of the game on the same memory gets a new texture, and the offer to the host
replaces what the host has at that memory each time; the host must not hand an adopted
texture out for another object. Report `written_views_by_texture_format` counts the binds
looked at of views programs write, on textures, by the texture's format: it says whether a
texture of a format Metal lets no program write (29) is bound for writing at all. The format
the view itself shows is not in it: the layer knows no place of one in that layout of view.
Built, not run.

### The present's picture and the planes of a video (C, 26 Dec; reading of the one build and unit tests, nothing ran)

The whole reading is `docs/graphics-interface/present.md`, "Third reading".

- **The back buffers are textures the game makes like any other**, with the layout flag of an
  allocation of its own, a render target that programs write too (the two such textures of
  seams202). `live/target_textures_of_the_layer.rs` makes a texture for them
  (`refused_for_its_memory`); before, they were refused, the present had no picture and the
  last pass of every frame no target.
- **A texture the GPU writes whose memory the game shares with others** gets a texture with
  memory of its own, counted by the row "made with memory of its own, where the game's shares
  its memory with others". The game uses sharers in turn and hands the memory over before
  each use. What it costs in memory no old run counted for the kinds written by programs.
- **The planes of a video** are textures of the layer's with bytes of the game's memory; the
  decoder writes each frame into that memory with no lock and no copy. The game's one word of
  it is the function that flushes the planes from the CPU's cache after each frame
  (`video_planes_flush`, found by its shape, once in the build; five rules of discovery read
  the player there). `live/video_planes_written.rs` hears it and has the planes' levels
  brought again; report `video_planes_written`. Written down, not derived:
  `resources::video_planes::PLANES_OF_A_SET` (five planes a set; the function multiplies by
  five with an instruction that has no operand). **Not routed yet**: the line in
  `live/windows_entry.rs` is the coordinator's to put in. What deletes the rows: they go with
  the reports of the layer; the seam stays.

- **A copy on the GPU into or out of a texture with bytes of the game's memory** is made once
  the texture is whole: a texture whole from its view is said as standing when a committed
  list has brought its levels, and a copy that names it before waits for that in the game's
  call (at most 250 ms, not measured; then refused and counted in capitals). Rows in
  `streamed_textures_of_the_layer`: "whole from their view and brought: said as standing...",
  "a copy asked for a texture whole from its view...". What the streamed book lets go is held
  until the game's lists recorded by then have run (row "let go by the book, held until...").
  The rows go with the reports of the layer. Details: `docs/textures/texture-loading.md` 7.20.

### Volumes that programs write (C, 26 Dec; unit tests and one GPU case, not in a game)

The first run on the layer alone counted 77 textures "kind of texture 3" not made: volumes the
GPU writes. Now made, for programs that write and read them:

- `translation/target_textures.rs`: a volume the GPU writes is Metal's volume
  (`ViewTextureType::Volume`), as deep as the game's (`TargetTextureDescription::depth`, a
  tenth word to the native maker; library version 14).
- **A volume that draws write** (13 in run 8) is made too. Nothing else had to change: the
  pass counts a volume's depth as its layers (`live/pass_targets.rs`), names one slice or,
  layered, the slices from the first (`pass/render_run/targets.rs`), and the native side
  gives Metal the slice of depth (`metal4_pass_targets.m`). TAKEN, NOT READ: that sga's view
  of a target names the slices of a volume's depth in the words of its layers. NOT RUN: a
  pass into a volume, neither in a GPU case of mine nor in the game.
- `translation/views_for_programs.rs`: shape 8, read (levels, least level) and written (one
  level). A written view names slices of depth; Metal has no view of some of a volume's
  depth, so it is made where it names all the depth of its level and **refused where it names
  less** ("a written view of some of the depth of a volume"). Not known whether the game
  asks for less; the count says so. What would replace the refusal is a texture of numbers
  for the length of the dispatch, as the written planes of depth have.
- The native maker and its views (`metal4/native/metal4_target_textures.m`,
  `library_target_textures.m`): a volume of one layer and one sample a texel, its mips counted
  with its depth; a volume is seen as a volume only, and nothing else as one.
- GPU case, run on the M6 with Metal's validation (26 Dec):
  `a_volume_is_made_as_deep_as_asked_and_a_view_of_one_level_of_it_is_a_volume`: sixteen
  texels copied into the second slice of depth of the second level are read back through a
  view of that level. NOT RUN: a program writing a volume (the cases have no program for it).
- Not looked at: copies of the game between volumes the GPU writes (`pass/copy_host.rs` names
  one layer), and the cost in memory, which the row "bytes of the texels standing now" counts.

### The depth of 16 bits with stencil, format 118 (C, 26 Dec; unit tests only, not in a game, no GPU case)

Two depth textures of the game have this format; nobody had a texture for them (run 8:
30,144 draws left out for their depth target, 324 dispatches for a written plane).

- Metal has no layout of 16 bits of depth with stencil (`Metal/MTLPixelFormat.h`: depth of
  16 bits, of floats, stencil of 8, floats with stencil; the 24-bit form is not on this
  device). The texture is made as **floats with stencil** (`translation/target_formats.rs`),
  one texture, so everything that stands for the game's format 20 stands for it: the
  target, the clear, the stencil read through a view, the read views (formats 119 and 120
  in `views_for_programs.rs`, `depth_view_entries.rs` by the same table).
- The written planes (`translation/written_depth_planes.rs`): the copy around a dispatch is
  of bytes, so the numbers of its depth plane are floats (4 bytes) and not the game's 16
  bits (format 56); the stencil's are the game's byte (62).
- **NOT THE SAME AS THE CONSOLE, said and not hidden:** depth is kept finer than 16 bits (a
  program that writes the plane reads back what it wrote, not one of 65,536 steps); and a
  **depth bias** counts in the smallest step of the format, far smaller for floats, so a
  bias set for a draw into this texture moves it less. The bias is given to Metal as the
  game says it (`translation/fixed_state.rs`, not mine). What would make both the same is a
  depth texture of 16 bits with a stencil texture beside it: two textures for one of the
  game's, through the book, the pass targets, the pipelines and the clears.
  **The factor for the bias** (for the lead's list): Metal counts a bias in steps of 2^-16
  for 16 bits and, for floats, in steps of 2^(e-23), e the exponent of the largest depth of
  the triangle. That is the published rule of the console's interface; Apple's header
  (`MTLRenderCommandEncoder.h`, `setDepthBias`) states no rule, and that Metal counts the
  same way is TAKEN, NOT CHECKED: no case of ours measures a bias on floats. So the game's constant for this texture needs the factor 2^(7-e): 256 for
  depths from a half to one, 512 from a quarter to a half, doubling with every halving. No
  one factor is exact for all depths; 256 is exact for the half of the range next to one.
  The slope scale and the clamp need none. NOT MEASURED: which depths the draws have.
- New rows of `target_textures_of_the_layer`: "a target on a texture counted as: <row of its
  making>" and "a target on a texture the layer did not hear being made", beside every
  "REFUSED for a target: ... the layer made no texture for the game's". They say which
  refusal a left-out pass comes from, and go with the last row of "not of a kind the layer
  makes".
- A copy of the game between textures with a stencil plane is refused by `pass/copy_host.rs`
  as before.

### Format 86, five bits a colour and one of alpha, held in eight each (unit tests only)

The game has one texture of this format (1344 by 840 in run 23) that it draws into AND has
programs write; it was not made at all, since Metal lets no program write its packed
formats of sixteen bits, and five slots of the lighting showed nothing for it. Every
target, view and pipeline of number 86 is now `Rgba8Unorm` (one line of
`translation/target_formats.rs`): eight bits hold every value of five and of one, and the
four colours have the same names in the same order, so nothing is reordered. Metal's
format of the same layout has left `ColourPixelFormat`. NOT THE SAME, not seen to matter:
values are kept finer than the console's, and an alpha between 0 and 1 is not made 0 or 1.
The bytes are not the console's (four a texel): `texels_are_the_consoles_bytes` says so
for 86 and 115, and a copy with rows in the CPU's memory refuses such a format by name
("ROWS OF A FORMAT WHOSE TEXELS THE LAYER KEEPS IN OTHER BYTES THAN THE CONSOLE"). A view of
it in another format of two bytes a texel is refused as of another texel size. NOT RUN on
the GPU.

### Format 115, four bits a component, for a texture the GPU writes (C, 26 Dec; unit tests only)

One target and one pipeline of the game were refused for it. It has a line in
`translation/target_formats.rs` now: Metal's one format of four bits a component
(`ABGR4Unorm`, a colour target with blending and no writing by programs in Apple's table, as
the other packed formats of sixteen bits). The components are the same by name and lie in
another order of bits than the console's, so no view reorders anything and no write mask
changes: a draw writes and a program reads the same colour. The bytes are not the console's;
the native table of bytes a format has (`metal4_format_bytes.h`) has no line for it, so a
copy of them into a buffer is refused there. The streamed textures go on refusing 115, since
their bytes are the game's. NOT RUN: the GPU case that makes one texture of every format
(`gpu_pass`) now makes this one too and has not run since.

### A streamed texture whose first note was left was never made (C, 26 Dec; found in the rows of runs 6 and 8, fixed with unit tests, not in a game)

"NOT BROUGHT: levels of a texture the device did not make" (1,472, then 97, then 259) and
"NOT SHOWN: a view of a texture the device did not make" (220, 132) were no refusals of the
device: "NOT MADE BY THE DEVICE" never counted. The texture was to be made by the first
note of it alone (the book's word "made now"), and where the view went back before that note
was brought ("noted and left again before they were brought") no later note made it: its
levels were then tried at every asking for room and never came, so the texture stayed on
its coarser view or on nothing for good. Now the device's texture is made with the first
levels that come, whichever note brings them, and once
(`metal4/src/streamed_textures_of_the_layer.rs`, `bring`; the word "made now" is gone). The
first row is deleted; the second is "nothing to show: a view of a texture no levels were
brought of", which is no fault. Also: levels that could not be untiled inside the game's
call are told to the book as not brought, so the next view written from them asks again.
STILL SO: where the device truly makes no texture ("NOT MADE BY THE DEVICE"), its note waits
with those that wait for room and is tried again; the row counts every try.

### One row of texels (C, 26 Dec; unit tests only, not in a game, no GPU case)

Nobody showed a texture of one row of texels (sga's kind 0) to a program once the host made
none: the streamed textures counted "NOT OURS: one row of texels" at every view written
(4,190, then 6,954), and three textures the GPU writes were "kind of texture 0".

- A row of texels is made as **a flat texture one row high**, in layers where the game's has
  layers. The translated programs read a row of texels as a flat texture
  (`platform/records_said.rs` gives the views that shape already). TAKEN, NOT CHECKED BY US:
  that the converter's programs name Metal's flat type for it. The host's source quotes
  Metal's validation saying so; Apple's public page of the converter does not speak of it,
  and no case of ours has a converted program.
- Streamed (`resources/streamed_levels.rs`): its levels lie in rows where the mode is left
  to the console's library or says rows. TAKEN from the same source as the other choices of
  the library; `platform/resource_memory.rs` answers the game's question for the memory by
  the same rule. No texture of one row was untiled in a run. In a mode of blocks it is
  refused by name ("NOT OURS: one row of texels in the console's mode N").
- Written by the GPU (`translation/target_textures.rs`), with views of shapes 2 and 3
  (`translation/views_for_programs.rs`). A depth target of one row stays refused.
- NOT DONE, not mine: `translation/target_views.rs` refuses a target view of a texture that
  is not of rows and columns by sga's kind, so a draw into one row is left out by name.

### Depth textures of the layer: the counts of step 0 and the GPU cases (26 Dec; built, not run)

The page is `../SGA-TEXTURE-MEMORY.md`, "Depth textures as textures of the layer".

- The counts of step 0 (`live/depth_texture_counts.rs`) are deleted with the switches: they
  fed nothing that is drawn. What a drive gave of them is on the page.
- **A read view on a depth texture, described** (`translation/depth_view_entries.rs`; pure,
  tests only, nothing calls it): from the view's parts and the texture's facts to the
  texture itself (its depth, whole) or a view of it by levels, slices and plane, the stencil
  in the format Metal pairs with the texture's; or a reason. For E3, which makes the entry
  from the id of what is described. Format 118 is refused with its number until step 4.
- **`passes_on_textures_of_the_layer`:** the rows "a target was a texture of the layer's
  making" are two now, "the depth target was ..." and "a colour target was ..., the depth
  target not". The first are the proof of the depth textures no program writes; they go
  with the report, when the passes that draw into such textures are all the layer's.
- **GPU cases** (`metal4/tests/depth_read_cases`, in `gpu_pass`): a compute program declared
  for a texture of numbers reads a depth of 16 bits, a depth of floats and both planes of a
  depth of floats with stencil (the stencil through its view), against the plane copied out
  as bytes; after bytes went in and after a pass drew. The test host gives the id a program
  finds a texture or its stencil view by (`seams_test_host_id_for_programs`). And
  `gpu_upscale` prints whether the device makes a scaler for a depth of 16 bits (an answer,
  no condition; the line goes when the page has it).

### The samplers of the layer (step C; built 24 Dec, not yet in a run)

The page with the reading behind it is `docs/graphics-layer/argument-tables.md`, "Step C" (C.6 and C.7 say what the
reading of the game's code changed and proved). In short:

- **What the game says.** sga has one function that has a sampler made (`sampler_make`: a
  description of 36 bytes and an index into sga's own table of samplers; the table has 128
  entries by the game's own loop, read as `sampler_table_entry_count`). The seam sits there
  from the start, before any thread of the title runs, so it hears every sampler, also the
  ones the game makes again when its global bias changes. The game's code still runs: the
  host makes its sampler from the console's description as before.
- **Reading** (`resources/sampler.rs`): filter word, three address modes, level bias,
  anisotropy (bits by the game's own mask), comparison, border colour, level range; every
  place from an instruction of `sampler_make` (`authoring/structure.rs`).
- **Translation** (`translation/samplers.rs`): `of_sga` for the table's samplers, straight to
  Metal's values, nothing of D3D12 or the console's words between. `of_program_words` for the
  samplers fixed in a program, which exist only as the four words the shader carries. What
  Metal cannot express is refused with a named reason and counted, never approximated:
  minimum/maximum, an address mode or border colour Metal has not, anisotropic point filtering
  with a ratio above 1.
- **The Metal side** (`metal4/src/sampler.rs`, `samplers_of_the_layer.rs`, native
  `metal4_samplers.m`): a description of 12 words; the book: a heap of entries of the size
  the programs clamp to (every entry sga has not named holds one plain sampler, so no index
  that reaches the GPU as data can read behind it), one sampler per different description,
  and tables of entries for lists of fixed samplers, one per different list, in one piece of
  memory of `ENTRY_COUNT_OF_ALL_FIXED_TABLES` entries. An entry is 24 bytes: the sampler's
  resource id, a zero, the bias for programs that add it themselves. Whether the GPU's
  samplers have a bias is asked of the device (`supportsFamily`, Apple10 by Apple's header,
  `docs/graphics-layer/hardware.md`); on an M4 the bias stands in the entry and the translated programs add it,
  so an M4 is correct, not refused.
- **Into the lists** (`pass/argument_bytes.rs`): with `sampler_make=answer` the start of the
  heap of samplers in a stage's arguments is the layer's, and the word that names the table
  of fixed samplers is written by the layer (`WordOfOurs::TableOfFixedSamplers`); the hole
  `FixedSamplers` stays only where a table could not be made (a refused sampler, no room),
  and then the host's table is read as before.

The layer's lists read the layer's heap and tables; there is no other way (the modes of a
switch `sampler_make` and the words of the check beside it are deleted).

**Two findings about the host** (`docs/graphics-layer/argument-tables.md` C.6, with their places): it filters the
game's point samplers bilinearly, and it drops the bias the game asks for.

**Reports**: `sampler_make` (what sga told: counts, told again, nearest, the biases met by
value, refusals by reason, what the book made). The check against the host's samplers is
deleted with the host's own staging (patch 0111).

### The heap of views of the layer (the module whole; built 24 Dec, no GPU case run, not in a game)

The plan and its reasons: `docs/graphics-layer/argument-tables.md`, "Step E", E.14. What stands in code:

**The rule.** A stage of a list of ours is written by the layer whole and reads only the
layer's heaps, or its command is refused with a named reason (`pass/argument_bytes.rs`,
`NotStaged`; a draw: `DrawRefused::NotStaged`). No byte comes from the host and nothing is
filled in at submission. `PassHost` stages nothing.

- **Hearing.** The game has a record of the heap made by a call; the host passes on what
  the game said (`RecordSaid`: constants; elements of memory with their structure, raw
  flag or format; a texture or nothing of one, with shape and kind of numbers; something
  else) and the four words a program reads of the view as numbers. Nothing of sga says
  what a buffer view shows, so this is the only place (E.12).
- **Translation** (`translation/view_entries.rs`, pure): what a record shows becomes
  address, byte count and stride word, the texture buffer of a view with a format, or
  `NotTheLayers` with its reason.
- **The book** (`live/heap_of_views.rs`): the bytes are looked up in the layer's book of the
  game's memory (`memory_of_the_game`), and the entry is written at the record's
  own slot of the layer's heap (`seams_metal4::view_heap`). Beside every slot stands a
  `Mark` (the layer's, or not the layer's with the reason). A record outside the heap is
  kept by its address.
- **Fills and table objects** (`live/table_fills_heard.rs`,
  `live/table_objects_heard.rs`): after the game's fill or build, entry, stride,
  numbers and mark are copied from each source record's slot to the table's slot, where
  the record's bytes at both places are the same; the table's first slot notes the marks
  in it. A stage reads a table only if that note is clean.
  The two writers do not take the same entries of a layout (`reading/tables.rs`,
  `Writer`): a fill takes one run of each category (counts at +0xb, +0xd, +0xf of this
  build); the build of a table object takes, for read views and for written views, the
  sum of two counts (+0xa and +0xb, +0xc and +0xd) from the same first entry. The two
  counts only a build reads are discovered from the build
  (`layout_read_view_count_only_a_build_takes`, `..written..`). Until 24 Dec the layer
  read a built table with the fill's counts: with a count of the first kind above 0 it
  took read views for written views and compared them with the wrong source ("slots of a
  table that hold another record than the one read as their source", 12,873 slots and
  99,384 refused stages in run8). What the two counts mean to the game is not read; no
  layout of the running game has been looked at.
  Only a fill copies records itself. The build of a table object, and the two functions
  that write one slot of a table object after its build (one read view,
  `table_object_write_one` RVA 0x000317A0; a view made of raw memory at a record of the
  thread, RVA 0x04E31B30 into 0x04E31BE0), have the device copy each record (+0xc0, since
  the device's byte at +0x18 is 1), and the heap hears every such copy. So:
  - After a fill the layer copies what the fill copied, comparing bytes
    (`a_table_was_filled`). A slot whose bytes are not its source's takes what the game's
    own empty record of the entry's kind holds and does not cost the stage; it is an ERROR
    row, and `heap_of_views/slots_of_another_record.rs` adds rows by where the fill was
    called from, category, what was bound and which words differ, each with its first
    case. **Open: 68,292 such slots in run13, cause not known**; the build was ruled out
    by reading (it no longer compares), the rows are there to say it in the next run and
    are deleted with the count at 0. A slot read as empty where the game bound something
    is a candidate for the dark picture of run13.
  - After a build the layer only notes the marks of the slots the device was heard
    writing (`a_table_was_built`); it reads nothing of the context.
  - A copy by call into a slot of a table that was filled or built leaves the table's note
    and adds the mark of what was copied (`Book::a_call_wrote_a_slot_of_a_table`; each
    slot remembers the first slot of its table). The seam on `table_object_write_one` and
    the mark for a table object written in place are deleted (24 Dec). Two things this
    does not do, by choice: a mark the slot held before stays in the note until the next
    fill or build; and a table object whose records lie where an older one was built,
    written by calls only, would be read with the older note.
- **Textures** (`live/textures_in_the_heap.rs`): the heap asks the owners of textures by
  the record (`OWNERS`; one line today, C's streamed textures). An owner tells when its
  texture changes or goes, and every slot that shows it, the view's own and the copies
  fills made, is written again inside that call. A texture of no owner leaves a texture
  of nothing of the view's shape in the slot, marked, and what reads it is refused.
  **C adds a line to `OWNERS` for depth and target textures** (with
  `its_textures_can_be_targets: true`, which makes the shadow comparison ask whether a
  stage reads a bound target); until then stages that read them are refused.
- **Nothing, by shape** (`metal4/native/metal4_heap_textures.m`): one texture of one texel
  for each of seven shapes and three kinds of numbers, and a texture buffer over zeros
  for each kind, made at the heap's making.
- **Root buffers and memory by address** (`live/root_buffers_in_the_heap.rs`,
  `metal4/src/memory_by_address.rs`): the commit or mapping that holds a root buffer gets
  a pair of slots above the slots the game's heap has; its pages are named in the table a
  program finds memory by. The first pair is the pair of nothing.
- **Views with a format** (`BufferShown::texture_buffer`, `typed_view_of`): a texture buffer
  in Metal's format of the same layout over the layer's own buffer of the commit, where
  the view begins. The native book of commits keeps one for a place, count and format and
  lets go of it with the commit's buffer. Refused, by reason: a format Metal has no layout
  of (three numbers of 32 bits among them: no copy is made to widen them), bytes that
  begin where the device lets no texture buffer begin, memory that is a mapping of
  physical pages or the host's own allocation (until that memory is the layer's, the base).
- **Views by number**: a program that takes views by number is staged while no view's own
  slot holds what is not the layer's (one count, kept at every write of a slot).
- **Words** (`pass/argument_bytes.rs`): constants, places of tables, root views by slot and
  offset, the quad mask from the game's state, the seconds between two frames
  (`platform/frame_seconds.rs`, counted at the present).

**What protects the Mac, in our own code.** No slot ever holds the texture id 0
(`ViewHeap::write` refuses it; a new heap has nothing in every slot). A write past the
heap or into a slot of the null buffers is refused. A texture that changes or goes is
written anew in every slot inside its owner's call. Memory that goes (a release, an
unmap) is taken out of its pair, of the table of pages and of every slot whose entry
begins in it (`ViewHeap::show_no_bytes_of`: the slot keeps its elements and shows no
bytes, with zeros of its kind for a typed read) inside the game's call, before the buffer
is let go of. A stage that would read a slot not the layer's is refused. The scan of
slots is bounded by the highest slot written.

**The GPU case** (`metal4/tests/gpu_view_heap.rs`, built, **not run**; only the
coordinator runs GPU tests): one process, a 4 MiB cap, two dispatches of one thread, no
loop. A kernel reads as a translated program does: nothing of four shapes and three
kinds, a buffer through its address under the byte count, a typed read through a buffer
entry, memory by address (named, not named, past the regions), two views with a format
over a commit; then the same after the memory went. What it would prove that nothing
else does: that a texture buffer over a resident buffer needs no residency of its own,
that Metal makes each texture of nothing, and that the device takes the two formats as
texture buffers.

**Open, and where each is taken up:**
- The second function of table objects writes one read view into an object that stands:
  the slot of the table that holds the bytes of the view's record is copied from the view's
  own slot and the table's note is made anew from the marks of its slots
  (`one_view_was_written_into_a_table`; asked before the game's write whether the build was
  heard). Where no slot holds those bytes the table stays not clean, with the reason. Not
  read in the game: that the third word of the call is the view object (the bytes held
  against each other are the guard).
- What is heard before the layer has its heap (it is made at the first record heard once
  the game's heap of views stands and the translation answers) is kept in the order heard,
  65,536 at most, and said to the heap when it is made
  (`live/heap_of_views/kept_until_made.rs`). A fill or a build heard before it is not kept
  (it reads the live context) and is counted as an ERROR row.
- A texture of nothing of samples has whatever the device gives a new texture.
- The words a program reads of a texture as numbers are written when the record is made
  and not again when the texture's levels change.
- A view made on one thread while another releases its memory can leave an address of
  memory that went: the game's own error, not guarded.
- `live/heap_of_views.rs` has no test without the game: its statics take a located game.
  What it decides is tested where it is pure (`view_entries`, `view_heap`,
  `memory_by_address`, `root_buffers_in_the_heap`, `textures_in_the_heap`,
  `argument_bytes`).
- **Ray tracing:** an address of the ray structures is asked of `crate::rays` by the view
  that names the top level (`pass/argument_bytes.rs`, `RaysForLists`); without one, and for
  the words `ThreadCount` and `AddressHalf`, the stage is refused
  (`NotStaged::OfRayTracing`). Owed to it from the heap: the game address of the structure
  a view of dimension 11 names, kept when the record is made (the host says such a record
  as `RecordSaid::SomethingElse` today, `descriptor/said_to_seams.rs`): a new kind of
  `RecordSaid`, an arm in `Book::a_record_is_made`, and the answer
  `fn(ViewInATable) -> Option<u64>` for `rays::live::turn_on`. Comes with the memory module.
- Not proved, with its guard: the 0x900 difference between the two places of a record at
  a fill; the copy is made only where the bytes at both places are the same.

**Consequence for the host's own passes** (patch 0111): the host answers no streamed
texture any more. A pass the host still draws itself reads a view over nothing where the
game shows a streamed texture of the layer's.

### What of WinMac's shader shape reaches us in a stage's arguments

WinMac's path is RDNA -> its IR -> DXIL -> Apple's converter, with a D3D12 root signature and
D3D12 heap indexing. Of that, this crosses the border today:

- **The three bindings of every stage**: a resource heap, a sampler heap and one argument
  buffer (`ArgumentTableIndex`), which is the converter's model of a D3D12 root signature.
- **The layout of the argument buffer** (`LaidOutStage`, from `PassHost::layout_of_stage`):
  what each word and each address of the bytes is to hold, in the layer's words, numbered
  by sga's own parameters. The layer writes the bytes; no root parameter is seen.
- **Tables are addresses into heaps** laid out as D3D12 descriptor heaps; the game's table
  word is a D3D12 descriptor handle that WinMac made (`ViewOfTheHost` is the same kind of word).
- **Addresses the bytes carry**: the table of pages of the game's memory, the stride words,
  the table of fixed samplers, all the layer's now; ray structures (refused until ray
  tracing). No address is filled in at submission.

What does not cross: no root signature type, no DXIL, no register numbers. If the back end
from the IR became ours, the argument buffer's layout and the heaps would be the two things
to design; the front (decoder, IR) leaves no trace here.

### The game's prepared states: where depth-stencil and raster state stand (read 24 Dec; compared equal in the game; the answer built, not run)

The first of the services to become ours is the state beside the shaders (`FixedState`). Read
in the game's code (`pipeline_derive`, the function beside it that writes a whole pipeline,
and the flush); addresses are of the one build that was mapped and are for the reader of this
text, the code gets them from discovery.

**Read:**
- Three stores in the image, one shape: a table, from its +0x10 pointers to state objects
  by number, then compact descriptions in line. Raster at +0x75a5070 (16 bytes a state,
  from +0x36c, number of 8 bits). Depth-stencil at +0x75a58c0 (the `depth_states` already
  witnessed; 24 bytes a state, from +0xcba, number of 16 bits). Blend at +0x75a7ed0 (0x44
  bytes a state; inside the Metal pipeline, so not ours now).
- A compact raster state, as `pipeline_derive` copies it out: byte 0 fill, 1 cull, 2 winding
  (front is counter-clockwise), 3 depth bias as a signed byte, 4 to 11 two floats (clamp,
  then slope scale), 12 depth clip, 14 multisample, 15 bit 0 antialiased lines and bit 1
  conservative raster. Byte 13 is not read there.
- A compact depth-stencil state: byte 0 depth test on, 1 depth write (taken as 0 while the
  test is off), 2 depth compare, 3 stencil on, 4 and 5 stencil read and write mask, 6 to 9
  the front face (fail, depth fail, pass, compare), 10 to 13 the back face, 15 the flag for
  the console's second record (nothing for Metal). Byte 14 is not read there. Whether depth
  bounds are tested stands in the state object, not here (`depth_state_tests_bounds`).
- The numbers of a draw's states: a context that was told no pipeline object has them in the
  context (the three parts the key copies). A told pipeline object carries its own: it holds
  the bytes of the key from its second word on (blend +0x18, depth-stencil +0x1a, raster
  +0x1c, before the ready byte +0x1d and the pipeline +0x38 that are witnessed), and the game
  makes its pipeline from those. The flush reads the context's depth number for the depth
  bounds in both cases, so the two can differ; the compare run counts how often.

**Inferred, not seen:**
- The order and widths are those of D3D12's two descriptions shrunk to bytes (the game is an
  Xbox title), so the values are taken to be D3D12's numbers (compare and stencil operation
  1 to 8, cull 1 to 3, fill 2 or 3). The tables are filled when the game starts, so no value
  was read. The first compare run lists the values seen; a value outside the known range is
  refused and counted, never given a default.
- Depth bias: a whole number with float clamp and slope on the game's side, three floats in
  Metal with the same meaning. Compared after our translation, as the floats Metal gets.

**Built (offline: unit tests, and the places found in the real executable):**
- Discovery witnesses every place in `pipeline_derive` and in the function that makes an
  object's pipeline, which is reached from `pipeline_by_key` (`pipeline_of_an_object`,
  a reached-function rule; its pointer into the object is the key `pipeline_derive` reads).
- `render/prepared_states.rs` reads the numbers (of a context, or of a told object) and the
  two states in the game's numbers. `translation/fixed_state.rs` says them in Metal's words
  (`FixedStateTold`, with a `DepthStencilDescription` in `metal4`); a number it does not
  know is refused with its value (`NumberNotKnown`), never given a default.

### Render passes of the layer

- **Any pass is a candidate; groups are only the gate** (`PassGroup`, 24 Dec, general gate;
  NOT yet run live). The recorder is general, so what holds a pass back is only whether
  passes like it were proved. A pass is put into one of 24 coarse groups by what shows when
  it starts, never by the place in the game's code: its targets (one colour, several
  colours, colour and depth, depth alone) x the vertices of its first draw, by the pipeline
  (made by the program, from buffers, a mesh stage) x that draw's counts (in the call, from
  a record). Of no group: a pass without a target, and one whose first pipeline has a stage
  that writes (the check cannot compare it). Each group is proved by itself, all in one
  run; a difference closes only its group. The first kind of earlier runs is the group
  "OneColour / vertices MadeByTheProgram / counts InTheCall" (indexed draws are in it now).
  Names in reports hold no comma: a report is read by its commas.
  Before a pipeline is asked for, the targets and the call must leave a proved group
  possible. Known gap: a group is told by the FIRST draw; later draws of the pass may get
  their vertices or counts elsewhere. They were in the compared passes as often as they
  occur, no more.
- **A pass left to the game stays the game's** (`PassOfTheGame`, the layer's own note, per
  thread): every further draw for the same context, list and targets is left too, until the
  game's pass ends by the layer's own notes of the game (`render/pass_boundary.rs`): a piece
  of the game that ends a pass runs for the context, a draw arrives whose flush would set
  the targets anew, other targets come, or a dispatch of ours is next. The host's notice
  cannot say it: the host gives it only while a pass of ours is open.
  Before this note a pass of several draws whose first draw was left (the sample, a
  pipeline not ready, a refusal) would have been begun by the layer at its second draw.
  The rest of a cut pass is the game's by the same note.
- **Whole or not at all.** After its first draw is recorded, every draw on the same targets is
  ours until the pass ends. A draw that is refused then cuts the pass (ours goes in as a pass,
  the rest is the game's in a pass of the host, targets kept between): counted as a failure,
  must be 0.
- **Ends by our own notes**: same context, list and targets go on; the host's notice before
  it records anything else for the list, other targets, or a dispatch of ours next on the
  thread end it. A thread holds one thing at a time, a render pass or a run of dispatches;
  each puts the other in first, so both reach the host in the game's order.
- **The game's flush does not run** for a taken draw; its bits of what changed are left set
  (its list got nothing), so its next own draw brings everything, targets included.
- **First run with the gate, seams55-all** (90 s, everything on): one group proved and
  taken, 68,777 passes, 0 cut, 0 different of 3,660 compared, 0 D3D12 entries, picture
  correct; 27.5% of the passes and 1.0% of the draw calls ours; the lookup by key worked
  live. The scene's places were recorded whole (+0x111c69d 904 of 904 passes with 209,689
  draws). Three more groups ended short of 500 by sampling alone, and "cannot see" closed
  others over a few passes, most of them records.
- **The scene on the gate, seams56-scene and seams57-scene** (tag `seams-scene-passes` in
  both repositories). seams56: a second group proved, 46.7% of the draw calls of the last
  window ours, and one pass different (below). seams57: nine groups proved, 11,396 passes
  compared, 0 different, 0 cut, 0 D3D12 entries, picture correct; of the last window 76.4%
  of the draw calls (100,178 of 131,072) and 62.2% of the passes (3,424 of 5,503) ours.
  What is still the game's, by place and reason, is the last table of `docs/graphics-layer/pass-table.md`.
- **OPEN: one pass different in seams56**, at +0x13a661 (group colour and depth / vertices
  from a mesh stage / counts in the call): colour target 0, RGBA8 sRGB, 1344x840, 3,722
  texels, largest difference 0.0667. It is the pass that fills up to six colour targets and
  depth with about 113 mesh draws whose stages pick views by numbers they compute. It did
  not repeat: seams57 compared 99 and 299 passes of that place, all equal. The cause is not
  known. Ranked first: content written while the command buffer runs (a streamed texture,
  a swapped entry of the heap), which the two recordings read at different times; then a
  page the host's shader translation missed. C's reading of the host's `metal/pages.rs`
  fits that and does not show it: a page of the title's memory is named to the GPU only
  when a recorded draw binds an address in it, nobody brings a missed page or repeats the
  work, a miss reads 0, and naming writes the page table at once; so two equal passes on
  either side of that moment can differ once and never again. The host's own passes have
  the same race; it ends when the mapping of the title's memory is ours. The mask over a quad of pixels
  is ruled out: the host and we leave it out alike. The control that tells the comparison
  from the content is to run our list twice and compare the two results (A's). Until it
  is explained the group stays taken on the rule as written: one difference closes a
  group for the run it is seen in, and seams57 saw none.
- **seams62-places** (the place rule in): 88.7% of the draw calls and 68.6% of the passes
  of the last window ours, 13,660 compared, 0 different, 0 cut, eleven groups proved; 73
  pairs of group and place taken and 15 waiting; 15,760 passes left because their place
  had no equal pass yet. The place note is right while passes are ours. The rule costs
  about two points of draw calls in a standing scene.
- **+0x1184b08 is open, and no rectangle by what is known** (read, not shown): one draw a
  frame into one colour without depth, for which the host gives no pipeline and draws
  itself. `tools/macos/play-main-mac.sh` sets `WINMAC_AMBIENT=estimate` by default, so
  this is most likely the host's sky pipeline with its ambient estimate. An earlier
  elimination to "a rectangle pipeline" stood on that switch being off and is withdrawn.
  Until the host names the reason nothing is built on it. If it is the estimate, the draw
  stands for a feature of WinMac that the title does not have (an estimate in place of
  what rays give): it belongs to the ray tracing part of the plan, which is last.
- **One number for how much is ours** (report `render_passes_of_the_layer`): "OURS IN A
  THOUSAND" for draw calls and for passes, over the run since a group was first proved,
  and over the last window of 131,072 draw calls, which is what the scene on screen is
  drawn by. A draw call is one call of a draw function, also when it draws from a record.
  The lines read "OURS IN A THOUSAND: ...".
- **A pass whose reads are not known is compared all the same** (decided 24 Dec, after
  seams47). Had a stage read the target, our pass would have read what the game's pass left
  there and not what it started with, and the two would differ; so "equal, and changed" is
  evidence there too. Such comparisons are counted apart ("compared although the reads are
  not known", by why, per place and in all). A difference there is a difference like any
  other and blocks the kind until its cause is known. NOT yet run live.
- **The kind is narrowed by one fact** (same day): no stage of the first draw's pipeline
  writes to a buffer or a texture, as far as the host knows. Before, such passes were of the
  kind and never comparable (52 in seams47). With it `render_run` also refuses a draw from
  a record after a draw whose fragment stage writes (before: only stages before it).
- **What run seams47-compare proves** (sound, binja 42ab7e7, winmac-recorder 274f315; table
  in `docs/graphics-layer/pass-table.md`): 7,235 passes compared, 0 different, 6,094 of them with a changed
  target. First kind: 4,112 equal and changed, 1,023 equal and unchanged, at 21 of its 24
  places; the three others are the heap readers above. The loading screen place +0x3a1822e
  (vertex buffers) 450 equal and changed. In that run 39 keeps had no kernel for the
  target's format; the report did not say at which place. If one is of the kind, the kind
  stays unproved by the new rule and the per-place line "not kept for a fact of the
  target" names it.
- **When the game's draw function draws nothing** (read in its code; run seams45 counted 8
  such calls at 7 places). Every draw function, after its flush and after it sent the
  barriers, sends its draw only if the context's "pipeline set last" (`last_set_pipeline`)
  is not 0; the flush writes that word from the pipeline word of the pipeline object, which
  is 0 while the object is still being made (a pipeline told to the context, or one looked
  up by its key and not ready). The reader of a draw's state says the same of the object
  (`StateNotRead::ObjectWithoutPipeline`), so a taken pass never draws where the game would
  not. In a pass the layer holds such a draw is left out and counted, and the pass goes on;
  a first draw begins no pass and is the game's (`render_pass.rs`, two counts in the
  report). The object is asked once per draw and the game's function is not called for a
  draw decided here. One thing is NOT copied from the game: its flush does not ask an object
  again that it asked at the draw before, so with an object that became ready meanwhile it
  goes on drawing nothing until another pipeline is told; the layer draws as soon as the
  object is ready. Where the two may differ for that is counted ("draws of ours next
  after one left out for its pipeline"). Not seen in a run yet (it needs a pipeline that is made while a taken
  pass draws with it).
- **Who calls the lookup, and what it does** (read in the code, 24 Dec; run seams50).
  One caller makes the key from a context: the draw flush. Every other caller (about 260
  places in the code above sga) makes a key from its own constants and a shader of a table
  of the game, and keeps the object in a variable of its own or throws it away; these are
  where the pipeline objects come from that a context is later told, and the asking ahead
  at the start (one loop asks for 942 keys). None of them is a draw. In seams50 the 359,302
  lookups outside a draw function and the 105,844 objects without a pipeline all came
  before the scene; in the scene every lookup came from a watched draw function and found
  its pipeline ready. The report counts both groups at every lookup now (the verdicts are
  of the lookups compared, a sample after 20,000).
  The lookup itself: any thread, no context, no lock held by the caller. It hashes the key
  and reads a table under a lock for readers; found, it gives the object and writes nothing
  (no count, no time of use, no queue). Not found, it takes a lock for one, makes the
  object, and then makes the pipeline: on the calling thread if the byte beside the key is
  not 0, as a job for another thread if it is 0. An object found is given at once whether
  it is ready or not; the byte makes nobody wait for an object that exists.
- **Unit tests** (`live/render_pass/tests.rs`, a made-up host and context): which draws begin
  a pass, that a pass goes on while context, list and targets stay, that it reaches the host
  once with all its draws, the two ways it is cut, a refused first draw, the sample, the
  control. The paths "goes on" and "cut" have not run in the game (every pass so far had one
  draw).

### Order against the host's work

Other sga functions of the same context (clears, copies, resolves, anything not taken over) still
reach the host through D3D12, on the same list object. A list of ours must stand before whatever
the host records next for that list object. So the host tells the layer when it is about to
record for a list object, or closes it, and the layer inserts its open list first. That is one
call at the entry of the host's list functions; it is the only thing the host's D3D12 list code
does for a pass of ours. `insert` ends the host's own open pass before our list, as it does
before a dispatch today.

`insert` (`pass/host.rs`, the contract is written at the trait) settles two things:

- **Order.** Our list stands after everything the host recorded for the list object before and
  before everything it records later, with a full barrier at both ends: the host runs the clears
  it held back and ends its open pass first, and marks what follows as depending on everything
  (it is not told what our list reaches). Nobody else has to wait or be told: the host's later
  work waits because of the barrier behind our list, and ours for the host's earlier work because
  of the barrier before it. Inside a list the order is ours (a barrier before every dispatch
  after the first). Narrower barriers are speed, for the end.
- **Records.** The GPU is not to be given the game's record but a copy the host makes in
  front of the list, with the counts bounded as the host bounds its own. So a list never
  reads a record it writes itself: only the first dispatch of a run reads one, and a render
  pass takes no draw from a record after a draw whose stages may write. WinMac makes
  that copy (stream command `K_SEAMS_RECORD`, one in front of the list for every open word
  that waits for a record; `reverse-engineering/live-game/results/winmac-records-kept-and-bounded.patch.txt` is the text of
  its Rust side): `keep_for_a_list` keeps a record that lies inside a mapped buffer, as long as
  the bridge says it encodes that command. A record that is not mapped at submission gets no
  copy; its word stays empty and its dispatch or draw is left out and counted. The bounds are
  the host's (see the table of what we take from WinMac); for mesh threadgroups that is one
  row, so a record of the game with more than one in y or z would be cut. What each record
  holds is read in the game's code, in the one build that exists: one record, no count of
  records, by a signature of one argument (16 bytes for a draw, 20 for an indexed draw, 12 for
  a dispatch and for mesh threadgroups, which are three counts and nothing else). The check
  of a pass does not bound records yet, so a pass that reads one is not compared.
- **Lifetime.** What a list names must live until the GPU has finished it. The host keeps what
  it recorded for a list object up to a cut, with everything that names, until the GPU is done
  with it. Memory of the game that argument bytes name is a buffer of the layer's book of
  commits, or a mapping: the layer says when a list of its own first reads one
  (`a_list_of_the_layer_reads_the_commit`), and the host waits for that list at the release
  or the unmap as for a list of its own. A list must still be inserted before the host cuts:
  the notice sees to it (a list object that closes gives the notice too).
  Pipelines and heaps live as long as the game's objects for them, which the game frees only
  after the GPU finished the frame; the host's own dispatches rely on the same.

### What a compute pass still takes from the game and the host

Verified in run seams32; each is counted in the report (`compute_passes`, `host_for_passes`).

- **From the host, as services** (counted apart from its D3D12 list code): the pipeline of a
  pipeline object (2.9 million asked), the argument bytes (2.9 million staged), a list inserted
  (390,306), and the notice (353,722). The argument bytes are made from bindings of the pass's
  own (`list/metal/bindings.rs` in WinMac, cut out of its list recording); the heaps are found
  from the tables named, not from the list. A list object of the game is used for its place in
  the order and to hold what the bytes name.
- **Depth textures.** The host keeps a depth texture in two forms: the depth texture itself,
  which depth tests and render passes write, and a twin that programs write. It follows per
  list segment which form was written last, and records a copy only before a use of the
  *older* form (WinMac `use_depth_twin`). Read from that code, 24 Dec: sampling a shadow map or
  the scene depth that a render pass wrote needs no copy; only a texture a program wrote last
  and a pass now reads or tests (or the reverse) does. So since WinMac `f8e40d7` the host notes
  a use that needs no copy at staging and reports work only when a copy is outstanding
  (`Staged::names_depth_textures`, to be renamed). Up to run seams32 it reported every named
  depth texture: 36,477 compute runs ended for that and their bytes were staged twice; how
  many really awaited a copy is not measured yet. For a render pass: the copy goes in front
  of the pass's list (the list is inserted only when finished), which is right as long as
  nothing earlier in the same pass wrote that texture; `pass/render_run` still refuses such a
  draw outright, which is now the rare case. A pass reading its own depth target is the
  separate case (`read_by_shaders`). The first render pass is chosen so that it depends on
  neither. Goes when textures are ours.
- **Programs the host keeps** (`ComputePipeline::kept_by_the_host`): held back, replaced by the
  bridge's own code (the two shadow-blur programs; the hashes are no longer asked by name from
  here), one that may be left out, and those the host works around. Their dispatches go to the
  game's own function (5,455). With `RAYS=0` the host puts its fill light in place of
  the ray programs and their dispatches are kept too: "left to the game: kept by the
  host" is then about 11,000 to 14,500 in a drive, against 829 and 928 with rays on
  (seams125, seams137). It is the switch, not a rule of ours.
- **Tables of views** are handed out and filled by the game's two functions for it (not the
  list's), when the open pass holds none for the layout whose records still say what is bound
  (1.31 million made, 1.45 million used again). They are good only while the list stays open,
  so they are dropped at the host's notice. Ours when views are (order of work, 5).
- **The game's notes of what its list still needs** are left alone: the game's list got
  nothing, so a function of the game that runs later brings everything itself. A consequence:
  the owner's callback is due again at every dispatch of ours while its change stays noted
  (1.22 million calls). Correct, but work; see "To profile at the end".
- **Opening a list** is the game's own function, which reaches WinMac's list code (21,822
  entries in the run, counted apart from commands).

### Every draw, pass and dispatch is the layer's

Nothing stands behind the layer any more, so nothing is handed on. The seams of the game's
ten draw functions and of its dispatch functions never call the game's own function (the
list it would ask has no method for a draw or a dispatch, and that method would end the
run), and no draw or dispatch ends the run. What the layer cannot record is **left out of
the picture and counted by its reason, with the first place in the game it came from**
(`live/left_out.rs`): for a draw the place of its pass (where the function that set the
targets returns to), for a dispatch where its call returns to. The switches `render_pass`
and `render_pass_pipelines_by_key` are gone, with `pipeline_by_key` and its file
`live/watching_pipeline_key.rs` (the game's lookup is called at the address discovery gives,
no seam; its comparison needed the game's flush, which runs no more), `live/every_pass.rs`
(the answer to "may this pass be ours", the places cut, the passes of the game) and the
window of "ours in a thousand".

What was a refusal and is answered now:

| Was | Now |
|---|---|
| a pass was the layer's or the game's whole, decided at its first draw; a refused later draw cut it | a draw that is left out leaves the pass as it was; the next draw goes into it |
| a first draw with no pipeline, no program or refused targets left the pass to the game | that draw is left out; each later draw asks anew and begins the pass when it can |
| `DrawRefused::ListIsFull` cut the pass | the pass goes into the game's list and goes on in a list of its own on the same targets, with the draw |
| `DrawRefused::RecordAfterStagesThatWrite`, `...InAnotherState` cut the pass | the same: the step that reads the record stands in front of the new list, behind the draws that may have written it |
| a context told no pipeline object was the game's unless a switch and a proof allowed the lookup | the layer always looks up by its key |
| no place known for a pass, or a place cut before: the game's whole | no such question |

What is still left out, each a row of the report (`render_passes_of_the_layer`,
`compute_passes`), and what the game does to reach it. A row is deleted with the code that
answers its draw; the rows as a whole stay while a reason can still be given.

| Reason (draws) | Reached when |
|---|---|
| `the state was not read: NoProgramBound` | the game draws with no program bound |
| `the targets were not read` | the context's target slots do not read as targets |
| `the targets were refused: ...` (`TargetsRefused`) | a target's texture is nobody's (`NoTexture`), a view of several levels or of layers not from the first, layer counts that differ, more colours than Metal takes, a clear value that is no number |
| `the targets were refused for the list a pass goes on in` | the same, between two lists of one pass |
| `a pass without a target whose ...` (two) | a context with no target bound whose pipeline has several samples, or whose viewport names no area |
| `no pipeline: ...` (six, by `NoPipeline`) | the host has not made the layer's pipeline for the game's object yet (shaders still being translated) or it was refused; a state with no word of Metal's; rectangles with no room; another format of the targets than the game named and no translation left |
| `the program writes a view on a plane of depth` | a draw whose stages write, with a written view on a plane of depth in its tables (a dispatch has the copy around it, a draw has none) |
| `<DrawRefused>`, by its name | what `pass/render_run` refuses for one draw: bytes in no memory the layer has an address for, a primitive or rectangles it has no form for, a viewport, depth bounds, depth bias, an index buffer, a record that is not placed, arguments not staged (`NotStaged`) |

| Reason (dispatches) | Reached when |
|---|---|
| `no program is bound` | a dispatch with no program |
| `the game's object holds no pipeline of the layer` | the layer's compute pipeline is not made yet, or was refused |
| `arguments not expressible` | a stage's arguments cannot be staged |
| the three of a record (buffer not found, not placed, in no memory with an address) | counts in a record the layer has no address for |
| `a written plane of depth is not copied` | `written_depth_planes` says why |

**The rule since the first launches (the coordinator's decision, 24 Dec): one view the layer
cannot give costs that view and not the picture.** A slot that is not the layer's holds
nothing of the shape a program reads there: for a texture one texel of zeros of the view's
own shape and kind of numbers, for a buffer no bytes (and zeros of its kind for a typed
read); a root buffer in no memory of the layer's is the two null buffers. The stage is
staged, the view reads black or 0, and the slot stays counted by its reason
("records made, marked: ...", "tables staged whose slot reads nothing in place of what is
marked: ...", "root buffers that read nothing: ..."). `NotStaged::ARootBufferInNoMemory` is
deleted. **What stays a refusal, because the read could fault or its shape is not known**
(`Mark::refuses_a_stage`, `translation/view_entries.rs`):
- a table with a slot nobody heard, raw memory the fill left, a table no fill was heard
  of, one written by calls only: what the
  program reads there is not known, and the slot holds a flat texture of nothing;
- a record the game described as something the layer has no word for (`SomethingElse`):
  the same, and it is the one reason left that refuses programs that take views by number
  ("slots that are a view's own and of no shape known");
- the vertex, index and record bytes of a draw in no memory the layer has an address for:
  there is no address to read at;
- a word or address of ray tracing nobody gave.
Not proved on the GPU: that a typed read of whole numbers through the zeros of fractions
(a buffer whose format is not said: `ABufferOfAResource`, `ABufferOfNoElementSize`) is
harmless; it reads zeros of the wrong kind at worst, by what is known of Metal.

**Targets of several layers** refuse no draw any more (`picks_the_layer`,
`ProgramDoesNotPickTheLayer`, `NotKnownWhetherTheProgramPicksTheLayer` are deleted): a
program that names no layer draws into the first, on the console as in Metal, so the layer
need not know it. From memory of both, not from Apple's headers (which say only "the
number of active layers") and not run: a bounded GPU case is owed (a layered pass, a
program without a layer index, the first layer written and no other). Where the host's
translation could say it if ever needed: `TranslatedProgram` is made in
`crates/winmac-gpu/src/pipeline/for_the_layer.rs`, `Translation::described`, and the
program's output signature (`OSG1`, for a mesh program `PSG1`) has an element of kind 4 for
the layer index (`crates/winmac-shader/src/emit/container.rs`, `SigElement::system_value`).

**Three of these reasons, gone through one by one (written before that rule; the rows
"no" of the table below read as nothing now, where the rule above says so)**

**As gone through (24 Dec; read in the layer, the host's
loader and the game's image; nothing run).**

*`NotStaged(stage, why)`.* Reasons the game's own programs cannot cause, each the layer's
own start: `NoLayout` (only where the object holds no pipeline of the layer, which has a
row of its own), `NotPlaced` (never), `NoHeapOfViews` (the heap is made at the first
record, long before a draw; if it could not be made the report of `heap_of_views` says why
in its first line, and every stage is refused), `NoHeapOfSamplers` and
`NoTableOfFixedSamplers` (only while the samplers of the layer have no book: then
every stage is refused too), `ATableInNoHeap` (a table of views lies in the one heap
programs read), `ARootBufferByItsAddress` and `WritesNotedByView` (no translated program
asks for them), `OfRayTracing` (B's). Reasons the game can cause:

| Reason | By what of the game | Answered | On screen while it stands |
|---|---|---|---|
| `ATableNotClean`: nobody heard (`NotHeard`), copied from a record made before the heap | views made into the heaps the GPU does not read, before the game's heap of views stood | yes: kept and said to the heap when it is made | was: every table with such a view, so most draws |
| `ATableNotClean`: a texture of no owner | a view on a texture of the device's that is not shown to programs (`views_for_programs::NotShown`: components in another order, the stencil plane, a plane behind the first, a format without a pixel format) | no; each is a row of `views_of_target_textures` | every draw and dispatch whose table holds the view |
| `ATableNotClean`: past the end of its memory, in no memory | a view of a buffer whose bytes do not lie whole in one buffer of the book (see the bytes below): since the buffers over runs (below) only what the device made no buffer over, or whose whole pages do not stand | no | the passes that read that buffer; they are buffers the GPU writes for a part of a frame, so screen-space and compute work |
| `ATableNotClean`: a typed buffer without a texture buffer, or not in a commit | a view with a format of three numbers of 32 bits, or one that begins where no texture buffer can | no (no copy is made to widen or align) | what reads that view |
| `ATableNotClean`: raw memory left by the fill, no fill heard, written by calls | none known once the build of table objects is heard; rows say if any | | |
| `ViewsByNumberWhileASlotIsNotTheLayers` | **one** view's own slot anywhere in the heap that is not the layer's, by any reason above | no | **every draw of a program that takes views by number: 82% of the draws of seams200.** The gate is whole: it does not know which slot a program reads |
| `ARootBufferInNoMemory` | a root buffer at an address in no piece of the book: a wrong address (the bytes below), or no pair left | no | that draw |

The gate of views by number is the row to watch in the first report: "slots that are a
view's own and not the layer's, now" must be 0, or the picture is nearly empty for one
view. Not built, and a decision that is not this delivery's: a slot that is not the
layer's holds a texture of nothing (of a flat shape today, of the view's own shape if
`a_record_is_made` put `entry_of_nothing_of` there, which it can for a texture of no
owner), so staging such a program anyway would draw what uses that one view black and
everything else right. It would change the rule "a stage reads only what is the layer's".

Also seen and not refused: a root buffer has no length, and a program reads it through the
piece of memory that holds its first byte; constants that run over the end of a piece into
the next read zeros there.

*`InNoMemoryTheLayerHasAnAddressFor`.* The book refuses for two reasons
(`NotForTheGpu`), and the report of `memory_of_the_game` counts them apart for vertices,
indices and records.
- *In no commit and no view of a section*: impossible but for a wrong address, by this:
  (1) the book stands before the game's first instruction (`start_up::start` runs under
  `install_before_the_game_starts`, "no thread of the game runs yet", and a start that
  fails is no game), so there is no memory of the game's from before; (2) the game has
  graphics memory from four imports only, all the host's loader's: `XMemVirtualAlloc`
  (a commit is told, also one inside a reservation; `XMemAlloc` and `XMemAllocDefault` end
  there, and the game's allocator the device takes memory from gives out of the same),
  `XMemAllocatePhysicalPages` with `XMemMapPhysicalPages` and `...Scatter` (a section is
  the layer's buffer from its taking, every view is told), and the page mappings of the
  queue for copies, which the loader's `ShowPages` tells as views; (3) the one call of the
  system's own `VirtualAlloc` in the image (found by its import slot) commits a table of
  18 bytes for every 64 KiB of something: books, no bytes of the GPU's; the C heap is no
  graphics memory on the console. What the book cannot make a buffer over is counted
  ("commits without a buffer", by reason): a commit that is not whole pages of the Mac
  (16 KiB) or longer than the device's longest buffer. Graphics memory is in pages of
  64 KiB or more (from memory of the console's documentation, not read again), and the
  game's largest commit, its write-combined heap of 2,199 MiB, was one buffer of the
  host's in every run.
- *Not whole in one buffer*: **the game causes this**, with a right address. One commit
  is one buffer, and pieces side by side are one run only where they continue each other
  in the same buffer. Bytes run out of that in three ways, each named and counted by the
  book (`NotForTheGpu`, rows "bytes asked for and found ..."), and the first of each kind
  is in the report's first-difference line with the pieces on both sides of the break:
  (a) *into another buffer*: from one commit into the next (the host's
  `WINMAC_WC_HEAP_DEMAND=1` commits the write-combined heap in steps of 32 MiB);
  (b) *into pages of their section that do not follow*: the game's pool for what lives a
  part of a frame maps its pages one by one from a stock, for a buffer of 64 KiB or more;
  (c) *where the book has no memory*: a view declares more bytes than the game has mapped.
  For (a) and (b) the book makes **a buffer over the run** (`memory/runs.rs`,
  `GamesMemory::over_the_run`): one more buffer without a copy over the whole pages of the
  Mac around the bytes, at the game's own addresses, made when the bytes are first asked
  for (by a view, a draw, a copy or a typed view alike), kept by its addresses, and gone
  whole when a byte under it goes or is mapped anew (not when the same pages are mapped
  there again): the heap of views shows no bytes where it was once the lists recorded by
  then have run, and it is given back after the lists recorded up to that. The host did the same and it drew; Apple's page for
  `makeBuffer(bytesNoCopy:...)` asks for memory "within a single virtual memory (VM)
  region", which a run of several mappings is not, so the device may refuse: counted
  ("REFUSED: runs of addresses without a buffer", by the device's reason), and the bytes
  are then refused as before. The GPU case
  `pages_of_a_section_shown_in_another_order_are_read_in_that_order_through_a_buffer_over_where_they_are_shown`
  (`metal4/tests/gpu_library_memory.rs`) is written and **not yet run**: no GPU case runs
  while the game does. For (c) a view of a buffer is cut to the bytes that stand
  (`for_the_gpu_as_far_as_memory_stands`, counted "bytes of a view given as far as the
  game has memory"); a draw, a copy and a ray input ask for all their bytes and stay
  refused. The run's first page names what goes for the root buffers too
  (`root_buffers_in_the_heap`): a piece that begins there is named anew at its next bind.
  *The rows "bytes asked for and found ..." and the first-difference line go* when a run
  has shown which of the three the game does and the others have 0; the kinds that stay 0
  go with their code.

*`Rectangles(...)`*: nothing is left to complete in the draw; see "Rectangles" below, "What
is refused".

Not left out, and counted under names of their own: a draw whose pipeline object holds no
pipeline yet (the game draws nothing then either), and a draw recorded as drawing nothing.

**A pass without a draw** is a clear: the game's clear function still runs for the game's
own books and asks its list only for what the list answers with nothing
(`platform/list_object.rs`, `CLEARS`); the layer puts its own pass where that function
returns (`live/making_clears.rs`), and a clear it cannot make is counted there. **A pass
with a dispatch, a copy or a clear in the middle** goes into the game's list in front of
that work and begins anew behind it on the same targets, which it keeps and stores; none of
this leads to code of the game that asks its list for work.

### What the review got right, and what the code adds

- The replay of the flush was a detour. It gave one thing of value: 950,010 flushes compared
  equal (run seams31), so the places and rules of the state reader are known to be right.
- **Not everything WinMac's dispatch does is translation.** `list/metal.rs` `dispatch_with` also
  keeps resources alive for the frame, turns newly written table slots into Metal heap entries
  (lazily, per table a stage uses), holds some programs back, drops one that would do nothing,
  starts its own code for two blur programs, and orders work by what a dispatch can reach. A list
  of ours needed the first two from the host while it staged the arguments; both are the
  layer's since 24 Dec (the heap of views, the book of commits). The others are the host's choices about programs and are asked as properties of the pipeline
  (`replaced_by_the_host`). The two program hashes in WinMac's `seams_dispatch.rs` go there.
- **The argument bytes are ours** (since 24 Dec; `pass/argument_bytes.rs`). WinMac's own
  `arguments_into` serves only the lists the host records itself.
- Draws read state the game looks up itself: 0.4 million draws in seams31 had no pipeline object
  in the context; the game finds one by a key of the state. The reader calls that function of
  the game (it is not the list's). 1.6 million draws called the owner back first; our draw
  function does that itself.
- The shading rate and the mask over a quad of pixels: the reader gives them; the recorder
  leaves them out and says so in the report. The mask is 16 bits for each pixel of a quad of
  two by two, with which the game fades levels of detail; it is not a mask of samples, as
  the layer read it until 24 Dec (`translation/not_expressed.rs`). Metal has no such state
  at one sample a pixel: the fragment program has to drop the pixel (`docs/todo.md`, Shaders).
  The host leaves it out too, so the comparison of passes does not see it.

### Files: what went

Removed on 24 Dec, in the layer and in WinMac, before any second kind of render pass:

| Was | What it did | Now |
|---|---|---|
| `live/own_dispatch.rs`, `live/own_draw.rs`, `compute/flush.rs`, `compute/argument_flush.rs`, `render/flush.rs` (plan, steps, carry out), `sga/list_calls.rs` | the game's flush as code of ours, sent as D3D12-shaped calls to WinMac's list functions; switches `*_flush`, `draw_state_flush` | gone. Kept of `render/flush.rs`: the reading of what the context was told, as `render/draw_state.rs` (`DrawStatePlaces`, `bound_draw_state_with`), with no note of what the game sent last |
| `compute/dispatch_list.rs`, `render/draw_list.rs`, `HostServices::offer_compute_dispatches_to`, `offer_draws_to` | one list of ours per dispatch or draw that WinMac had prepared from the D3D12 calls; the seam's mode `answer` | gone. A seam of a dispatch or draw function only compares; `=answer` on it is refused (`AnsweredOnlyAsAPass`) |
| `live/host.rs` `ListOfTheHost`, `begin/end_list_calls_of_this_thread` | WinMac's list functions called directly, and its notes of the calls a list got | gone |
| WinMac: `seams_list.rs` (`tell` and the wrappers in `list/metal.rs`, the per-call notes), `list/metal/seams_dispatch.rs` (`WINMAC_SEAMS_DISPATCH`), the offers in `seams_observation.rs` and `run.rs`, `Stream::seams_render_list`, the switch `WINMAC_SGA_RECORDS` | the host's half of the above | gone. The bridge still decodes entry 47 (a render list inside a pass of WinMac); nothing records it |

Cleaned 24 Dec: the 67 fields that only the removed flush read (what the game sent last, its
dirty bits, the objects that say what a record holds) are gone from `authoring/structure.rs`
and the description (82 lines of it, both kinds of context). What is left unread by code are
21 fields that come from the answer key alone (they are what `seams check` holds discovery
against) and 5 read by tests only.

### Order of work

1. Done (seams32): WinMac's `stage_arguments`, pipelines and `insert` as services that use no state of the D3D12 list; the notice before the host records.
2. Done (seams32): the compute recorder and runs of dispatches as one list each. Open: dispatches with counts in a record. The replayed flush is removed (24 Dec).
3. `metal4`: a render pass in the list format and the encoder, with a bounded GPU test (independent of the game).
4. Reading targets and pass boundaries from sga; then the first render pass.
5. Reading resources, views and copies from sga; ray tracing after that.

## The technique, and why

Options weighed:

| Where to take over | Gives sga's own information? | Needs discovery? | Verdict |
|---|---|---|---|
| D3D12 boundary (WinMac owns it) | No: states, passes and views are already flattened into barriers, heaps and root tables | None | Today's path. Kept as the fallback for everything this layer leaves alone |
| Object creation (swap the table pointer of each 16-byte interface object) | Yes, for interface calls | The table, and every place an object is made | Same reach as a table entry, more places to find. Not used |
| Table entries (swizzling) | Yes, for calls through the interface | The two tables | **Used** for interface methods |
| Jumps at the start of functions | Yes, for direct calls | Each function | **Used** for the functions that stand in no table |

**Chosen: one seam per piece of sga, of the kind that piece needs.**

- An interface method gets a **table entry** seam. It is one pointer in read-only data, it names
  the method exactly (even when the linker folded its code together with unrelated code), and
  replacing it changes no code.
- A function that is called directly gets a **function entry** seam. Tables alone are not enough:
  draws, clears, copies, flushes, the barrier builder, list open/close/finish and present are
  called directly and stand in no table. Dispatches too, mostly: docs/graphics-interface/layer-spec.md section 23
  measured that about 93% of the graphics indirect dispatches and over 40% of the direct ones
  never pass the table.
- **No call passes two seams.** When a method's code is also a direct function, only the function
  seam is installed, because it sees every call (`live/plan.rs`).
- The compiler's shortcut (compare the table entry with the expected function, call it directly
  if equal) needs no special handling: once the entry is replaced the comparison fails and the
  call goes through the table, so through the seam.

Both kinds work the same way after installation (`takeover/`): the game's memory is changed by
**one aligned 8-byte word, written atomically, once**. Calls then pass a gate in our own memory
that counts the call and jumps through a cell. Routing a seam to our code, to a comparing version
or back to the game is a store into that cell; code is never rewritten while threads run it (the
crash of run standin7 came from exactly that).

## How discovery works

Input: `sga.description` (made by `seams describe`, committed). It holds, per method and
function, hashes of its **shape**, the call edges between described pieces, and for field
offsets the position of the instruction they can be read from. It holds no bytes and no numbers
from the image.

A shape (`shape/`) is a function's instruction stream with everything a relink or a moved field
changes taken out: addresses, branch targets, field offsets, large immediates. Kept: mnemonics,
registers, operand forms, small immediates (enum values), the displacement of indirect calls
(method numbers). The deep hash also covers the shapes of what the function calls, two levels
down. Function extents come from the image's own unwind table.

Three steps (`discovery/`), each refusing what it is not sure of:

1. **Tables.** Every run of code pointers in read-only data is a candidate. The interface's
   methods, in declaration order, are lined up with the run by longest common subsequence. The
   best run is taken only if at least three quarters of the methods line up and no other run does
   equally well. A method is located only if a method declared next to it lines up next to it
   too. An entry claimed by two interfaces is refused for both. So a method added or removed in
   another build moves the others without breaking them, and a method whose code changed is left
   to the game.
2. **Direct functions.** Candidates are all functions with the described shape, plus the targets
   of already located callers. Call edges then remove candidates (the located `dispatch` method
   must call the located `dispatch` function). Exactly one candidate left: located. None or
   several: left to the game, with the reason.
3. **Field offsets.** Read from the operand of the witness instruction in located code. All
   witnesses must agree. Offsets below 0x1000 get no automatic witness (the same number occurs by
   chance elsewhere) and stay unknown rather than guessed.

In the game's process the image is not named or sized either: it is the mapped image in which
sga is found (`live/process_images.rs`).

### Results against the one build that exists

**Read this first.** `sga.description` was generated from the same build it is checked against
below. So "all right" there shows that describing and discovering agree with each other and that
nothing is ambiguous in this image; it does **not** show that discovery generalises. The only
evidence for that are the altered copies further down and the live image (which differs from the
file in about 54,600 places patched by WinMac's loader).

`seams check <exe> sga.description ../layer/sga_abi.h:answer_key_more.h` (the hand-made addresses are used only as
the answer key):

| | right | wrong | not located |
|---|---|---|---|
| graphics methods | 95 | 0 | 0 |
| async methods | 95 | 0 | 0 |
| direct functions | 50 | 0 | 4 |
| fields of the graphics context | 25 | 0 | 6 |

- Not located, functions: `draw_indirect_a`, `draw_indirect_b`, `draw_indexed_indirect_a`,
  `draw_indexed_indirect_b`. The indexed and the plain variant have the same shape and no
  described caller tells them apart (2 candidates each). They stay with the game.
- Not located, fields: `views_a` (below 0x1000), `upload_cursor`, `upload_left`,
  `barrier_groups`, `barrier_group_count`, `global_barrier` (no described code uses them
  relative to the context; they are reached through the list block).
- Time: 0.5 s on the file, natively.

Altered copies made in memory (`tests/real_game.rs`): a method inserted in the middle of the
graphics table (later methods found one entry further, 0 wrong); a function whose first
instructions were replaced (not located, its callers not located, 0 wrong); a field moved by 0x10
in its witness code (read at the new place); the image laid out as in memory (same answers).

### Live, in the game's process (run seams3, native ARM64 build, day street, 23 Dec)

The layer found the game by itself (the image in which sga is found; no name, size or address
given) and installed **233 seams, all forwarding**: 190 of 190 interface methods and 43 direct
functions. The scene ran to its end, the game closed normally, the log has no fault from the
layer and no unhandled exception, and the one day picture taken looks normal. 128 of the 233
seams were called in the 20 s scene; the busiest: `state_request` 17.4 M calls, `draw_flush`
7.2 M, `barrier_build` 4.7 M, graphics `bind_read_only_view_second` 4.4 M.

Seven functions found in the file were **not** found in memory and stayed with the game:
`table_fill`, `async_table_fill` (WinMac's loader patches their descriptor stores, spec
section 39), and `compute_flush`, `async_compute_flush`, `draw_flush_arguments`, `copy`,
`copy_body`. For these five the cause was not looked at; a deep hash also changes when a
function they call was patched, which fits the two flushes. Two fields lost their witness code
with them (`context_index`, `list`); 23 fields were read.

Not shown by this run: frame time against a control (none in the run), a night scene, a long
session. Two earlier runs failed safely and led to fixes: seams1 (the layer's own thread faulted
reading a region that was listed as readable but not mapped; the game went on) and seams2 (the
game image was skipped because part of its declared extent is unreadable).

### Why five functions were found in the file but not live, and the fix

`compute_flush`, `async_compute_flush`, `draw_flush_arguments`, `copy` and `copy_body` are
not patched themselves. Each calls, within two levels, code that WinMac's loader changes in
memory, and the deep hash covers two levels of callees. Shown for `copy_body` and `copy`: one
function `copy_body` calls starts with a jump written by the loader (list of patched places of
run standin22 against the call targets). For the three flushes the patched code is below
`table_fill` / `async_table_fill`, which they call; that fits what was and was not found live
(the dispatch functions, three levels above, were found), but the exact patched place below the
fillers was not pinned down [L].

Fix (`discovery/functions.rs`): a located caller is a second piece of evidence, so among its
call targets the callee is recognised by its **own** shape; the deep hash is only needed to find
a function with no located caller. Tested on a synthetic chain with a patched function at the
bottom. Run seams5 confirms it: all five are found live and their seams count calls (`draw_flush_arguments` 8.5 M, `compute_flush` 1.9 M, `async_compute_flush` 1.2 M, `copy_body` 49 k in the scene). 237 seams installed, scene ran to its end, no unhandled exception.

Still left to the game in that run: the four ambiguous indirect draws, and `table_fill`,
`async_table_fill` and `copy`. These three were located but had no unwind entry, so their length
was unknown. Looked at since: all three are entry stubs (adjust the context pointer, jump on to
the body) and have no unwind entry in the file either. `shape/extent.rs` now gives such a stub a
certain length (code that runs straight into its jump away), tested on the real exe for every
located direct function. Not yet seen live.

**Limits, plainly.** Only one build of the game exists here, so surviving a real update is
untested. The shapes come from this build's compiler output: a relink, moved fields and added or
removed methods are covered by tests; a recompile that picks other instructions or registers
changes shapes, and those pieces are then *not located and left to the game*, never patched on a
guess. The description would be made again from the new build.

## Modules

One-way dependencies, top to bottom:

| Module | Knows | Does not know |
|---|---|---|
| `image` | the PE format | the game, sga |
| `shape` | x86-64 instructions (iced-x86), the loader's one rewrite of thread storage reads, when a function's length is certain | sga |
| `description` | the description file format | images |
| `discovery` | image + shape + description | how seams are installed, Metal |
| `authoring` | how to write a description from known addresses (the only reader of `prototypes/first-layer/sga_abi.h`); `structure.rs`: which code is reached from which and where a field stands, as positions | the layer at run time |
| `takeover` | gates, cells, atomic patching, undo | sga, discovery, Metal |
| `sga` | the interface as one typed list (`sga/interface.rs`), the direct functions, states, planes | where anything is |
| `answers` | how our code earns the right to answer: compare with the game, then alone (`compared`, `trust`) | what any function does |
| `translation` | what sga's values mean for Metal: states straight to stages, stage barriers | the image, Metal calls, **any D3D12 value** |
| `render` | draws read from the context: the draw (`draw`), everything a draw runs with (`draw_state`), targets and pass boundaries | Metal's calls (it records lists through `seams-metal4`), D3D12 |
| `compute` | compute work read from the context: the dispatch (`dispatch`), what is bound (`bound_arguments`), a table's layout and records (`tables`), the words of the argument bytes that carry sga state (`argument_fields`), comparison points (`comparison`, `tally`) | the image, Metal calls, how the host lays out its bytes |
| `live` | glue in the game's process: find, plan, install, route, report; `host.rs`: what the layer requires of its host and what the host tells it | Metal |
| crate `metal4/` (`seams-metal4`) | Metal's values, recorded lists, argument buffers, the native encoder | the image, sga, discovery, D3D12 |

## Methods

`sga/interface.rs` is the typed description: 95 methods in declaration order, each `Forwarded`
(only edits context memory, stays with the game), `Missing` (carries GPU work or meaning the
layer must own, forwarded until then) or `Implemented`. `sga/direct_functions.rs` lists the 56
direct functions the same way.

| | count | state today |
|---|---|---|
| Interface methods, `Forwarded` | 44 | seam installed, forwards, counted |
| Interface methods, `Missing` | 51 | seam installed, forwards, counted; our answer not written |
| Direct functions, `Missing` | 54 | in the file 50 located, 4 not (the ambiguous indirect draws) |

### Translation

| Piece | Checked how |
|---|---|
| `translation/state_uses.rs`: each sga state to the Metal stages its work runs in, and whether it writes. A table of its own, no D3D12 value | against the game's own two state functions for every state, both planes, both queue kinds (`tests/real_game_answers.rs`, Rosetta) |
| `translation/stage_barriers.rs`: states to Metal 4 stage barriers | same answer as `prototypes/first-layer/mtl4_barrier.rs` at every step of 20,000 random lives of a part (`tests/stage_barriers_match_the_first_version.rs`), but for one state, on purpose |

That check against the game's functions found a second mistake of the first version: for
compute read (state 2) it had taken the graphics queue's column of the game's table for the
stencil plane. The game says: on a graphics queue such a resource may also be read before
rasterisation, on either plane. The new table says so; the first version would not have ordered
a vertex-stage read behind the writer there.

## The Metal 4 back end (`metal4/`, crate `seams-metal4`)

A crate of its own so that it cannot see the game image, discovery or sga.

- `list.rs`: one recorded list as words (set compute pipeline, set argument-table address,
  barrier, dispatch and indirect dispatch with their threads per threadgroup). **One crossing carries one whole list.**
- `arguments.rs`, `heap.rs`, `upload.rs`: argument buffers, heap entries and upload memory,
  written from the Windows side straight into memory Metal reads.
- `native/metal4_encoder.{h,m}`: the native side, 150 lines. Checks a whole list first; unless
  it is sound, nothing is encoded. Knows no device, queue or cache: the host gives the encoder
  and the argument table and knows the pipelines by their handles.
- `native/test_host.{h,m}`: a host for tests (own device, Metal 4 queue, memory cap, timeout).
- Metal 4 only, built for this Mac's macOS (27.0): no availability checks, no Metal 3 queue anywhere.

Checked: 18 unit tests and 4 tests that the header's numbers equal the Rust side's (no GPU);
the layout rule against `prototypes/first-layer/mtl4_compute.m`'s `l4_layout` on 20,000 random argument lists;
and one bounded run on the GPU (`--features gpu-tests`, 4 MB cap, 5 s timeout, no loop in the
shader, 0.12 s): two dependent dispatches (direct, then indirect) each with its own argument
buffer and a heap entry give the right values; recorded in the other order every value differs
(so the test sees order); a dispatch of zero threadgroups runs nothing; a list with one mistake
at its end reaches the GPU not at all. Only compute commands exist so far.

## Does the layer still need WinMac's Metal bridge?

Yes, a thin part of it. The Windows side (x86-64 or ARM64EC, it makes no difference) cannot call
Objective-C. It reaches the native library through ntdll's `__wine_unix_call`, one numbered
entry per call. ARM64EC code is native ARM code but still Windows-side code, so the crossing
stays. WinMac measures a crossing at every start (`call_ns` in the log): **7 to 11 ns** on this
M6, so the crossing itself is nearly free. What costs is what today's path does around it: the
D3D12 translation, the encoded word stream, and its decoding on the submit thread.

Still needed from the bridge: the device, the window and drawable, MetalFX and present, the
shader and pipeline cache (a compute pipeline by its handle, and its threads per threadgroup),
the Metal form of the title's descriptor heaps, the GPU address of title memory (WinMac wraps
the title's memory as Metal buffers, so memory the game owns is readable by the GPU where it
lies), and the order of submission.

**Metal 4 only.** The layer supports no Metal 3 host and no older macOS; its native code is built
for this Mac's macOS with no availability checks. WinMac's native side has a Metal 4 command path
(`tools/metal/bridge/mtl4-cmd-submit.h`, `WINMAC_METAL4_CMD=1`, which the launchers set; every
recorder run here logs "Metal 4 command path active") and an older Metal 3 one. The layer requires
the Metal 4 path: the host tells it how it encodes (`live/host.rs`), and with anything else the
layer installs nothing and says why in the report and the log. There is no fallback.

**How our lists get into the order of submission.** The host's Metal 4 path has its own
`MTL4CommandQueue`, one compute encoder and one argument table per stream, with the same three
addresses per dispatch as our lists carry. So a list of ours needs no queue of its own: the
host's stream gets one entry "a seams list", and its handler gives our encoder the stream's
current compute encoder and argument table. That is exactly the host interface
`native/metal4_encoder.h` was written against.

**Built and run live (run seams10, `WINMAC_SEAMS_DISPATCH=1`; that switch and `seams_dispatch.rs` were removed on 24 Dec, the stream entry is now used by the compute passes).** In the recorder
tree: stream entry `SeamsList` (46), recorded by `list/metal/seams_dispatch.rs` with our
`ListRecorder` on the ARM64EC side (barrier, pipeline, the two heap addresses, the argument bytes
as the list's own upload, dispatch); on the native side `K_SEAMS_LIST` copies the upload into the
command buffer's GPU-visible memory and calls `seams_metal4_encode_compute_list` with the
stream's encoder and argument table. `metal4_encoder.m` is compiled into the bridge as a file of
its own. Result: **every compute dispatch of the game went through our list format and our
encoder** (over 524,288 in the first 30 s, 0 refused), the game runs and the picture is right.
What the lists name is still WinMac's translation (pipeline, heaps, argument bytes); the next
steps replace those inputs one by one with what the layer reads from sga.
One list per dispatch for now, since WinMac's stream interleaves its other commands.

So today's path is already game -> sga -> D3D12 -> WinMac -> Metal 4. What the layer removes is
the D3D12 step and its translation.

## The device: ours

The game's device is the layer's own object (`platform/device.rs`, which stands it at the
start; `platform/device_object.rs` has the table and the census of every method the game
calls, read at every place of the image that loads the device). Each kind has a file that
gives its methods; a method no file gives ends the run by name.

| File (`platform/`) | Methods | What stands behind them |
|---|---|---|
| `device_methods.rs` | +0x40, +0x48, +0x60, +0x120, +0x180, +0x248, +0x270 to +0x288 | queues, command memory, fence, lists, the frame event |
| `record_heap_object.rs` | +0x70, +0x78 | a heap of records, in the game's memory or ours, and the list of the heaps programs read |
| `view_records.rs`, `records_said.rs` | +0x88, +0x90, +0x98, +0xc0, +0x1e8, +0x230, +0x238 | records of views and samplers, told to the heap of views inside the call |
| `target_view_records.rs` | +0xa0, +0xa8 | records of target views, read back by `said_at` |
| `resource_methods.rs`, `resource_object.rs`, `resource_memory.rs`, `resource_description.rs` | +0xc8, +0xd0, +0xd8, +0x360, +0x3f8, +0x428 | a resource object, and the memory it takes on the console |
| `held_objects.rs` | +0x80, +0x138, +0x148, +0x250 | root signature, heap of queries, command signature: held only; a number for the pool of pages |
| `display_objects.rs` | the device's +0x0 | the display side, its adapter, its output and the one mode |
| `virtual_memory.rs` | the import that configures the GPU's addresses | the range of a program's addresses |

What the device takes from the host, and what ends each:

| From the host | What it is | What ends it |
|---|---|---|
| `LayerOptions::pipelines` (`PipelinesOfTheHost`) | the device's +0x1f0 and +0x2b0 are the host's two makers of a pipeline, called as the game calls them; the object they answer is the host's | stays while the translation of the programs is the host's (docs/goal.md) |
| `LayerOptions::allocator_of_the_game` (`AllocatorOfTheGame`) | the game's own allocator, for the two resources the device brings memory along for | stays: the game's memory is the loader's |
| the game's two imports bound to `device_object::create` and `virtual_memory::configure_virtual_memory` | the host's loader binds imports | stays with the loader |

Answered "not implemented" and counted by place (`device_object::not_offered_counts`; a line
of the run at the first call of each): +0x1b8, +0x1c8, +0x218 (a pipeline derived from
another, and from a stored blob), which the game tries before it makes pipelines from
streams, and +0x188, +0x190, +0x328, +0x3b8, +0x420, of which only the place of the call is
known. The counts end when a run has shown the game goes on after each; a method the game
does not go on after gets a file of its own.

A resource answers six of its 18 methods (+0x08, +0x10, +0x40, +0x48, +0x50, +0x58); the
head of `platform/resource_object.rs` says what of the image was read for that and what
was not. The other twelve end the run by name; each ends when a run names it and it gets
its answer. The memory of a resource (`platform/resource_memory.rs`) is known for texels of
2, 4 and 8 samples too, flat and of one level (the street makes two textures of 4 samples;
the rule is read in the host's source and not held against it: that ends with a run in
which the game takes the answer). A description that still ends the run by its reason:
samples in rows, in a volume or with levels, and depth of one or two bytes with levels in
the mode for depth; no place of the game was found that asks for either, and each ends
when a run names it.

The native library (version 13) makes a texture of 2, 4 or 8 samples a texel, of one mip
and drawn into alone, flat or as an array, and a view of one slice or of slices of it
(`metal4/src/target_texture.rs`, `sample_count`); a pass attaches it as any target. Since
26 Dec (C; unit tests only, not in a game) `translation/target_textures.rs` asks for one: the
count is the game's own table's for the texture's mode (two textures of "sample mode 2" were
refused in runs 6 and 8), and `views_for_programs.rs` knows the two shapes of samples (6, 7)
for a program that reads them. Still refused by name (`TextureNotMade::Multisampled`):
several mips, programs writing it, a count Metal has none of. NOT DONE: a read view on a
DEPTH texture of samples through `translation/depth_view_entries.rs`, which refuses the
sample mode by name; the row says in the next run whether the game has one. The game resolves nothing
through its lists (no caller of a list's resolve in the image), so the samples are read by
its programs.

## Where the layer runs

Inside `winmac.exe`, as ARM64EC, since run seams4. `apps/winmac/src/run.rs` calls
`seams::live::install_before_the_game_starts` right before it loads mods and spawns the title's
main thread, with the file the report is written to. Nothing else is asked of it: the layer
has one behaviour (`live/windows_entry.rs`, `LayerOptions`). The crate stays independent of
WinMac.

**No open window.** WinMac's loader maps and patches the title and only then starts its first
thread. Seams are installed in that phase, so no thread can be inside the instructions a
function seam moves. The DLL entry (`DllMain`) still exists for hosts without such a hook and
still has the window.

The gates stay x86-64 code in memory of their own. A replacement written in this crate is
ARM64EC code, reached from a gate through its entry thunk as WinMac's own D3D12 methods are.

## How to plug it in

`install_before_the_game_starts(base, options)` installs every seam of `live/routing.rs` and
those of the start, starts the layer's own side, turns on and routes everything, and answers
how many seams stand; an error names what could not be done, the seams are out again, and the
host must not run the game. `the_imports_of_the_game_are_bound()` is called once the host has
bound the game's imports. The report begins with the fields read and "seams installed and
routed: N", or "nothing installed:" with the error; behind it every part writes its counts
(`live/layer_report.rs`).

## Tests

```
cd seams   # CARGO_TARGET_DIR=$HOME/Downloads/winmac-recorder/target
cargo test --offline                                      # 119 unit tests + first-version comparison
cargo test --offline --lib --target x86_64-apple-darwin   # the same plus 4 that run real gates under Rosetta
SEAMS_GAME_EXE=$PWD/../game_scarlett_master.original.exe SEAMS_ANSWER_KEY=$PWD/../layer/sga_abi.h:$PWD/answer_key_more.h \
  cargo test --offline --release --target x86_64-apple-darwin -- --include-ignored
      # real exe, under Rosetta (some tests run the game's own code); without --target the same natively.
      # 24 Dec, after the merges and with the witness rules in authoring: all pass both ways.
      # Among them, what a start needs of the file: `tests/real_game.rs`,
      # `every_seam_the_layer_installs_has_a_place_the_take_over_accepts` (all 55 seams: a place, a
      # certain length, first instructions the take-over moves), and `tests/real_game_start.rs`
      # (the places the start reads, and every part turned on and every seam routed by the entry's
      # own code, on seams that stand on words of the test).
cd metal4
cargo test --offline                                      # 22 tests, no GPU
cargo test --offline --features gpu-tests                 # + layout against layer/, + one bounded GPU run
```

Before the GPU test: no game may run.

Live: `run/quick.sh <tag>` is the short run for correctness checks (one scene, every wait a 1 s
check, ends when the report shows enough equal calls, at the first difference or after `MAX`
seconds, prints the result lines, closes the game).
`reverse-engineering/live-game/spot.sh` stays for frame times.

## Risks

- Gates are never freed: a thread may be inside one at any time, also after `undo`.
- Functions WinMac's loader patched have another shape in memory; if no located caller
  identifies them they are not located and stay with the game.

## Still written down (not derived)

- **What the three usage bits of a texture mean** (`resources/texture_origin.rs`): render
  target, depth target, written by programs, lowest first. Where the bits stand is read from
  the instruction that cuts them out for the console's description; their meaning is that of
  the low bits of the flags word of that description, as published.
- **What sga's sampler description means** (`translation/samplers.rs::of_sga`): the bits of
  the filter word (0x1 linear between levels, 0x4 linear when magnified, 0x10 linear when
  minified, 0x40 anisotropic, bits 7 and 8 the reduction: 0 none, 1 comparison, 2 minimum, 3
  maximum), the address modes 1 to 5 (repeat, mirrored repeat, clamp to edge, border, mirrored
  clamp to edge), the comparison numbers 1 to 8. Where each field stands is read from the
  game's code; what the numbers mean is not: they are the published numbers of the API the
  game was written against, and the game's own function agrees with them where it branches
  on them (the filter bits, the reduction table).
- **What a stride word is to a translated program** (`translation/view_entries.rs`): the
  bytes of one element in its low bits, 0 for "no buffer here"; constants and raw views
  count in words of four bytes. The shader translation's contract, read in its source
  (`docs/graphics-layer/argument-tables.md`, E.2). The two bits for a format of whole numbers are asked of the
  translation once and not written down.
- **The seconds between two frames** (`platform/frame_seconds.rs`): kept between a sixtieth
  of a second and one second, a fifteenth until two frames were shown. The bounds are a
  choice; the fifteenth is the greatest step the game's own timer gives.
- **The room of the heap's side tables**: 4,096 texels of zeros behind every buffer entry's
  texture buffer (`metal4/src/view_heap.rs`); at most 65,536 typed views over one buffer of
  the game's memory (`src/memory/typed_views.rs`), not measured. Choices.
- **A whole buffer is made resident at the first address given in it** (`src/memory/book.rs`):
  a commit's buffer whole, a section whole. What that wires in a drive is not measured.
- **The room of the table in `live/heap_of_views.rs`**: records that lie in no heap
  (65,536). A choice, with an ERROR row for "no room".
- **The four words of a sampler fixed in a program** (`translation/samplers.rs::
  of_program_words`): the console GPU's published sampler words, as the shader carries them.
  They leave when shaders are ours (GOAL order 2).
- **The room for all tables of fixed samplers** (`live/samplers_of_the_layer.rs`,
  `ENTRY_COUNT_OF_ALL_FIXED_TABLES` = 16,384 entries, 384 KiB): a choice. A list that finds
  no room keeps the host's table and is counted ("ERROR: tables there was no room for").
- **The cap on the textures of the layer** (`live/target_textures_of_the_layer.rs`, 2 GiB of
  texels until a report gives the bytes of the textures programs write; 1 GiB before) and the caps of a share of the map (`live/bytes_a_pass_reads.rs`): choices.
- **That a texture in the GPU's memory is never read by the CPU in place**
  (`translation/target_textures.rs`): nothing read says so. A texture for which it fails must
  stay the host's until reading back is designed.
- `translation/streamed_formats.rs`: which pixel format of Metal a streamed texture has, the
  bytes of one of its elements and the texels along it (1 or 4), per format number of sga: 19
  lines. Twelve block formats, which the records on disk have (BC1, BC3, BC4, BC5, BC6H, BC7,
  each plain and its second form), and seven of plain texels met in the running game
  (seams178: sga's 10, 11, 28, 29, 54, 65, 87, which are RGBA16 float and unorm, RGBA8 and its
  sRGB, R16 float, A8, BGRA8). Written as the colour table below is, from the console
  interface's published numbers and `Metal/MTLPixelFormat.h`. A number with no line is
  refused and counted with its value.
- **The cap, the heap and the round of the streamed textures of the layer**
  (`live/streamed_textures_of_the_layer.rs`: 1 GiB, 256 MiB, 64 bringings): choices.
- `translation/depth_view_entries.rs`: a read view that names both planes of a depth texture
  shows the depth (sga names a whole resource without looking; the console reads one plane
  through one view). Not read in the game's code; E3's compare of the entry with the host's
  is its check. In seams200 one texture of format 20 was read so at 109,606 fills.
- `translation/views_for_programs.rs`: the words of the description of a view the game hands
  the device (which word holds the format, the shape, the levels, the slices, the plane and the
  least level, for a read and for a written view; of a written view of a volume the first slice of
  depth and their count), the numbers 4, 5, 8, 9 and 10 of the five shapes, the
  word `0x1688` of components in their own order, and the format a program reads the depth
  plane in (41, 21, 56 for the three depth formats and 119 for 16 bits with stencil; 22 and 120
  the stencil planes). From the console
  interface's published description of a view; `platform/records_said.rs` reads the same words
  for the numbers of a record.
- `translation/target_formats.rs`: which pixel format of Metal a colour target has, per format
  number of sga (45 lines; every other number is refused with its value). The numbers are the
  console interface's published ones: the title keeps no table of its own and hands sga's byte
  to the console unchanged (read in the one build). Each line is written from that published
  list and `Metal/MTLPixelFormat.h`, where both say the same components, widths, kind of number
  and order. The place of the byte in a target view is discovered (`target_view_format`); that
  zero there means "the texture's format" is written down in `resources/view.rs`. What the host
  makes for the same view is to be the check of the table, not its source; not yet compared.
- `translation/state_uses.rs`: what work in each of the 35 states does, in Metal's terms. The
  meaning of sga's enum, learned from this build; every entry is checked against the game's own
  state functions by a test, not yet at start-up in the game.
- `authoring/structure.rs`: instruction positions of witnesses, per kind of context. Used only
  to write the description; a build compiled differently needs them picked again.
- `sga.description`: hashes and witness positions made from this build. Generated, not typed.
- `sga/interface.rs`, `sga/direct_functions.rs`: names, order and meaning of the methods.
- Tuning constants of discovery, named in the code; 20,000 equal calls before answering alone.
- `translation/record_bounds.rs`: what the record of a mesh draw holds (`MESH_RECORD`: the
  first number is the count of a row of threadgroups, the two behind it are not counts), known
  from the host's rule and from seams96, not from the game image; and two guards of ours
  (2^26 vertices times instances of a draw, 2^20 threadgroups of a dispatch), numbers nobody
  derived; and the host's number for the threads of the dispatches from records of one list
  (2^27, `MOST_THREADS_OF_A_LIST`), taken over, not derived. The bound of mesh threadgroups is Metal's on an M4.
- `reading/tables.rs`: the bit of a table entry that marks "takes the last kind of empty record"
  (bit 15: the fill tests the sign of the entry's low word, which no operand spells out); that a
  slot is one address and an element count one 16-bit word (the operand sizes of the witnessed
  instructions, not read by discovery); the three categories and their order in a layout; that
  there is one empty constant buffer. The layout of the bit-field instruction's control word is
  x86's, not the game's.
- `reading/arguments.rs`: that a table and a root buffer are named by one 64-bit word,
  a constant is 32 bits and a parameter number one byte (operand sizes again); the order of the
  flush (tables, buffers read, buffers written, constants); a sanity limit of 16 table banks.
- `live/table_fills_heard.rs`, `live/table_objects_heard.rs`, `live/dispatch_functions.rs`: the argument lists of the functions that are
  routed (dispatch: context and three counts; table fill: context, layout, table; the barrier).
  Discovery finds where a function is, not what it takes.
- `render/pipeline_key.rs` (the key a draw's flush makes for a pipeline when the context was
  given no pipeline object; written 24 Dec, compared with the game's by the switch
  `pipeline_by_key`, NOT yet run live, and not used by anything else):
  that the two halves of the key's first words change places (checked: the order word of the
  copying instruction must be the one for that); that a part of the key is as long as the gap
  to the next part and the last part one byte, with which the key ends (checked: the parts must
  stand in the order the flush writes them, the masked byte and the class must come out as one
  byte, the last format must follow the first ones in the context as in the key); the shape
  of the rule that makes the class of a primitive (equal to a first value, equal to a second
  under a mask, equal to a third, else below or from a limit). Its ten constants are read from
  the code by discovery, so another build with other constants is read right and one with
  another shape of code fails at `from_fields`; the shape itself is not checked beyond that.
  The byte-for-byte comparison with the key the game's own flush passes (the seam on
  `pipeline_by_key`) is what will cover it, and comes before any use.
- `reading/counts_record.rs`: that a buffer's flags are one 16-bit word, the start of a part 32
  bits and the object one address (operand sizes); that any of the witnessed flag bits means
  "a part of a larger buffer".
- `live/games_context.rs`: the argument lists of the game's functions that
  are called (opening a list: its block; handing
  out a table: block, where to put it, slot count; filling one: context, layout, table; the
  owner's callback: context, changes, its argument), and of all ten draw functions.
- `render/draw_state.rs`: that a pipeline object is ready when the highest bit of its witnessed byte
  is set (the game tests the sign, which no operand spells out); the operand sizes of the fields read (a primitive one byte, a stencil reference 32
  bits, the mask over a quad of pixels 64, a viewport six floats, a scissor four whole numbers, a depth state
  number 16 bits).
- `render/prepared_states.rs`: the order of the bytes inside the groups the game's code copies as one (fill, cull,
  winding and bias; clamp then slope scale; compare then stencil test; a face as fail, depth fail, pass, compare, the
  front one first), that the depth test is a state's first byte, and that a counted word of a state is 8 bytes.
- `translation/fixed_state.rs`: sga's numbers for fill, cull, the compares and the stencil operations (inferred
  from the shape of the states, not seen; the first compare run shows them).
- `translation/not_expressed.rs`: that the 64 bits of the mask are four pixels of a quad with 16 bits
  each (read in the host's notes on the game's list function, not witnessed in the game's code).
- `live/compute_pass.rs`: the argument list of the dispatch function given its counts (context
  and three counts), and that it dispatches with exactly those counts.
- `metal4/`: the list format's mark and command numbers (ours, not the game's), Metal's own
  enum values, the deployment target 27.0.
- In WinMac's `list/metal.rs` (`host_runs_dispatches_itself`): the hashes of the programs the
  host keeps for itself (its own choices about programs, asked from here as a property of the
  pipeline).
- In WinMac (`~/Downloads/winmac-recorder`, not this folder): stream kinds 46 and 47 for a seams list and a seams render list,
  the switch names, and the relative path to this crate in two `Cargo.toml` files.
- `resources/parts.rs`: how the three words of a range of parts are packed (mip bits, the plane
  bit, the layer shift): the meaning of sga's value, spelled by no single operand.
- `resources/texture.rs`: that kind 0 is a texture of a single row (the game tests the number for
  zero).
- `resources/tracking.rs`: that a record of the table is one address, that a state entry is a
  32-bit state word followed by a 32-bit stamp, and that a clear value is four floats for a
  colour, or a float and a byte for depth and stencil (operand sizes). The bytes the states of
  one part take are derived (the witnesses `tracking_record_part_states_multiple` and
  `_shift`, the first read with the operand kind `multiple`).
- `resources/copy.rs`: that a box is six 32-bit numbers in the order left, top, front, right,
  bottom, back; that a part is 32 bits, a first byte and a byte count 64 bits, the bytes of a
  row 32 bits; that a side of memory keeps its address where a resource would stand, its byte
  count where a first byte would and the bytes of a row where a byte count would.
- `render/targets.rs`: the numbers of sga's five states for targets (colour target, and the four
  of depth and stencil written or tested): the meaning of sga's enum.
- `render/pass_boundary.rs`: the names of the 14 functions of the game that set targets for
  their callers (`TARGET_FUNCTIONS`); where they are is found by shape.
- `takeover/memory.rs`: Windows' own layout of the first 64 thread slots (in the thread's block
  at `gs:0x1480`), where a gate notes the return address of the call it passes. Not the game's.
- Authoring only: `prototypes/first-layer/sga_abi.h` and `answer_key_more.h` (functions mapped after `prototypes/first-layer/`
  was frozen) are the answer key the description is written from; the layer at run time never
  reads them. A key is given as one file or several with `:` between them. The key's field
  `depth_read_only` is misnamed (it is the byte "shaders read the depth target"); the layer
  reads the same place under `depth_read_by_shaders`, from a rule of its own.

## The compute path

Everything is read from the context where the game keeps it, at places witnessed in the game's
own code (the compute flush and the table fill of each kind of context), and judged in the
running game against what the host held for the same call. One run checks every point; each
point has its switch, counts its verdicts and keeps its first difference with the values.

Live results (native ARM64, street by day, Metal 4 command path):

- Run seams13 found two mistakes at once, each named by its point: the table fill was not
  located because WinMac had already patched its stores (now the layer is installed right after
  the image is mapped, before WinMac changes any code), and every table place was 0x10000 off
  (the word the game keeps for the heap's start is not the one the host's bytes count from; now
  the host gives its own word with the field).
- Run seams14 (a few seconds in the scene): every point equal, no difference.
- Run seams16 found a third: a dispatch the host drops before it builds anything (its pipeline
  not made yet) was judged against the arguments of the dispatch before. The host now says which
  dispatch its arguments belong to; such a call is counted as "host built none".
- Run seams17 (240 s in the scene, `dispatch=answer` for both kinds): the first 20,000
  dispatches of each kind equal at all three points, then **the layer recorded 2,717,565
  graphics and 3,396,754 async dispatches itself**, none refused by its checks or by the encoder,
  dispatch still equal for every one of them (2,737,565 / 3,416,754, no other verdict). Table
  content equal 41,377,492 / 1,166,469. Async barrier alone 11,922,149; graphics barrier equal
  8,853. Picture at the end right. Not shown by this: that every output byte is the same (the
  picture is the only check of the result), and frame times (comparing every table costs).

- Run seams21 (150 s): the dispatches whose counts are in a record, both kinds: equal at every
  point for the first 20,000, then the layer gave the argument bytes of 3,355,792 graphics and
  448,700 async such dispatches; dispatch equal for all (3,375,793 / 468,700), no difference.
  The four fields of a buffer of sga this needs were read from the game's indirect dispatch
  function and gave the host's record at the first try.
- Whose the words of the argument bytes are, counted over the judged dispatches (runs seams22):
  between a fifth and a third carry sga state (table places, constants); the rest are the
  host's own (addresses of its page table, stride table, ray structures, static samplers, and
  of root buffers in its own memory). Those are not sga's to give: they belong to the host's
  shader translation and memory model, and stay the host's until resources are the layer's.

What is whose in a dispatch the layer records:

| Ours, from sga | Still the host's (WinMac) |
|---|---|
| which pipeline object, the threadgroup counts | the Metal pipeline made for that object (shader translation), threads per threadgroup |
| table places, constants, buffer address halves in the argument bytes | the layout of the argument bytes; its own addresses in them (page table, stride table, ray structures, static samplers); addresses resolved again at submission |
| the list and its place in the encoder (our encoder, the host's command buffer) | heap entries: the game's fill writes D3D12 descriptor records, WinMac turns them into Metal entries; the heaps' addresses |
| | barriers between passes, resources, views |

Until run seams26 the game's own dispatch function still ran: it flushed sga's state into D3D12
calls and its Dispatch call was the moment of the host's offer. Since then the function itself
is the layer's, see the next section.

### The flushes: what "no D3D12 for a pass" takes

Read in the game's code (compute flush, the flush of a draw's arguments, the dispatch and draw
functions), not built:

- Every dispatch and draw function has the same opening: open a list if the context has none;
  merge the context's dirty word into two kept words through a mask in the image; when two
  bits of it are set, call a callback kept in the context, with a counter raised around it;
  then the flush if anything is dirty; then mark graphics state dirty again (compute) or not;
  then the one D3D12 call. A function of ours in place of the game's has to do exactly this,
  from about ten more witnessed places per function.
- The flush itself (about 240 instructions for compute) compares and stores the last set
  pipeline and root signature, walks the table banks (allocates a table, calls the fill, adds the
  heap's start), then root buffers and constants, each behind its dirty bit. It also writes into
  the list object itself (an inline command path of the console's list that WinMac keeps closed).
- So the step that removes D3D12 from a pass is one module: our own opening and our own flush,
  keeping the game's dirty words exactly, and handing the host the pipeline object and the
  bound arguments through an interface instead of through the game's list object.

**Built for dispatches and verified live, then removed on 24 Dec** (what follows is history: the
code is at the tag `seams-own-dispatch-barriers-verified`; a pass of the layer reads the bound
state whole and needs no flush) (`compute/flush.rs`, `live/own_dispatch.rs`; what
the game's code does is written down in docs/graphics-interface/layer-spec.md sections 80 and 81):

- `compute/flush.rs` is the flush: `plan` only reads the context and says what the flush will
  do, as steps in the game's order; `carry_out` does it and leaves the context as the game's
  flush leaves it. What it reaches outside the context is a `FlushWorld`.
- `live/own_dispatch.rs` is the function around it: list opened by the game's function if the
  context has none, on a graphics context the spread of the changes noted together into the two
  kept words, the callback of the context's owner with its counter, the flush, the mark that
  draw state has to go again, and the dispatch on the host's list
  (`live/host.rs`, `ComputeListOfTheHost`: eight functions; `list` is the game's list object,
  which the host knows its own list by, and the layer calls none of its methods).

| Run | What | Result |
|---|---|---|
| seams26 | async dispatch as code of ours | 20,000 flushes equal, then 2,049,551 whole dispatches by the layer |
| seams27 | plus the graphics kind | 20,000 equal, 1,220,088 by the layer |
| seams28 | plus both functions for counts in a record | 20,000 equal each, 2,912,513 and 251,486 by the layer |
| seams29, seams30 | plus the gathered barriers sent by the layer (no call of the game's function for it) | every point equal, no difference; seams30 (100 s): 814,914 / 1,301,599 / 1,923,086 / 153,534 whole dispatches by the layer, picture right (`local/live-game/shot-seams30-quick.png`), log without a fault |

In all of these the draws ran with their arguments by the layer as in run seams25, and every
other comparison point stayed equal. **So since run seams26 a compute pass's dispatches reach
the host's Metal 4 path with no call from the game's code into its list object**: the game's
dispatch function, its flush and its barrier sending do not run. Still the game's: the function
that opens a list, and the two that hand out and fill a new table (they write D3D12 descriptor
records, which the host turns into Metal entries). Still the host's own translation: what the
eight list functions do with what they are given (they are WinMac's D3D12 list methods, called
directly).

Next for compute, in this order: (1) heap entries from sga's views. The fill only copies records; what a
view is (resource, range, format) is said once, when the game makes the view, so the view makers
must be taken over and each view kept as a Metal entry; the host must give the Metal resource of
an sga resource. (2) Our own table fill writing those entries, and the argument bytes' table
places from it. (3) Then the flush itself: pipeline, tables, buffers, constants set by the
layer (done, above). (4) Copies.

## The render path

As for compute: read from the context at witnessed places, judged in the running game against
what the host held for the same call.

| Point | Switch | Ours | Judged against |
|---|---|---|---|
| the draw | `draw_b=compare`, `draw_c=compare`, `draw_mesh=compare` (one per draw function: indexed once, indexed with instances, a row of mesh threadgroups) | the pipeline object the context set last, read after the game's code (the game chooses the pipeline inside its flush), and what the game asked to be drawn | the draw the host saw arrive during the call; none when the context has set no pipeline |
| recording | `draw_mesh=answer` (needs the two points above) | a render list: for every stage the heaps and the argument bytes with our words, then the mesh threadgroups | nothing: it replaces the host's arguments and draw, after 20,000 equal calls at every point and no difference ever |

Live results:

- Run seams22 (120 s, day street): the draw equal for `draw_b` 84,288, `draw_c` 22,004,
  `draw_mesh` 989,000 (and 3 times nothing drawn while no pipeline was set, as predicted); bound
  arguments and argument words equal 36,801 (every draw until 20,000, then one in 64). No
  difference at any point, at the first run. Of the argument words of a draw about a fifth
  carry sga state; the rest are the host's own addresses.
- Run seams23 (100 s, same scene): `draw_mesh=answer`. After 20,000 equal draws the layer
  recorded 741,237 mesh draws itself (every one offered; none refused by the recorder or by
  the encoder), the draw still equal for all 761,237; the other draw functions and all compute
  points equal as before; the picture is right (`local/live-game/shot-seams23-quick.png`). These are the
  first objects on screen drawn from a list of ours. WinMac commit `543fa7c`.

What is whose in a draw the layer records:

| Ours, from sga | Still the host's (WinMac) |
|---|---|
| which pipeline object, the threadgroup counts | the Metal pipeline made for it, threads per mesh threadgroup |
| table places and constants in every stage's argument bytes | the layout of those bytes; its own addresses in them, which it finishes at submission (the layer says where each stage's bytes are in its list) |
| the list: every stage's argument table and the draw, encoded by our encoder | the render pass and its targets, the pipeline and fixed state set on the encoder, viewports, scissors, heaps |

The game's own draw function still runs, as for a dispatch. A mesh draw needs no vertex or
index buffer, which is why it comes first: an indexed draw also needs the index buffer's place
in the host's memory, which the host resolves again at submission.

Resolved since (run seams25): discovery gives such a pair its two places as a set (`Discovery::look_alikes`: as many places fit as there are described functions with that code), a seam goes on each, and each is told apart by the signature it hands on (`render/record_signatures.rs`, 24 Dec; before that by the host's first draw). What follows was the plan.

The four indirect draw functions discovery cannot tell apart (`draw_indirect_a` and
`draw_indexed_indirect_a`, and the two `_b`) are pairs of the same code that differ only in the
command signature they read from a global of the image. Read in the code: the game makes its
five signatures in one function, one after the other (draw, indexed draw, the console's
dispatch, dispatch, mesh), each from a description with its record size (16 bytes for a draw,
20 for an indexed draw). The way to resolve the pairs without a guess: install the same seam on
both functions of a pair (their code is the same, so one gate fits both) and let each say what
it is at its first call, by asking the host what the signature it passes is. Not built.

### Rectangles

The kind of primitive the layer refused as `Primitive(OwnClass)` (134,793 of 1.1 million draws
in run seams37) is a list of rectangles, three corners each. Read in the game's code, in the
one build that exists; nothing here was compared in the running game and no rectangle has
been drawn by the layer.

- Where the game writes the corners itself (39 places, all through its immediate drawing:
  ask for room, write vertices, draw) it writes three vertices of 24 bytes for one rectangle,
  or `3 * n` for `n`. One such rectangle is the whole target: top left, bottom left, bottom
  right, with texture coordinates (0, 0), (0, 1), (1, 1). So the corner left out is the one
  opposite the right angle and continues the other three in a straight line: first + third -
  second here. After such a draw the game sets the kind back to triangles.
- Nothing in the draw functions is special for this kind: the flush tells the list the
  number unchanged, and count, instances and indices go on as asked. Three forms are in use:
  vertices in order with one instance (the immediate drawing); vertices counted in a record
  (the place with 180 draws a pass); indices counted in a record, with an index list set for
  that draw (the places with one draw a pass).
- The kind sits in the pipeline: a ready pipeline carries the number and sets it with
  itself, and the key of a pipeline has a class for it apart from triangles.
- The immediate drawing feeds the vertex program from a vertex buffer. For the two record
  forms it was not read whether the pipeline reads vertex buffers.
- Not in the game's code, because the console's hardware does it: which corner has the right
  angle when the order differs, and what an output that is not interpolated gets at the
  fourth corner. The host's reading: the corner opposite the longest side.

How they are drawn: a pipeline of an object and a mesh stage; the game's vertex program runs
in the object stage and a program the host's translation makes from that program's outputs
adds the corner. That is exact, with or without vertex buffers. The host's other way for
vertex buffers (a pipeline for triangles and a copy of the vertices with a fourth made from
what the vertex program READS, right only for a straight-line program) is deleted with
patch 0115, in the host's own drawing too.

What Metal 4 has (no rectangle primitive, no geometry stage). Costs are counts of work;
nothing was measured.

| Way | Exact | What it takes |
|---|---|---|
| object and mesh stage (the host's pipeline, in use) | yes | the vertex program runs 3 times a rectangle; a mesh draw has no instances and no first vertex, so instances are a second row of threadgroups and the numbers of the draw are told to the object stage; a record is rewritten to threadgroup counts by a step of ours before the pass |
| vertex stage: six vertices a rectangle as triangles, the stage reads the three corners itself and runs the game's vertex program on each. **Waits for shader work** | yes | the vertex program runs 18 times a rectangle; a plain draw, instances as they are; a record needs its count doubled; needs a new vertex function that fetches by number (not Metal's vertex fetch) and is told first corner or first index, base vertex, the byte count of an index and the stride of each buffer; the border would say at which bindings |
| the vertices copied with a fourth, or an index list | no | made from what the program reads; an index list alone cannot name a vertex that is not there |

What the layer does (`translation/rectangles.rs`, `pass/render_run/draws.rs`): a pipeline
says through `RenderPipeline::completes_rectangles` that its object and mesh stage make the
corner. Rectangles of corners in order, counted, are then recorded as mesh threadgroups:
enough object threadgroups for the corners of the whole rectangles, a row for every
instance; the object stage is told the numbers of the draw as a record of a draw holds them
and a word of nothing, and both stages the sizes of the stages, written by the layer
(`translation/stages_that_complete_rectangles.rs`).

All four forms are drawn (`pass/render_run/rectangles_drawn.rs`): corners in order or named
by indices, counted in the call or in a record.

- **Corners named by indices.** The stages are told the size of an index and where the index
  list starts; the numbers of the draw carry the first index and the base vertex. A record
  of indices goes through a step of its own (`StepKernel::ThreadgroupsOfRectanglesByIndices`)
  that holds the record against the index list: a record that reaches past the list draws
  nothing and is counted (`recordsOverTheBoundCount`).
- **A vertex program that reads vertex buffers.** Its object stage fetches the vertices
  itself, from a table the layer tells it at buffer 6 of the object stage
  (`ArgumentTableIndex::GeometryVertexBuffers`): for each slot of the game the GPU address,
  the byte count and the stride of the vertex buffer bound there. A slot the pipeline reads
  with no buffer bound refuses the draw (`NoVertexBuffer`).

What the stages read, and where it was read. The layouts are those of the shader converter's
geometry emulation. They were read in a program converted for it on this Mac (a vertex
program of our own with two inputs, compiled with the host's DXC front end, converted with
converters 4.0.3 and 4.4.0, disassembled with `metal-objdump`), not from memory and not in
the game:

| Buffer of the object stage | What | Read in the converted program |
|---|---|---|
| 0, 1 | the two heaps | as for every translated stage |
| 2 | the arguments of the vertex program | `top_level_global_ab_vertex` |
| 4 | the numbers of the draw, five words: count, instances, first (vertex or index), then first instance; with indices base vertex, then first instance | `DrawArguments`; the stage adds word 2 to the place in the index list |
| 5 | the sizes of the stages, 24 bytes: size of an index (0 none, 1 two bytes, 2 four), topology, threads per patch, primitives per mesh threadgroup, corners per object threadgroup, primitives per mesh threadgroup, runs of the mesh stage, two words of nothing, the address of the index list from its start | `uniformsTy`; the index is read at `list[place + first index]` |
| 6 | the table of vertex buffers: 16 bytes a slot (address, byte count, stride) | `vertexBufferAndLength`; the fetch reads `address + stride * vertex + offset of the element` |

The fetch of a vertex is a function of its own that the converter writes from the game's
vertex layout and the object stage calls by name (`irconverter_stage_in_shader`). **The
converter faults on a layout that leaves out an input the program reads** (seen with both
converters: a layout without one of the two names); the host's function refuses such a
layout by the name of the input before it asks.

**The host's half (WinMac patch 0115), and what the pipeline of the layer is made from.**
WinMac makes no pipeline for rectangles that read vertex buffers. Its translation gives the
stages converted, as bytes; it makes no Metal object:

```rust
// winmac_gpu::seams_pass
pub fn stages_that_complete_rectangles(pipeline_object: usize)
    -> Result<StagesThatCompleteRectangles, NoStagesThatCompleteRectangles>;

pub struct FunctionOfALibrary { pub library: Vec<u8>, pub name: String }

pub struct StagesThatCompleteRectangles {
    pub object_stage: FunctionOfALibrary,        // the game's vertex program
    pub mesh_stage: FunctionOfALibrary,          // adds the fourth corner
    pub fetch_of_a_vertex: Option<FunctionOfALibrary>, // None: no vertex layout
    pub vertex_output_byte_count: u32,
    pub payload_byte_count: u32,
    pub triangles_per_mesh_threadgroup: u32,
    pub runs_of_the_mesh_stage: u32,
    pub vertex_slots: u32,                       // a bit per slot of the game
}
```

- Both stage functions are made with two function constants: `tessellationEnabled` (bool,
  false) and `vertex_shader_output_size_fc` (int, `vertex_output_byte_count`).
- `fetch_of_a_vertex` is linked into the object stage (a static linking descriptor with the
  function; the object stage names it as a visible function).
- Corners per object threadgroup, as the host works it out for its own such pipelines: whole
  triangles of `payload_byte_count / vertex_output_byte_count`, and no more than the
  pipeline's `maxTotalThreadsPerObjectThreadgroup`. Fewer than three is no pipeline.
- The fragment stage is the pixel program, converted as for any pipeline. The arguments of
  the object stage are those of the vertex program.
- It converts anew at every call and keeps nothing; whoever makes the pipeline keeps it.
- Refusals by name: not a rectangle list, no vertex program, a program not translated, a
  pixel program that reads the corners a rectangle does not give it, no program for the
  fourth corner, a vertex layout that cannot be said (more than 16 elements, a slot past
  15), no root signature, and the converter's own word.

Until the layer makes that pipeline, a pass that draws such rectangles is refused and
counted: `NotSupplied::NoPipelineYetForRectanglesThatReadVertexBuffers`, report row "no
pipeline: none is made yet for rectangles that read vertex buffers". **Deleted by:** the
layer's pipeline from these stages (the lead's pipelines from translated functions); the
host's own pipeline for rectangles without vertex buffers (bridge kind 3) goes in the same
step, since one function gives the stages of both.

Corners in order counted in a record (the place with 180 draws a pass) are drawn by **a step
before the pass**: a small piece of compute work of the layer's own, encoded by
`graphics-layer/metal` in a compute pass in front of the render pass (`PassCommand::StepBeforeThePass`,
`native/metal4_pass_steps.m`). Its kernel reads the record as the host bounded it (the open
word of a record of a draw, as for any draw from a record), takes its parameters from the
list's own upload bytes and writes its results into them, apart from every other piece: the
three threadgroup counts by the rule above, and the numbers of the draw for the object stage.
The draw reads its counts there (`PassCommand::DrawMeshThreadgroupsOfAStep`), the object
stage its numbers. The pass waits for the step with every stage (Metal's headers name no
stage for the reading of a draw's counts). The form is general: a kernel, one address it
reads, parameters in and results out in the list's upload bytes; later steps (our own bounds
in place of the host's clamp, culling) take the same form.

- The bound of such a draw is the guard of the record bounds (`MOST_MESH_THREADGROUPS`,
  1,048,575 threadgroups), against a record with senseless counts; Metal names no limit
  for the grid of an object stage (Apple's Metal Feature Set Tables, 23 October 2026). A
  draw beyond it draws nothing at all and is counted on the GPU (`SeamsPassSteps.cutDrawCount`); the host can say the count.
- A step whose record is not mapped at submission is left out and counted with the draws
  left out; its results stay zeros and its draw draws nothing.
- It needs of the host: the steps object handed to the encoder (`SeamsPassHost.steps`), and
  a list's upload bytes put
  afresh at every encoding into memory the GPU may write (WinMac's does: read in its bridge,
  `reverse-engineering/live-game/results/winmac-steps-before-a-pass.patch.txt`). No stream command of its own.
- On the GPU (`gpu_pass`, `step_cases`): eleven corners give three threadgroups, a record
  without corners and an unmapped one draw nothing, the object stage reads the numbers, a
  draw beyond the bound draws nothing and is counted. Not yet run in the game.

What is refused, each with the form of the ask (`RectanglesRefused`): two reasons, and
neither is reached by a pipeline `pipelines/render.rs` makes for a rectangle list.
`PipelineDoesNotCompleteThem`: the draw's kind is rectangles and the pipeline bound was not
made for them (the kind sits in the game's key of a pipeline, so the game does not do it).
`VertexBufferSlotBeyondTheTable`: a slot past 31, and the game has 16. The sizes of the
stages are no refusal of a draw any more: whole rectangles an object threadgroup, a mesh
threadgroup that gives a triangle, and sizes of sixteen bits are what
`SizesOfTheStages` is made of at the pipeline's making
(`translation/stages_that_complete_rectangles.rs`, `CornersOfAnObjectThreadgroup`), and a
pipeline without them is not made (`NoPipeline::NoRoomForARectangle`). So all four forms of
the ask are drawn, with or without vertex buffers, and what can still keep a screen-space
pass out of the picture is not in the draw: the translation refusing the stages (a pixel
program that reads the corners a rectangle does not give it, a vertex layout that leaves
out an input the program reads), or the reasons every draw has (its arguments not staged,
its bytes in no memory).

### Row 3: what the host draws or dispatches itself

Read, not run: the host's rules in `crates/winmac-gpu/src/list/metal.rs`
(`host_runs_dispatches_itself`) and `list/metal/seams_pass.rs` (`host_draws_it_itself`), and
the log and report of seams76-guard (about 3,010 frames, RAYS=0). Nothing here was built.

The groups: (1) nothing is required any more, the layer can take it as it is; (2) a real
need, to be written in the layer; (3) belongs to ray tracing or upscaling and waits; (4) a
workaround of the host that ours should not have.

Dispatches, in the order the host tests its rules:

| Rule of the host | Programs in this run | What the host does | What the title or Metal requires | Group | Count |
|---|---|---|---|---|---|
| the structure builder is held back | the builder DLL's 53 pipelines | runs none while any lacks a host pipeline; always held with RAYS=0 | the builder whole, or no ray tracing | 3 | not counted; not known whether they pass a function of sga at all |
| a copy kernel that may do nothing | one program of the builder's | leaves it out when it copies onto itself | nothing; speed | 4 (and 3) | not counted |
| probe ray programs | `CS_ScreenProbes_EvaluateRayRequests`, two variants | zeroes their ray buffer first, only with a switch the launcher does not set; the rule keeps them whatever the switch says | repairs a consequence of the ray passes left out | 3 | not counted |
| roles of the ambient estimate (`WINMAC_AMBIENT=estimate`) | six `CS_ScreenProbes_TemporalResolve*`, `CS_UpdateHistory`, `CS_CacheScreenSpaceRadiance`, `CS_RayBudgeting_Fill`, `CS_DeferredFallbacksWater_SkyProbe`, `CS_DeferredFallbacksAlpha_SkyProbe`, `CS_AccumulateLocalLightInscatteringVolume` | the title's dispatch unchanged, then passes of its own right behind it that replace or bound what it wrote | a stand-in for ray-traced indirect light | 3 | not counted |
| alpha light (`WINMAC_ALPHA_LIGHT`) | `CS_SpatialFilterAlpha` | clears the light volume right behind the dispatch | a stand-in for rays that hit | 3 | not counted |
| drain before (`WINMAC_DRAIN_BEFORE`) | `CS_BatchCullBatchCSMeshlets` | ends and commits the command buffer in front of its indirect dispatch; found by trial | the count in its record is written by GPU work just before, so the bounded copy of the record must be made behind that work | 2, as the case row 1 must show (a record bounded by a step of our list, placed behind the title's earlier work); the cut itself is 4 | not counted |
| copies asked for (`WINMAC_METAL_KEEP`) | none: a diagnostic, off | keeps memory around a dispatch | nothing | 4 | 0 |

Draws:

| Rule of the host | Pipelines in this run | What the host does | What the title or Metal requires | Group | Count |
|---|---|---|---|---|---|
| quad mask (`WINMAC_METAL_QUAD_MASK`, off by default) | none | a second pipeline whose pixel program drops masked pixels | the title's mask over 2x2 pixels for fading levels of detail, which Metal has no state for; host and layer both ignore it today, so both levels are drawn whole | 2, with shader work | 0 |
| wires drawn again (`WINMAC_WIRE_OVERLAY`) | none refused in seams76 | keeps wire draws and draws them again at output size behind the upscale | conservative rasterization, which Apple GPUs lack | 3 | 0 |
| draws asked to be kept (`WINMAC_METAL_KEEP`) | none: a diagnostic | | nothing | 4 | 0 |
| a geometry program whose sizes the stages cannot be told | none seen | | belongs to rectangles | 2, with shader work | 0 |

Nearly everything kept is ray tracing or a stand-in for it and waits; with RAYS=1 the list
changes, which was not read.

## To profile at the end

For the profile, cuts of compute runs that are correct and may cost (not measured): a run
ends at every dispatch with gathered barriers (780,082 in seams84, 3.0 dispatches a list
where 6.6 before; later the game's barriers could be told inside our own list), and at
every dispatch from a record (only the first of a run may read one). For
`dispatch_indirect_b` the three counts stand in memory the CPU wrote before the call: read
at the call they could be recorded as given counts, with no cut and no copy by the host,
once a check of ours shows them unchanged when the list is closed.

Speed is left until the layer is complete; then one profile of the whole decides. Known so far
(day street, 80 s, frame time mean and spread; all runs warm and back to back, which is why even
the run without any layer shows 53.6 ms against 44 to 46 ms on a rested Mac: compare only inside
this list):

| Set-up | Frame | GPU |
|---|---|---|
| No layer | 53.6 ±5.9 ms | 41.9 ms |
| Layer loaded, no seam installed | 52.7 ±6.1 ms | 41.6 ms |
| All 242 seams installed, counting, passing through | 67.4 ±5.3 ms | 43.4 ms |

1. **The seams' cost.** A gate at every sga function that counts its calls costs about 14 ms a
   frame; the layer's presence costs nothing that can be measured. Since then only the seams the
   layer has code for are installed and no gate counts. What that set-up costs has not been measured (the run was
   stopped); it works correctly (run cost-present: 6 seams, every point equal).
2. **The GPU gap with the layer's recording.** With the layer recording the dispatches the GPU
   side takes 48.5 ±0.9 ms against 44.7 ±1.4 ms with the host's own records (run seams20, A/B
   switch `WINMAC_SGA_RECORDS` inside one run; that path and its switch are removed). Not found then. Suspects: bindings the host
   skips when unchanged and our lists set again, the host forgetting its encoder state after each
   of our lists, barriers, lost merging of neighbouring dispatches.
3. **Two programs left to the host.** WinMac's bridge replaces two shadow-blur programs by faster
   code of its own when its own dispatch record arrives; our lists bypassed that (run seams19:
   GPU 50.5 against 44.1 ms). For now the host keeps those two for itself by recognising them.
   The layer should choose the replacement itself through a clean interface.

4. **Compute passes** (run seams32, not measured for time): the owner's callback runs at every
   dispatch of ours while its change stays noted; argument bytes are staged twice for a dispatch
   that names a depth texture, and such a dispatch ends its run; every bank's table is compared
   record by record at every dispatch; a full barrier stands at both ends of every list and
   before every dispatch in it; all bound state is read whole at every dispatch.

A comparison point that has compared equal 20,000 times is sampled afterwards, one call in 64.

## What is missing

Passes still left to the game where nothing is wrong, and what each waits for (24 Dec; the
places and reasons of a run are the last table of `docs/graphics-layer/pass-table.md`):

- **The GPU move and the order with draws (read 24 Dec).** `CS_UavMemMove` is not a
  move of geometry: in the kept frames of 23 Dec (`local/live-game/frames-drive1`, 18 of 61 frames,
  140 dispatches) every one is issued inside the water pass, by the water simulation
  (its step of 1/30 s), on the list of the water draws. Its order with the draws is the
  order of the calls on one list: no fence and no second queue. The layer keeps that
  order, since a dispatch of ours ends the pass in front of it and both go into the list
  in the order of the calls. The defragmentation programs follow the marker of the
  particle effects. So neither explains the noise at +0x5215856; what rewrites that
  memory is still open, and waits for the records.

1. The rest of the compute path (views, table fill, copies).
2. Render: indexed and indirect draws by the layer, then targets, passes and fixed state; ray
   tracing; resources, copies, present.
3. Argument types of the methods in `sga/interface.rs`.
