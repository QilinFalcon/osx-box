# What a draw costs us, and where the geometry time goes (29 Dec 2026)

Read from code and recorded files only. Nothing was run on the GPU, no build, no game start. "Inference" marks what is
reasoned and not recorded. Paths are from the repository root.

## 1. The short answer

- **The "175k triangles" is not the frame's geometry.** The layer counts triangles only for draws whose counts stand in
  the call and that are not mesh draws (`graphics-layer/metal/src/counted.rs:157-173`). A mesh draw adds a draw and no
  triangle (`counted.rs:139-142`, `178-182`), a draw by a record likewise (`counted.rs:174-177`). In `frame-7` the
  188,602 triangles come from about 410 of 7,237 draws.
- **90 % of the draws are mesh draws of 128-thread threadgroups.** Each threadgroup is one piece of a model with up to
  128 corners and 128 triangles (`mesh<vertex_out_t,void,128,128,triangle>` in all 1,500 programs of
  `local/air/frame/mesh/checked`, every file named `-128x1x1`).
- **The only recorded counts of those threadgroups** (23 Dec, WinMac's interface, 736x416, not today's settings):
  18,700 to 26,200 threadgroups a frame, so 2.4 to 3.4 million shader lanes and as many triangles at most. Half of the
  draws by a record are empty (section 4).
- So the 3 ms and more left with one pixel a draw is most likely the mesh programs' own work on some 20,000 pieces
  (about 150 to 200 ns a piece, inference across two sessions), not a cost of 0.4 us "per draw" for 175k triangles.
- Our encoder path is lean: nothing set twice, no barrier or encoder split per draw (section 3).

## 2. One frame by kind of draw (`local/recordings/profiler/frame-7/frame.txt`, 28 Dec 23:11)

221 render passes, 150 with draws, 41 with steps. 7,237 draws, 2,779 pipelines set, 162,534 words, 1.52 MB carried.
`clears-1/frame.txt` (29 Dec): 7,820 draws, 7,047 mesh, 5,995 by a record.

| kind | draws | of all |
|---|---|---|
| mesh, counts read by the GPU | 5,285 to 5,359 | 73 % |
| mesh, counts in the call | 1,158 to 1,232 | 17 % |
| vertices or indices, counts read by the GPU | 272 to 346 | 4 % |
| vertices or indices, counts in the call | about 410 | 6 % |

The ranges are there because a pass says "mesh" and "by a record" apart, not their overlap.

| pass | passes | draws | mesh | by a record | words a draw | ms (stamps) |
|---|---|---|---|---|---|---|
| +0x5215856 scene | 15 | 3,674 | 3,478 | 3,411 | 22.0 | 4.76 |
| +0x111c69d sun shadows | 3 | 1,045 | 950 | 956 | 18.8 | 0.71 |
| +0x36a176 depth alone | 1 | 650 | 650 | 626 | 17.9 | 0.21 |
| +0x13a661 | 2 | 415 | 415 | 56 | 20.9 | 0.35 |
| +0x35dc036 | 1 | 180 | 180 | 180 | 35.3 | 0.62 |
| +0x25d00e2, +0x25d0db2, +0x25d1841 see-through | 3 | 507 | 488 | 42 | 20.0 | 0.43 |
| +0x111c72d | 1 | 162 | 161 | 161 | 19.2 | 0.21 |
| +0x4ade69 sample counts | 40 | 62 | 1 | 13 | 66.3 | 1.15 |

Inside the scene the largest splits: 1,206 draws (0.27 ms), 713 (0.95), 668 (0.68), 445 (0.65), 204 (0.41), 160 (0.33).
The split of 1,206 draws at 0.27 ms bounds what a draw can cost by itself: 0.22 us with its real work in it.

## 3. What one draw puts on the encoder

A command is one word and its operands (`graphics-layer/metal/src/words.rs:216-221`).

| kind | words | Metal calls a draw | before the pass |
|---|---|---|---|
| vertices, counts in the call | 6 | 1 draw | - |
| indices, counts in the call | 9 | 1 draw | - |
| mesh, counts in the call | 10 | 1 draw | - |
| vertices by a record | 5 + 3 | 1 draw by a buffer | 1 row of a step |
| indices by a record | 5 + 6 | 1 draw by a buffer | 1 row of a step |
| mesh by a record | 5 + 8 | 1 draw by a buffer | 1 row of a step |
| arguments of a stage, when its bytes differ | 4 each | 1 `setAddress:atIndex:` each | - |
| pipeline, when it differs | 2 | 1 | - |
| fixed state, when it differs | 9 | 6 | - |

