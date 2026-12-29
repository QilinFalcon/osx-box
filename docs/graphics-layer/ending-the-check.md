# Ending the check (a page before code, 24 Dec 2026)

Read on main at `c155f21e`, with the rows of run seams174 (`occlusion_counts=answer`, day).
Reading only: nothing here was run, and no file was changed for it. Where a line is a
judgement of mine and not a thing read, it says so.

## a. Can the layer run today with every pass taken from its first and no check?

**No switch does it today.** Three things stand in the way, all in `live/watching_draw.rs`
(`route_draw`):

1. `render_pass` without `render_pass_shadow` is an error at the start ("passes of the layer
   need their shadow"), and the shadow needs `render_passes` (the passes followed).
2. The taking is given one answer only, `proved_passes::OF_THE_CHECKS`. With the shadow on
   and `render_pass_compare` off no group is ever proved (a group is proved by 500 passes
   compared equal), so nothing would be taken.
3. (Gone, 24 Dec.) Which of a pair of indirect draw functions draws vertices and which
   indices was learnt from the host's first draw. It is read from the function itself now
   (`render/record_signatures.rs`), in every mode.

**The smallest thing missing** (my judgement, about 40 lines, none written):
- a second answer to `MayBeOurs` that says yes to every question, in a file of the layer
  (the README already says "at step f the answer is yes"). The compute side has this shape
  already: at `answer` every dispatch is the layer's, "their gate and their sample are gone"
  (`live/shadowing_dispatches.rs`);
- `render_pass=answer` named without `render_pass_shadow` takes that answer where it is an
  error now. No new switch: leaving the shadow's switch out is the run without the check;
- `learn_record_kind` moved out of the compared part, so that `draw_*=pass` keeps it.
  It ends when the layer tells the two functions of a pair apart itself.

The switch file of such a run: every `draw_*` and `dispatch*` seam at `pass` or
`answer` in place of `compare`; `render_pass=answer`, `render_pass_pipelines_by_key=answer`
and the `..._made_by_the_layer` switches as now; no `render_pass_shadow`,
`render_pass_compare`, `passes_by_description`, `copy_compare`, `texture_create`,
`texture_release`, `streamed_textures_alive`. Two stay at `compare` by the README's own
word: `pipeline_by_key` (the layer's lookups go only while its key is held against the
game's) and `table_fill`. `render_passes` and the target and other-work seams stay too, see
below.

**What a place needs to be taken by rule alone: nothing, and no place either.** The recorder
(`live/render_pass.rs`) knows no place. It decides at the first draw of a pass: targets
read, a pipeline the host gives for a list, the first draw expressible. A pass that fails
there is the game's whole, counted by reason. So no list of places is needed, in code or
learnt.

**What of the 30 passes is a real question, and what a habit.**

| What the 30 equal passes of a place say | Real or habit |
|---|---|
| a later draw of the pass will not be refused (the pass is not cut) | **real.** Without the gate a refused later draw cuts the pass: ours first, the rest the game's, the targets kept. That is the one mixed pass GOAL forbids, and the recorder counts it as a failure. seams174: 150 shadowed passes "the layer would cut" of 57,407 seen, 149 of them in one group (OneColour / FromBuffers / InTheCall). What is real is the missing code for those draws, not the proof: each cut names a draw the layer cannot express |
| the picture of the place equals the host's although the group is proved | **was real once, not since** as far as the README tells: the one place wrong in 1 pass of 4 (seams72) had its cause in the check. seams174: 114 places, none closed; 16,987 passes compared, 2 different, none judged a difference of the layer's. I did not go through the runs between |
| a pass with a stage that writes may be taken (it cannot be drawn twice, so no picture) | **real, but not answered by pictures at all**: by description, field by field against the host. It asks whether the order and the barriers hold, and that stays a question until those passes run alone |
| the numbers 30, 500, one in 2 down to one in 64 | **habit**: they size the doubt of a check that has not found a fault of the layer's in the rows I read |

So the run is possible with about 40 lines, and what it risks is known and counted: cuts
(about 3 in 1,000 passes by seams174) and passes with writing stages at places whose
description is not finished.

**One thing that looks like a check and is not.** The layer's note of a pass left to the
game (`PassOfTheGame`) is ended by `other_work_for`, which is called from the seams in
`live/watching_passes.rs`, `watching_clears.rs` and `watching_dispatch.rs`. Those files
count as checks, but these calls are the layer's own pass boundary. Without them a pass of
the game ends only at a draw whose flush sets the targets, so less would be taken, nothing
wrong drawn. They want a file of their own before the rest of those files goes.

**As built (24 Dec, after this page):** the three things above, and choice A for the mixed
pass: the first cut at a place by a refused draw leaves the later passes of that place to the
host whole. README, "The run without the check". The calls of `other_work_for` are in
`live/other_work.rs`.

## b. What each part of the checks still protects

10,394 lines at `c155f21e` (`node count-lines.js`; it was 10,378 a few commits earlier).
"Now" means: its question is answered in the runs and nothing later asks it again.

| Check | Lines | Protects | Goes |
|---|---|---|---|
| `checking/argument_bytes_compare.rs` | 43 | step B's bytes against the host's | now (the lead is deleting it) |
| `live/watching_fixed_state.rs` | 356 | raster and depth-stencil state against the host's; 1,196,593 equal, 0 different; the layer's lists set it themselves since seams82 | now |
| `metal4/*copy_compare*`, `checking/copy_compare.rs`, `live/comparing_copies.rs` | 1,072 | copies made by the layer, texel by texel; 1,507 equal, 0 different, 5 kinds trusted | now (my piece; on your word) |
| `live/watching_copies.rs`, `watching_clears.rs` (the comparing half) | about 600 of 839 | the game's copies and clears against what the host received; both are made by the layer now with the counts agreeing (53,676 clears, 8,789 copies) | now, after the notices and `other_work_for` are split off; the rest is the layer's |
| `live/watching_draw.rs` (the compared part) | about 400 of 575 | pipeline and call of a draw, bound arguments, argument fields against the host | the argument rows with step B (now); pipeline and call at the end. The file also routes the taking and learns the record kinds: that part is the layer's |
| `checking/pass_compare.rs`, `metal4/*pass_compare*`, `live/shadowing_passes.rs`, `live/proved_passes.rs`, `checking/done_again.rs` | 4,089 | the pictures of a pass against the host's, and the gate made of them | **with step E**: its entries are proved "by pictures by the gate" (`docs/graphics-layer/argument-tables.md`, section 5) |
| `live/comparing_target_textures.rs`, `comparing_target_views.rs`, `comparing_textures_the_host_makes.rs` | 464 | textures and views of targets as the layer would make them; views 72,076 equal, 0 different; usage differs for 5,708 textures of one format (named, not closed) | with step E, since they ride on shadowed passes; the third when every kept texture is of the layer's making |
| `live/watching_views.rs`, `watching_resources.rs` | 698 | the views the game binds and sga's resources against the host's at the same slot | with step E: these are the entries E writes |
| `checking/described_pass.rs`, `live/describing_passes.rs` | 449 | passes with writing stages, field by field | at the end; a field earlier when its state is ours and compared once |
| `live/watching_passes.rs` | 757 | targets, views, states and ends of passes against the host's; also carries the places and the calls above | the comparing part with step E; the boundary calls are the layer's |
| `live/shadowing_dispatches.rs`, `watching_dispatch.rs` | 519 | dispatches with counts in a record, at `compare` | at the end, or when the question of RAYS=1 is settled |
| `live/watching_pipeline_key.rs` | 165 | the layer's key of a pipeline against the game's | at the end (when the layer makes its pipelines) |
| `live/watching_table_fill.rs` | 89 | what a table holds against the game's fill | at the end (when no pass is the game's) |
| `live/host_checks.rs`, `checking/comparison.rs`, `checking/mod.rs` | 279 | the door to the host's answers, and the tally | with the last check that uses them |

By my sum: about 2,500 lines now, about 6,000 with step E, about 1,900 at the end. The
"about" rows are files that mix a check with the layer; I did not count them line by line.

Not in the count, though a check by its own head: `live/streamed_levels_against_the_host.rs`
(872 lines in the file) is counted as code by `count-lines.js`.

**WinMac's side** (read by function names, not counted line by line):

| On the host | Serves | Goes |
|---|---|---|
| `seams_observation.rs` (208 lines): the dispatches and draws that arrived, with their arguments | `watching_draw`, `watching_dispatch` | with those: the argument part now, the rest at the end |
| `seams_resources.rs` (90 lines), `resource_of`, `view_at`, `end_resource_calls_of_this_thread` | `watching_resources`, `watching_views`, `watching_copies` | with step E |
| `compare_pass`, `compare_keep`, the bridge's pass comparison, `test-seams-compare.m` (829 lines) | the pictures | with step E |
| `compare_copy`, `keep_target_of_a_copy`, `test-seams-copy.m` | my copy comparison | now |
| `fixed_state_described`, `colour_target_described`, `texture_of_target` for the checks, `reads_the_target` | description and the target compares | fixed state now; the others with step E |
| `take_work_of_the_host`, `take_last_dispatch_of_the_host`, the counts of D3D12 list functions entered | what the host did between draws | at the end |
| the notices of queries (0082, 0088, 0089) | not a check: the layer's counts | when begin, end and resolve are seams of the layer |

## c. What a run without checks would show that no run has

Every run so far pays for the check beside the layer, so no number of ours is the layer's.
What is doubled or added today, by the rows of seams174:

- **Every draw is described**: 1,196,593 draws had their arguments and fixed state read a
  second time and held against the host, on the thread that records the frame.
- **Passes recorded twice**: 57,407 passes were shadowed (recorded by the layer and thrown
  away, or kept for a comparison) beside the game's own.
- **Passes drawn three times**: 16,987 compared passes ran ours before, the host's, and
  ours after, with a copy of their targets kept each time. The check holds scratch memory
  for it ("not kept: over the cap of scratch bytes" 935, "too many in flight" 645).
- **Passes left to the game for the proof alone**: of 67,538 passes left, 30,652 for a
  group not proved, 14,981 as the sample, 14,766 for a place without an equal pass yet.
  In the last window 638 of 1,000 passes and 947 of 1,000 draws were ours; without the
  gate the passes left are those the layer cannot express.
- **Queries**: about 4 in 10 not carried, all by the sample (the finding of today).

So the run would show, for the first time:
1. the frame time with one recording of each pass and no comparison on the GPU;
2. the memory without the check's copies of targets and its kept lists;
3. the true share of passes and draws that are ours, and with it the list of what the
   layer cannot express, as cuts and refused first draws by reason;
4. occlusion counts answered for nearly every query, which is what the night pictures need.

**What it would still not be**, so that the picture stays fair: the host still stages the
argument bytes beside the layer's until step B's host half goes, keeps depth textures in
two forms, bounds the records, and draws every pass the layer leaves. And `pipeline_by_key`
and `table_fill` stay at `compare`. The number is the layer with the host under it, not the
layer alone. Compare it inside one run or after a rest, as the benchmark rule says.

## d. After seams181: what still watched, and what is left of the drawing

seams181 ran `draw_*=pass` and `render_pass=answer` without the shadow. Read from
`switches-179.txt`, the code and `local/recordings/seams181-no-checks.final.seams`. Nothing here was
run by me.

### d1. The seams that stood at `compare`

The rule the code half-follows today and should follow everywhere: **a seam at `pass` enters
our code, carries the points named with it, and compares nothing; `compare` is named only
where a check is wanted.** The draw seams do this since 24 Dec. The others below do not, so
their `compare` could not be taken away without losing something that answers.

| Seam in the list | Needed by something that answers | What it did beyond that in seams181 | Word for a run without checks | Mend |
|---|---|---|---|---|
| `dispatch`, `dispatch_indirect_a`, `dispatch_indirect_b` and their `async_` forms (6) | their `_pass` points: the dispatch lists of the layer | nothing: with `_pass=answer` no call is shadowed. The seam's own word does nothing at all but drop the point at `pass` | `=pass` | M1: the point is carried at `pass`; the seam's unused mode goes out of `watching_dispatch.rs` |
| `async_dispatch_indirect_a_pass=compare` | (it is the taking itself, held at the check) | shadowed and compared every call: 253,438 equal, 0 differ | `=answer`; your decision, it is a takeover and no check of mine | none |
| `async_dispatch_indirect_b_pass=compare` | as above | 1,178 calls, all "kept by the host": never judged, so `compare` proves nothing | `=answer` (the kept ones stay the host's by the rule that keeps them) | none |
| `table_fill`, `async_table_fill` | nothing. The layer fills its tables through the game's function directly (`games_context`), not through the seam | compared 1 fill in some: 136,192 + 27,479 equal | out of the list | none |
| `targets_set_*` (3), `targets_begin_a..k` (11) | the place of a pass: `every_pass` (one cut a place) | themselves nothing: they note where the function returns to and call the game's. But routing any of them sets the following of passes up, and that ran the comparisons of the next row | `=pass` | with M4 |
| `render_passes=compare` (a point of the draw seams) | `render_pass` ("passes of the layer need the passes followed") | at each of the 59,934 draws left to the game: six comparisons against the host's list (`pass_targets_bit`, `pass_targets` 13,453 equal, `pass_target_views`, `pass_target_states`, `pass_targets_between_setters`, `pass_ends`), the rows `pass_starts` and `pass_place`, and the host keeps its work per list for them (`keep_work_of_the_host`) | `render_passes=pass`: followed, not compared | M4: the point takes `pass`; at `pass` nothing is read at a draw of the game's and the host is not asked to keep its work |
| `clear=compare` | `clear_made_by_the_layer` | nothing while the clears are the layer's (`clears: equal 0`); the sampled compare against the host would run again after a disagreement | `=pass` | M2: the point is carried at `pass` (today `pass` returns before it) |
| `copy_body=compare` | `copy_made_by_the_layer`, `byte_copy_made_by_the_layer`, `row_copy_made_by_the_layer` | counted every copy by form (`copy_forms`), and compared 1 in some against what the host received: `copies` 2,856 equal, `buffer_parts_in_copies` | `=pass` | M3: the points are carried at `pass`; counting and comparing are `compare`'s |
| `copy`, `list_close`, `list_finish` | the layer's own pass boundary (`other_work.rs`) | nothing; the word is not read | `=pass` | none |
| `pipeline_by_key=compare` | `render_pass_pipelines_by_key`: the layer's lookups go through the game's function the seam keeps | compared the layer's key with the game's (20,068 equal, 0 differ), **and held the layer's lookups back until 20,000 were equal**. That gate is the check's, and it cost 3,158 passes (d2) | `=pass` | M5: at `pass` no proof is asked; the layer looks up from the first pass |
| `texture_create=compare` | `target_textures_of_the_layer` (told of each texture made) | fed the census `texture_lives` | `=pass` | M6: at `pass` the layer's textures are told and the census is not |
| `texture_release=compare` | `target_textures_of_the_layer`, the streamed textures (told of each give-back) | fed `texture_lives`; the word is not read | `=pass` | M6: at `pass` no census is kept |
| `streamed_textures_alive=compare` | nothing: a census read at each report (29 looks) | the census | out of the list | none |
| `passes_that_store=compare` | nothing without the shadow: only the check and its gate read it | nothing | out of the list | none |

Not in the table because they answer: the barriers, `render_pass`, the `*_made_by_the_layer`
points, `records_after_writes`, `target_textures_of_the_layer`, `present`,
`commit_buffers_of_the_layer`, `occlusion_counts`, `upscale_made_by_the_layer`.

What stays on in our code at a draw left to the game when everything above is `pass`: the
record kind is learnt until known (the layer's own knowledge), and the calls into
`describing_passes` and `watching_fixed_state`, which do nothing without their switch.

`pass_place` named the places in d2 and is gone with `render_passes=pass`. In its place
the layer says where it leaves passes: rows "at +0x…: left to the game: …" of
`render_passes_of_the_layer`, one for each place and reason, counted only for a pass left
(`every_pass.rs`). M1 to M6 and these rows are built (24 Dec).

### d2. The passes left to the host, by what one piece of code would win

13,475 passes left = 5,247 + 3,158 + 3,025 + 1,019 + 1,018 + 7 (pipeline of the first draw
not ready: the game draws nothing either). `pass_place` saw only draws of the game's in this
run, so its rows are exactly the passes left: 13,476 passes (the cut one too), 59,934 draws,
39 places. The report gives reasons in total and places in total, not reasons per place;
where a number of passes fits one place alone it is said as known, the rest is said as read.

| What one piece wins | Passes | Places, draws | What is missing |
|---|---|---|---|
| **1. Pipeline by a key** | 3,158 (and most of the 46,454 draws that go on) | all at the start of the run: the scene's own passes of the first 7 or 8 frames (+0x5215856: 96 passes, 27,064 draws, six colours; +0x36a176 5,954 draws; +0x111c69d 3,923; +0x111c72d, +0x25d0db2, +0x25d00e2, +0x25d1841, +0x25d3134, +0x1258e19, +0x25d036e and others, 7 or 8 passes each) and the passes before the scene | nothing of the layer's. The layer may look up only after 20,000 lookups of the game's compared equal, and with the draws ours the game looks up rarely: 24,437 times in the whole run, so the proof took 3,158 passes of the game's to come. M5 ends it. Once proved, the layer made 1,111,251 lookups |
| **2. A pass without a target** | 3,025, exact: +0x16ca5b9 1,019 passes with 2,636 draws, +0x28f73f7 1,019 with 1,019, +0x200bfc4 987 with 987 | no colour, no depth; `targets: NoTarget` from `RenderRun::begin` | a pass without attachments: `MTL4RenderPassDescriptor` has `renderTargetWidth`, `renderTargetHeight` and `defaultRasterSampleCount` for it (read in the SDK header). The list's targets command needs a form "none, this size", the size from the viewport the draw has bound, and the taking a rule for a pass whose stages write and nothing else. What the three pipelines write was not read. The only piece here that is plain drawing work and waits for nothing |
| 3. The first draw refused | 5,247 | the places that come once or twice a frame: +0x125db4 (1,988), +0x2054e12, +0x28e9392, +0x28f6eb2 (1,019 each), +0x124892 (969), +0x32bc9cb (426), +0x202e4f3 (223), +0x32bce9d (213), +0x13a661 (173), +0x13b3747 (166), +0x328c6c2 (3): all of them refused `Rectangles(PipelineReadsVertexBuffers, Vertices)` under the check in seams174 | waits for the shader work. Not known: +0x4fd1d68, 969 passes of one draw into one colour with depth, the same count as +0x124892 and in no refusal row of seams174; the report of this run cannot say its reason |
| 4. A place cut before | 1,018 and the 1 cut | +0x51791b4, 1,151 draws: draws of ours, then one `Rectangles(PipelineReadsVertexBuffers, Vertices)` | waits for the shader work; the cut rule goes with it |
| 5. No pipeline for a list | 1,019, exact | +0x1184b08, one draw a frame into one colour | the host draws its sky estimate with it (README, "Row 3"): a stand-in for rays, waits for rays |
| 6. Draws going on | 46,454 | follow their passes: about 40,700 in row 1, 3,592 beside the first draws at +0x124892, 1,617 at +0x16ca5b9, 376 at +0x13a661, 132 at +0x51791b4 | nothing of their own |

So after M5 the drawing that is left and waits for nobody is row 2, and one place to be read
(+0x4fd1d68). Rows 3 and 4 are one piece of shader work, row 5 is rays.

### d2a. seams185: two more places cut, by a pipeline the host had not made

+0x25d00e2 and +0x25d0db2 were cut by `NotSupplied(Pipeline, NoPipeline)` and stayed the
host's for the run. Read: the game had set its pipeline and our key had found it; the host
had not made its Metal pipeline for the object yet (it makes them beside the frame), and its
own draw draws nothing then. Built: such a draw of a pass of ours is left out and the pass
goes on; and only a refusal that belongs to the kind of draw teaches a place, the others are
told with their place and teach nothing (README, "The run without the check").

### d3. Why three times the compute encoders

Every dispatch of ours that reads its counts from a record is a list of its own with its own
`K_SEAMS_RECORD`, and the host ends the compute encoder behind each bounded batch
(`M4_END_CE4` there, `mtl4-cmd-submit.h`), where its own path bounds a whole run of such
dispatches in one batch or reads the record in place and keeps the encoder: 909,013 lists
were cut for "the next dispatch reads a record" in seams181. The list itself opens no
encoder (it is encoded into the stream's). No change made; it stands in "To profile at the
end" as the cut at every dispatch from a record.

**What the game asks there: nothing.** The layer sends the barriers the game has gathered
first (`compute_pass::record` calls `send_the_gathered_barriers` before anything else), and
that ends the run under its own reason ("the game's gathered barriers go in front of the
next dispatch", 451,145). A cut counted as "the next dispatch reads a record" is therefore
one where the game had gathered no barrier: 909,013 cuts where the game cut nothing. The
order of work is right (every list stands behind the one before); the cut is the shape of
the border: the GPU is not given the game's record but a copy with bounded counts, the host
makes that copy in front of a list, so only the first dispatch of a list may read one
(`pass/compute_run.rs`, `RecordAfterADispatch`), and the host then ends its encoder behind
each copy. The game's own list has all these dispatches in one run. So it is ours to mend
and not a matter of speed alone: the bound belongs inside the list, as a step in front of
the dispatch that reads it (the render lists have such steps, `metal4_pass_steps.m`), and
the run goes on. What has to be shown first, by a bounded GPU test: that a dispatch reads
counts a step of the same encoder wrote behind a barrier. The host's comment says it ends
the encoder so that the reader of the counts sees them; whether Metal 4 needs that is not
known to me.

### d4. Counts written by a step of the same encoder: what Metal promises, and the test

Read in the SDK's headers (`MTL4ComputeCommandEncoder.h`, `MTL4CommandEncoder.h`,
`MTLCommandEncoder.h`) and Apple's page of `dispatchThreadgroups(indirectBuffer:
threadsPerThreadgroup:)`, which says the same as the header and no more:

- The indirect dispatch exists for this: "This enables you to calculate this value in the GPU
  timeline from a shader function, enabling GPU-driven workflows."
- "a compute dispatch command from a compute command encoder relates to stage
  `MTLStageDispatch`", and `MTLStageDispatch` "represents all compute dispatches in a compute
  pass". A compute encoder has three stages (dispatch, blit, acceleration structure); a
  dispatch has no other stage its reading of the counts could belong to.
- `barrierAfterEncoderStages:beforeEncoderStages:visibilityOptions:` "guarantees that any
  subsequent work you encode in the current command encoder, corresponding to
  `beforeEncoderStages`, doesn't begin until all prior commands in this command encoder,
  corresponding to `afterEncoderStages`, completes", and `MTL4VisibilityOptionDevice`
  "flushes caches to the GPU (device) memory coherence point".

**What is not written anywhere I read:** a sentence that the reading of the indirect
arguments is part of the dispatch's stage, or when Metal reads them. It follows only if the
read is part of the command, which the first quote implies and does not state. So the
headers do not promise it in words. By the rule you set, a test on this GPU is then not
enough to call it promised; it shows that this driver does it. The host's own path does not
rely on it (it ends the encoder behind each bounded copy), and its comment gives that as
the reason without a source.

**What the step rests on, then** (the coordinator's decision, 24 Dec): two witnesses, neither
a promise of Apple's in words.
1. KosmicKrisp, Mesa's Vulkan driver on Metal 4 (conformant to Vulkan 1.4 on Apple
   silicon), read in its public source on 24 Dec, facts only: in
   `src/kosmickrisp/vulkan/kk_cmd_dispatch.c`, `kk_predicate_compute` runs a compute program
   of one thread that writes the three counts of an indirect dispatch, then, under the
   comment "Make indirect count visible", encodes one barrier in the same compute encoder,
   and the caller encodes the indirect dispatch into that encoder right behind it. The
   barrier is the intra-encoder one (`barrierAfterEncoderStages:beforeEncoderStages:
   visibilityOptions:` in its bridge), after stage dispatch, before stage dispatch, with
   visibility "resource alias" alone (no device bit). Both indirect dispatch paths of the
   file use it.
2. Our case below on this GPU, once it has passed.

Ours is no weaker: after dispatch, before dispatch, visibility device and resource alias
together (`Visibility::DeviceAndResourceAlias`).

**The test** (built, compiled, not run by me): the case
`indirect_dispatches_in_a_row_each_read_the_counts_a_step_of_the_same_encoder_wrote_last`
in `metal4/tests/gpu_compute.rs`, run with the others of
`cargo test --offline --features gpu-tests --test gpu_compute` from `graphics-layer/metal`. One
list, so one compute encoder; three indirect dispatches that all read one record; a step
of one thread in front of each writes its counts (64 threadgroups, 0, 32), with a barrier
of the encoder (dispatch after dispatch, visibility device and resource alias) in front of each step and each
dispatch. The first fills one buffer, the second would fill another from the input, the
third fills it from the first buffer. Right is: the first buffer whole, the first half of
the second as the third dispatch makes it, its second half untouched. Any count read too
early or too late shows: the record starts as "no threadgroups", a second dispatch that ran
leaves its values in the second half, a third with the first counts fills the whole.
Bounded: the counts are the list's own constants (at most 64 threadgroups of 64 threads),
no loop in a program, the timeout and the memory cap of the other cases. The case that was
there before (`an_indirect_dispatch_reads_the_record_the_dispatch_before_it_wrote`) is the
same with one step and one dispatch, and has passed in your runs.

### d5. The bound as a step inside the run of dispatches (built 24 Dec, not run)

Decided by the coordinator on 24 Dec and built so; `gpu_compute` with the case of d4 ran
clean before it (rc 0, debug layer on).

**What is built.**
1. `seams-metal4`: the command `DispatchByABoundedRecord` of a list of dispatches. The
   native encoder runs, in the list's own encoder: a barrier (after dispatch, before
   dispatch, device and resource alias, the barrier of d4), the kernel
   `bounded_copy_of_a_dispatch_record` once (one thread), the same barrier, then the
   list's argument table and pipeline again and the dispatch by the copy. The bounds, the
   copy and one word a list stand in the list's upload bytes; what the GPU writes stands
   on 64-byte lines of its own. `SeamsHost` has the steps' object (one field). GPU case
   `dispatches_by_bounded_records_run_within_the_bounds_and_not_beyond_them` in
   `gpu_compute`: one record written anew in front of four of five dispatches: within the
   bound, no threadgroups, over the bound, within again, and once more unwritten past the
   budget. Compiled, not run by me.
2. `pass/compute_run.rs`: a dispatch from a record the layer has an address for
   (`CountsOfTheDispatch::InRecordCopiedByTheRun`) stands anywhere in a run. The barrier
   the run puts in front of every dispatch stays; the step's own two are extra. The
   game's gathered barriers are sent as before and still end the run.
3. The border, WinMac patch 0096 (ABI 71): the bridge gives the steps to the encoder of a
   list of dispatches, places the list's upload bytes as a pass list's, and says the new
   counts behind the list.

**a. Where the step reads: the layer's own addresses.** The place of the record comes
from the call (the buffer of sga and the offset, or the address in the game's own buffer
of records), its address from `commit_buffers_of_the_layer::addresses_for_lists`, as for
the mesh records. Where there is none the host's copy stays, with its cut, and
`compute_passes` counts both ways: "records of dispatches copied and bounded by a step of
the layer's own list", and "records left to the host's copy:" by four reasons (the host's
encoder was given no steps; the layer does not find the bytes of the record's buffer by
address, which is a part of a larger buffer or `records_after_writes` off; not whole
inside its buffer or not at a multiple of four bytes; in no memory the layer has an
address for). When the four stay 0 over a drive, the host's copy of a dispatch record,
`RecordAfterADispatch` and the reason "the next dispatch reads a record the host copies
in front of a list" are deleted.

**b. The budget: 2^27 threads a list.** It is the host's number, taken over because it
has run for months without a stall and without emptying a record. The host counts all
indirect work of a command buffer against it; ours counts the dispatches from records of
one list. It is in threads, since threads are what stalls the GPU and a threadgroup is 64
of them or 1,024; the step is told the threads of a threadgroup of its program. A record
that would take its list past it is copied as zeros and counted apart ("beyond the budget
of threads of their list", expected 0). The bound of one record stays: the three counts
multiplied at most 2^20, counted as "records over the bound" for dispatches too. Whoever
records refuses a program whose 2^20 threadgroups would be more threads than 32 bits say
(none: 1,024 threads a threadgroup is 2^30).

**Why nothing unbounded reaches the GPU.** A dispatch of a run reads either counts the
layer wrote itself or the copy of a step; a step's copy is zeros unless the record passed
both bounds; the copy lies in the list's own upload bytes, which the host places afresh
(zeros) at every encoding and which nothing but that step writes; and a list with such a
dispatch is refused whole by an encoder that has no steps.

**c. What the game asks: two words by max.** "The most threads one record of a dispatch
asked for" and "the most threads the dispatches from records of one list ran". They are of
the check of the two numbers and nothing else. What ends them: drives of the whole road
with both far below the bounds, and the numbers then settled in "Still written down";
with them go their two bindings of the kernel and the bridge's two lines (README, table
"Checks added for the gate and for description").

**Not in a run yet.** How many of the 1,010,664 dispatches from records the layer has an
address for, the two maxima, and what the 909,013 cuts cost: the next drive of the same
road says all three.

### d6. The pass without a target: what the game does at the three places, and the Metal 4 form

Read in the game's code at the three places (the user's own copy, facts only) and in
Apple's headers. Nothing of it has run. Both halves are built: the metal4 half (list form,
native descriptor, GPU case; compiled, the case not run by me) and the layer's (the pass is
ours where no check is asked; tests without a GPU).

**What the game does.** Each place is the return from the call that sets the targets, and
at each the game sets none on purpose and then gives the rasteriser an area by a viewport:

| Place | Whose code | Targets | Viewport set right behind it |
|---|---|---|---|
| +0x16ca5b9 (1,019 passes, 2,636 draws) | effect `deferred_tiled` (`docs/graphics-interface/passes.md` lists 1416c8260 among its functions) | two calls: colour targets, count 0; depth target, none | origin 0, 0; width and height two whole numbers read from an object of the pass; depth range a constant pair |
| +0x28f73f7 (1,019, one draw each) | effect `lens_flares` (its global at 147b94548 is read right behind the call) | one call of another function: count 0, an empty list, no depth | origin 0, 0; width and height the size of a texture the effect holds, at the level its view names, at least 1; both depth numbers 0 |
| +0x200bfc4 (987, one draw each) | not named in `docs/graphics-interface/passes.md`; globals 14849ad00 and 14849ad08 | the same two calls as the first place | origin 0, 0; the size of the texture at 14849ad00 at its view's level, at least 1; depth range a constant pair. The object at 14849ad08 is bound next |

So these are not empty or forgotten passes: the game rasterises over the area of a texture
it holds and binds no target, so whatever the draws leave, their programs write themselves,
to a buffer or a texture bound as an argument. Which program writes what was not read;
the recorder is told it for every pipeline (`RenderPipeline::memory_use_of_the_fragment_stage`,
`memory_use_before_the_fragment_stage`) and a pass of ours already keeps it
(`stages_may_have_written`). The first two come once a frame each, the third a little less.
Not identified: the call both two-call places make between the targets and the viewport,
with three zeros and 0xff.

**The Metal 4 form.** A pass whose descriptor has no attachment. `MTL4RenderPass.h`:
`defaultRasterSampleCount`, "Sets the default raster sample count for the render pass when
it references no attachments"; `renderTargetWidth` and `renderTargetHeight`, "the width, in
pixels, to which Metal constrains the render target". The headers do not say in words that
width and height are the area of a pass without attachments; they speak of constraining
attachments. What it rests on: this host has run its own passes without targets so for
months (its `pass.renderTargetWidth`, `defaultRasterSampleCount`), and the GPU case below,
which counts the fragments.

- **The list.** A second first command, "a pass without targets": width, height, samples
  (`AreaWithoutTargets`; kind 37). Refused by the reader: a side of 0 or above 16,384 (the
  largest side of a texture a pass can draw to on an M4, `docs/graphics-layer/hardware.md`), samples other than
  1, 2, 4, 8; by the native side also samples the device has not. Everything inside the
  pass is as in any pass list.
- **The area.** The console has no area for such a pass but viewport and scissor. The game
  states the size with the viewport, at 0, 0 in all three places; a scissor can only make
  one draw smaller. Ours: the area ends at the far corner of the first draw's viewport,
  rounded up to a whole pixel (`pass::render_run::area_without_targets`), which is the
  host's rule too. The scissor stays each draw's own, kept inside the area as inside
  targets. The viewport is always known at that moment: the layer reads the bound state
  before it begins a pass, so there is no fall back to the scissor (the host has one). A
  first viewport that names no area (not finite, no pixel, a side above 16,384) leaves the
  pass to the game, counted in its own row, expected 0; the host clamps there instead. A
  later draw whose viewport ends beyond the area is refused
  (`DrawRefused::ViewportBeyondTheAreaWithoutTargets`): the pass is cut there, and the run
  without a check says the cut by its place and this reason, expected 0. Behind barriers
  the game gathered between two draws the pass goes on in a list of its own with the same
  area.
- **The samples: the pipeline's.** The game names no sample count for a pass; it follows
  the targets, and here there are none. The pipeline is the host's, made with the count the
  game's own description of the pipeline names (1 where it names none); the host's own pass
  without an attachment says 1 and relies on the two being the same. So that list and
  pipeline cannot disagree, the host now says with the pipeline what count it made it with
  (`RenderPipeline::raster_sample_count`, WinMac patch 0101), and the area takes the
  number of the first draw's pipeline. A later draw of a pipeline made for another count is
  refused (`DrawRefused::SamplesNotThoseOfThePassWithoutTargets`), said as the cut above,
  expected 0. Only one sample is taken: a pass whose first pipeline was made for more is
  left to the game whole, with its row ("left to the game: a pass without a target whose
  pipeline has more than one sample a pixel", expected 0). The GPU case showed why
  (24 Dec, three forms of viewport and scissor alike): at one sample the fragment stage ran
  128 and 8 times for 128 and 8 pixels and counted 128 and 8 samples; at four it ran 512
  and 32 times, once for each sample, and each run saw nearly all samples of its pixel
  (1,984 and 128 counted, where 512 and 32 were meant). The area and the scissor held at
  four as at one. So a program that counts would count four times over; whether the
  console does the same is not known. The host's `render_pipeline` does not refuse a pass
  with no colour and no depth: with no view the formats asked are all none, which agree with a pipeline the game
  made for none, and it gives that pipeline.

**The check cannot judge it.** The check of passes compares the pictures of the targets
(`NotComparable::NoTarget`, "not comparable: no target"); there is none here, and it does
not know what a program writes. What shows that it is right:
1. the GPU case (`gpu_pass`, bounded): no attachment, an area of 16 by 8, one triangle over
   the whole area and beyond it, a fragment program that adds the count of its covered
   samples and that it ran to words of a buffer, at one sample a pixel; the first draw must
   count 128 and run 128 times, a second under a scissor of 4 by 2 must count 8 and run 8
   times, with the viewport twice the area (so the area is what cuts), with the viewport
   equal to the area, and under a scissor of the whole area. Run 24 Dec: right in all three;
2. in the game: what these three passes write is read by passes that are seen. Lights by
   tile feed the lit picture everywhere, the lens flares are on the screen, and both come
   every frame, so a pass that writes nothing or the wrong tiles is seen in the first
   picture of a drive. That is a judgement by eye, not a comparison;
3. the rows: "passes of ours without a target, over the area of their first viewport",
   and the 3,025 "the targets were refused" of the three places must be gone from the rows
   of passes left to the game.

**What the draws write, held against the host's run: not built, and not cheap.** Looked
for: one buffer or texture a place's programs write, whose bytes a row could count against
the host's run. Three things stand against it for all three places alike:
- nothing the layer is told names it. The host says of a pipeline only whether its
  programs load or store buffers or textures at all (`MemoryUseOfStages`), not through
  which argument; the argument, its resource and its byte count would have to come from
  the translation's list of what a program uses, a new answer of the host for every stage;
- no drive has said what these programs do. The shadow of a pass begins its recording when
  the targets are set and gives up there for a pass without one (312 of each place in
  seams193, "refused: targets: NoTarget"), so its rows "passes whose stages store alone",
  "with an atomic that counts" are empty for the three places. If one of them counts with
  atomics, the same pass run twice does not leave the same bytes, and a comparison needs
  the bytes put back in between;
- the comparison itself is the check of passes over again for memory instead of targets:
  keep the bytes, run the host's pass, copy, put back, run ours, copy, compare. That is a
  new stream command of the bridge and code that exists only for the check.
What is built instead, the same kind of check the dispatches had: the shadow records
these passes. It begins its recording at the first draw where no target is bound
(`Shadowing::run_without_targets` in `live/shadowing_passes.rs`, as a taken pass begins),
keeps nothing and compares no picture, and so holds every draw of such a pass against what
the game sent the host (the row "draws with a difference") and says per place what the
stages write. Where the first draw names no area or the host has no pipeline, the row
"shadowed passes whose targets were refused" says it with its reason. It goes with the
shadow.

**Where it is.** `seams-metal4`: list form, native descriptor, GPU case.
`pass/render_run/targets.rs`: `area_without_targets`, `reaches_beyond`,
`TargetsOfThePass::without_targets`. `pass/render_run.rs`: `begin_without_targets`.
`pass/render_run/draws.rs`: the two refusals. `live/render_pass.rs`: a pass that starts
with no target bound is begun over its area; two rows. `pass/host.rs`:
`RenderPipeline::raster_sample_count`. No bridge change (the bridge reads the size of a
pass only for its profile row); WinMac patch 0101 is Rust alone.

### d7. The game's gathered barriers inside our own list of dispatches (read and built 24 Dec; not run)

Read in the layer, in the recorder (`list/metal.rs`, `seams_pass.rs`,
`list/metal/seams_pass.rs`, `mtl4-cmd-submit.h`, `play-main-mac.sh`) and in the report of
seams193. Nothing was run for it.

**The finding: nothing has to be added to the list.** A run of dispatches of ours already
has, in front of every dispatch but its first, a barrier of its own encoder after
everything the run did before (`pass/compute_run.rs`, `wait`: after the stages of the
earlier commands, before dispatch, visibility of the device; "a dispatch waits for
everything before it"). Metal's barrier names stages, not buffers or textures, so within
one encoder that is the strongest barrier there is. Whatever the game gathers in front of a
dispatch, global or of textures or of buffers, from whatever stage to whatever stage, the
run says at least as much between that dispatch and the one before it without being told.
So the game's barrier does not need a `Command::Barrier` in place of the end: it needs
only that the run not end.

**Why the run ends today.** Not for Metal. The game's own function sends the gathered
barriers to the host's list (`compute_pass::send_the_gathered_barriers`), the host records
its barrier into its stream, and the layer puts its open run in first so that the host's
barrier stands behind it (511,924 of 670,037 lists inserted in seams193; 608,456 of
2,472,916 dispatches had barriers gathered). The lists were never separate encoders: a
list of ours is encoded into the stream's one compute encoder (`K_SEAMS_LIST`), and the
host's `K_BARRIER` between two of them is an encoder barrier in front of the next
dispatch (`M4_PREP_DISPATCH`). What an end costs is the list itself: the insert, two
barriers of the stream around it, the copy of words and upload bytes, the pipeline and
tables set again, the host's bindings forgotten behind it (`M4_RESET_C`). So the gain is
processor time on both sides, not fewer encoders and not GPU time; whether that is worth
it the speed drives say.

**The scopes, with counts in stages: no row tells them.** The report counts the game's
barriers by the type of their group only for render passes (seams193: 38,102 groups in
front of draws of ours, 50,884 barriers of textures, 14,336 of buffers, 0 global, 0 of a
type not known). For dispatches it counts only how many had any. The stages (the
synchronisation and access before and after of each record) are read by the host alone,
which turns them into a barrier of stages (`group_textures`, `record_scope`; the launcher
has `WINMAC_METAL_SCOPED_BARRIERS` and `WINMAC_METAL_BARRIER_FILTER` on, so groups whose
every record orders nothing are dropped). For the finding above the stages do not matter:
the run's own barrier is not scoped. If the numbers are wanted for their own sake, it is a
row of `compute_passes` by type as the render passes have, and by stages a reading of the
records the layer does not have today (`coexistence/d3d12_barriers.rs` has the fields);
that would be a row for description, deleted with the report.

**Never weaker than the game's.** By the above, inside the run. What the run cannot
express is not a kind of barrier but work that is not the run's: anything the host records
for the list (a copy, a clear, its own dispatch, a pass) still ends the run by the host's
notice, counted as today ("inserted: the host was about to record"). The reason "the
game's gathered barriers go in front of the next dispatch" would be gone with its row, and
"dispatches with gathered barriers" stays.

**Clears that wait on a texture the run reads.** The host keeps a clear back until a pass
on its target or other work comes; our insert runs every waiting clear in front of the
list (`flush_clears_before_dispatch`; `WINMAC_METAL_CLEARS_WAIT` is not set, so every one).
A clear cannot arrive in the middle of a run: one of the host's is the host recording (the
notice ends the run), one of the layer's is a list of its own ("a draw or a kept pass of
the layer is next"). So every clear waiting at the insert came before the run's first
dispatch, and runs in front of the whole run as it does now in front of its first list.
With `WINMAC_METAL_CLEARS_WAIT` on this would need another look (a barrier releases
clears); it is off.

**What the host's bookkeeping still has to hear, and the smallest form: nothing new.** The
game's function still runs at the same moment, for the game's own state (it empties the
block) and for the host: the textures that leave target use or start a new life
(`release_clears`), the end of a pass the host may have open, the flags of its own copies
of indirect counts and of its next render pass. The layer tells the host that no pass is
open for the list while the function runs and that one is open again behind it
(`no_pass_is_open_for`, `a_pass_is_open_for`), which is what a render pass of ours already
does for barriers in front of its first draw (`live/render_pass.rs`,
`behind_the_gathered_barriers`). No patch of the host, no stream command, no ABI word. It
ends with the host's list: when no work of a frame is the host's, the gathered barriers
are read by the layer and the game's function is not called.

**The order against what stands on the other side of the run.** The host's barrier lands
in its stream at the moment the game sends it, which is now in front of our list and not
between two of them. In front of the list it orders nothing that was not ordered: the
insert puts a barrier of all stages in front of every list of ours and one behind it, and
marks everything behind as waiting for the list (`run_poison`), because the host is not
told what a list reaches. So: work before the run is behind a barrier of all stages as
before; the dispatches of the run are ordered among themselves by the run's own barriers;
work behind the run waits for it as before. A barrier whose later side is a render pass or
a copy of the host's is kept by the barrier behind the list and the fence the host arms
when its compute encoder ends (`M4_END_CE4`). What moves is only that the first dispatches
of the run now also stand behind the host's barrier, which makes them wait for more, never
for less.

**Render passes: not this.** Metal 4 takes no barrier for the fragment stage inside a
pass; the bridge itself splits a pass there. A pass of ours with barriers between two
draws goes on in a list of its own (1,393 in seams193) and stays so.

**Proof.** Pictures by the gate over a drive, as for every change of the run. The GPU
case exists and has run: `gpu_compute`, `dispatches_run_in_the_recorded_order_with_their_own_arguments`
(a second dispatch reads what the first wrote, behind the run's own barrier of the same
encoder) with `a_swapped_order_is_noticed` beside it, and for counts
`indirect_dispatches_in_a_row_each_read_the_counts_a_step_of_the_same_encoder_wrote_last`.
What a drive must show beside the pictures: lists inserted down by about the 511,924, the
other reasons unchanged, no GPU error.

**Size.** In `live/compute_pass.rs`, `send_the_gathered_barriers` loses the insert of the
run and gains the two calls around the game's function; one reason of insert, its row and
its README line go. A render pass this thread holds is still inserted first, as for any
dispatch. No file of the host, none of `seams-metal4`.

**Built so (24 Dec, not run).** As above, with one thing more: every wait of a run
(`pass/compute_run.rs`, `wait`) now has the visibility for aliased memory beside the
device's, since the game's gathered barriers include ones for aliased memory and the run
is not told which. Before, the run's barrier was of the device alone, and so is the
host's own between two dispatches of its encoder (`M4_PREP_DISPATCH`: device or none); the
host gives the visibility for aliased memory only with a barrier of the queue when an
encoder opens (`M4_OPEN_CE4`, `seams_pass_opened`). So inside one compute encoder nothing
gave it until now, neither for the host's dispatches nor for ours, and the run now says
more than the host did there.