- **Only what differs is recorded**: pipeline, fixed state, viewport, scissor, stencil reference, blend colour, depth
  bounds, vertex buffers (`graphics-layer/src/pass/render_run.rs:308-342`); the heaps and argument bytes of a stage
  only when the bytes differ from the last ones of that stage (`render_run.rs:343-378`).
- **Measured in the frame**: the scene split of 1,206 mesh draws by a record has 25,716 words; less 13 a draw and 2 a
  pipeline that leaves 2,445 argument settings, 2.03 a draw. So both stages (mesh, pixel) get new bytes with nearly
  every draw, as the game binds them. The depth pass: 1.04 a draw. 256 bytes carried a draw, of which the results of a
  step take 64 (`graphics-layer/metal/src/render_pass.rs:461`).
- **Native side**: an argument setting is `[table setAddress:atIndex:]` on the stage's one table
  (`graphics-layer/metal/native/metal4_render_commands.h:75-82`); the table is put on the encoder once a pass
  (`metal4_render_commands.h:25-31`). A mesh draw by a record is one `drawMeshThreadgroupsWithIndirectBuffer:`
  (`metal4_pass_encoder.m:502-509`). The six calls of a fixed state run only when the list holds the command
  (`metal4_pass_encoder.m:400-409`).
- **No barrier and no encoder split per draw.** One barrier when a pass opens (`metal4_work.m:225-227`), one more if
  the pass has steps (`metal4_pass_encoder.m:555-558`).
- **Steps are not one dispatch a draw.** All steps of a pass go into one compute encoder in front of it, one dispatch
  for each kernel, thread n takes step n (`metal4_pass_encoder.m:352-385`, `metal4_pass_steps.m:276-302`). 41 such
  encoders in the frame for 5,631 steps. The old row "5,019 dispatches of one thread each" in
  `docs/engine/performance.md` is no longer so.
- **Mesh pipelines have no object stage**: threads per object threadgroup 1, mesh threadgroup from the program
  (`graphics-layer/src/pipelines/render.rs:148-154`, `library_pipelines.m:107-120`). No payload. Only the rectangle
  emulation has an object stage (`render.rs:155-161`).

## 4. Empty draws and real counts (`local/engine-dumps/frames/*.txt`, 23 Dec, sizes read back after the GPU ran)

Two frames each (the files hold three present marks), halved here. Counted with the same rule as
`local/engine-dumps/frames/empty.js`.

| capture | mesh draws by a record | empty | their threadgroups | mesh draws in the call | their threadgroups | all threadgroups |
|---|---|---|---|---|---|---|
| street-rays-on | 4,364 | 2,296 (53 %) | 18,170 | 903 | 4,911 | 23,081 |
| night-walk | 3,580 | 1,838 (51 %) | 11,991 | 1,174 | 14,230 | 26,221 |
| night-stand | 2,602 | 1,226 (47 %) | 11,036 | 690 | 7,620 | 18,656 |

Sizes of the mesh draws by a record, street-rays-on, two frames: none 4,592; one 1,411; 2 to 4 1,299; 5 to 16 929;
17 to 64 417; 65 to 256 74; more 6. No mesh draw in the call is empty.

The layer cannot leave an empty one out: the count is known on the GPU only. What an empty mesh draw by a buffer costs
on this GPU is not recorded anywhere. Upper bound from section 2: under 0.22 us, so under 0.6 ms for some 2,800 of them.

## 5. The mesh programs (`shader-translator/crates/hayt-shader`)

- A program is the console's one stage: lane n gives corner n and triangle n (`src/native.rs:285-302`). All are
  written directly as AIR now (`xbox-host/src/shader_conversion/profile.rs:66`), with the bounds check on (`:69`).
- **Triangle count.** Until 7c468c93 (28 Dec 19:47) every program told Metal 128 triangles and each lane first wrote a
  triangle of three zeros (`src/emit/lower/mesh.rs:757-764`, `825-850`). Seen so in the three forms of
  `0028704cd98e74b4-128x1x1` under `local/air/frame/mesh` (files of 28 Dec 01:31, disassembled with
  `metal-objdump`): `air.set_primitive_count_mesh(..., i32 128)` as the first call. Since that commit a direct program
  with the console's allocation request tells the real count (`src/emit/lower.rs:1154`, `mesh.rs:811-817`). Still the
  old form: programs without such a request, and those the direct writer refuses, which go to Apple's converter
  (`src/emit/mod.rs:2044-2050`). How many: not counted. Whether the `parts-1` trial ran on a build with the commit: not
  established.
- **Reads.** The same program: 65 reads of device memory and 29 of the tables for the whole program, 50 length
  comparisons, each one comparison and a chosen address, no branch. Apple's converter form: 88 reads, 12 `umin`.
  Nothing a corner does is plainly wasteful there. `one_check.rs` and `reads.rs` were counted for compute programs
  only (`docs/todo.md`, "The shaders as a graph"); whether they act on mesh programs was not looked at.
- **Corner data is wider than on the console.** Since a47b3c0e every half between two stages is a whole float
  (`src/emit/air/lower/graphics.rs:504`). This program gives 16 + 16 + 16 + 12 + 12 bytes a corner; 128 corners are
  about 9 KB a threadgroup, so some 200 MB a frame at 23,000 threadgroups if all corners are written (inference; the
  filled share of a piece is not recorded).

## 6. Suspects, ranked

1. **The work is larger than counted** (high). 23,000 pieces of 128 lanes against 175k counted triangles; the one-pixel
   trial still runs every lane and writes every corner. Explains why the first split (cars, long skinned programs) is
   1.31 of 1.60 ms and why time follows programs, not the number of draws.
2. **What a mesh threadgroup costs beyond its arithmetic** (medium, inference): 128 corners of whole floats written
   out, and room for the most a program may give. Not measured apart.
3. **Empty draws by a record** (medium that it exists, low that it is large): about half, under 0.6 ms by the bound.
4. **Dummy triangles** (low now): only programs outside 7c468c93's reach.
5. **Per-draw encoding** (ruled out as GPU time): section 3.
6. **Steps** (ruled out): 41 small dispatches a frame.
7. **Pass structure** (ruled out for geometry): the scene's 15 passes load and store up to 8 targets each, and the
   trial's "no draws" column is all of that: 0.24 of 4.96 ms.
8. **Early rejection** (pixel side, known in `docs/todo-gpu.md`): not a geometry cost.

## 7. Tests to run later (each bounded)

1. **Count the pieces where `parts-1` was measured.** `GRAPHICS_LAYER_COUNT_MESH_THREADGROUPS=1`
   (`metal4_work.m:270-318`), `local/tools/profiler/pieces.sh` then `pieces.js`: threadgroups and empty draws for each
   pass and program, a few timed frames. Divide the one-pixel ms of each pass by its threadgroups. One run, no code.
   Then let the frame book and the overlay say mesh threadgroups beside triangles, from the same results.
2. **An empty mesh draw alone**, a GPU test beside `graphics-layer/metal/tests/gpu_*.rs`: one pass, one command
   buffer, 4,000 mesh draws by a buffer with counts of zero, against none, against 4,000 with one threadgroup of a
   128-lane program that gives no triangle. Three timings, a fixed count, a time limit. Over 0.1 us an empty draw
   makes Metal's indirect command buffers worth a design (Apple10, `docs/graphics-layer/hardware.md:38`); under it
   the matter is closed.
3. **A recorded scene pass, three forms of its programs**, in the captured-commit replay (`gpudebug --oneshot`,
   `docs/todo.md` "A frame of Metal's"): as it is; triangle count forced to 0; corners with the position only. Splits
   arithmetic, corner data and triangle handling. Programs to look at first: the mesh halves of the car pipelines
   listed in `docs/todo.md`, "Which draws are the cars" (8803479e, 7dee5e35, 71c65810, e4f5b281, 9418db4a, c68397b3).

## 8. Not determined

- Threadgroups a frame on today's settings and build; the filled share of a piece (corners and triangles of 128).
- What an empty draw by a buffer and a change of argument tables cost on the GPU.
- How many mesh programs still tell 128 triangles.
- Whether time stamps of the scene splits count work beside them (they do for overlapping passes).
