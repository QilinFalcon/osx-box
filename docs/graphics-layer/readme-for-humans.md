# How this works, in plain English

## What we are building

GTA VI for Xbox does not know how to draw on a Mac. We are building the part that does the drawing.

The game's engine is called RAGE. Inside it is a graphics layer called **sga**. Whenever the engine
wants something on screen, it asks sga: "use this texture", "draw this car", "show the frame".

On an Xbox, sga passes those requests to Microsoft's graphics system, D3D12. We step in at sga and
pass them to Apple's graphics system, Metal 4.

```
WinMac's way:  game -> sga -> D3D12 -> WinMac's copy of D3D12 -> Metal -> screen
Our way:       game -> sga -> our layer -> Metal 4 -> screen
```

Why at sga? Because the engine still says what it means there. By the time a request has become
D3D12, some of that is lost and has to be guessed.

## What happens in one frame

1. The game calls an sga function. We have put a detour there, so the call comes to us.
2. We read from the game's memory what it wants: which shader, textures, buffers and settings.
3. We translate that into Metal's terms.
4. We record it into a list of GPU work.
5. The game hands in its lists. We send them to the GPU in the right order.
6. When the GPU is done, we tell the game, and the picture goes to the window.

## Which part does what

| In the game engine | Our code |
|---|---|
| The sga functions themselves | `src/sga` lists them, `src/discovery` and `src/shape` find them in the game, `src/takeover` puts in the detours |
| Drawing: cars, people, buildings, UI | `src/render` reads the draw, `src/pass` turns a whole group of draws into one Metal list |
| Compute: GPU maths, for example lighting | `src/compute`, `src/pass` |
| What a shader reads: textures, buffers, numbers | `src/reading`, `src/pass` |
| Textures and buffers, and copying them | `src/resources` |
| Xbox formats and settings | `src/translation` turns them into Metal ones |
| Ray tracing | `src/rays` |
| The Xbox's queues, command lists, fences and frame timing | `src/platform` stands in for them, `src/submission` keeps the order right |
| Nothing, this is the Mac's side | `metal4` is the only part that talks to Metal |

`src/live` connects all of this inside the running game.

## The folders and files

Two folders hold the layer: `graphics-layer/src` understands the game, `graphics-layer/metal` talks to Metal.
Everything else around them is notes and tools.

### The project folder

```
binja/
├── docs/goal.md, docs/todo.md        the goal and rules, and what is left to do
├── SGA-*.md                what we learned about sga: its functions, passes, textures, rays
├── docs/engine/engine-map.md, docs/engine/render-pipeline.md, docs/engine/frame-graph.md, ...
│                           what we learned about the rest of the engine
├── seams/                  THE LAYER (everything below)
├── layer/                  our first experiments, kept because some tests still compare with them
├── run/                    scripts that start the game and measure it
├── work/, tools/           small scripts for reading the game's code
└── regenerate/             rebuilds our engine map from a copy of the game
```

### The layer

```
seams/
├── README.md               the detailed version of this page
├── docs/graphics-layer/conventions.md, BASE.md, docs/graphics-layer/host-left.md, ...
│                           rules for our code, notes on the design, what WinMac still does
├── sga.description         what sga's functions look like, so we can find them in the game
├── build-dll.sh            builds the layer into a file the game's process loads
├── src/                    understands the game (next tree)
├── tests/                  tests of src, some of them against the real game file
└── metal4/                 talks to Metal (last tree)
```

### `graphics-layer/src`: understanding the game

```
src/
│
│  ── Finding sga and stepping in ──
├── image/                  reads the game's program file
│   ├── imports.rs              which outside functions the game uses
│   └── pointer_runs.rs         finds lists of functions in it
├── shape/                  makes a "fingerprint" of a function
│   ├── token.rs, hash.rs       one instruction, then the whole fingerprint
│   └── extent.rs               where a function ends
├── discovery/              finds sga's functions by fingerprint
│   ├── tables.rs, functions.rs the two ways a function can be found
│   ├── fields.rs               where the game keeps each value
│   └── alignment.rs            lines up two versions of the same code
├── authoring/              writes sga.description, from the one build we mapped by hand
│   ├── answer_key.rs           the addresses we know in that build
│   └── structure.rs            what a person worked out by reading the code
├── description.rs          reads sga.description
├── sga/                    the list of sga's functions
│   ├── interface.rs            the ones called through a table
│   └── direct_functions.rs     the ones called directly
├── takeover/               puts in the detours, and can take them out again
│   ├── encode.rs, prologue.rs  the few instructions a detour is made of
│   └── memory.rs               changing the game's memory safely
│
│  ── Reading what the game wants ──
├── reading/                what a shader was given
│   ├── arguments.rs            its numbers and buffers
│   ├── tables.rs, bound_in_tables.rs   its tables of textures and buffers
│   └── counts_record.rs        amounts the GPU works out itself
├── render/                 what a draw needs
│   ├── draw.rs, draw_state.rs  the draw, and everything set for it
│   ├── targets.rs              which pictures it draws into
│   ├── pass_boundary.rs        where a group of draws begins and ends
│   ├── pipeline_key.rs         which shaders and settings
│   ├── prepared_states.rs      depth and triangle settings
│   ├── record_signatures.rs    which indirect draw function draws vertices, which indices
│   └── set_for_a_draw.rs       the smaller settings
├── compute/                what a compute job needs
│   └── dispatch.rs             which shader, and how much work
├── resources/              textures and buffers
│   ├── resource.rs, buffer.rs, texture.rs, view.rs, sampler.rs
│   │                           one file for each kind of thing
│   ├── texture_memory.rs, texture_origin.rs, texture_sharing.rs
│   │                           where a texture lives, how it was made, who shares its memory
│   ├── streamed_textures.rs, streamed_levels.rs, streamed_views.rs,
│   │   tiled_levels.rs, tiled_volume.rs, levels_in_rows.rs
│   │                           textures that get sharper as you come closer
│   ├── copy.rs, texture_copy.rs, row_copy.rs, clear.rs
│   │                           copying and wiping
│   ├── table_object.rs, written_view.rs, parts.rs
│   │                           ready-made tables, textures shaders write to, parts of a texture
│   └── tracking.rs, places.rs  what the game notes about each one, and where
│
│  ── Turning it into Metal ──
├── translation/            Xbox terms in, Metal terms out. Only rules, no GPU calls
│   ├── target_formats.rs, streamed_formats.rs
│   │                           picture formats
│   ├── target_textures.rs, target_views.rs, target_actions.rs
│   │                           pictures we draw into: keep, wipe or throw away
│   ├── view_entries.rs, depth_view_entries.rs, written_depth_planes.rs, samplers.rs
│   │                           how a shader sees a texture
│   ├── fixed_state.rs, viewport_scissor.rs, primitives.rs
│   │                           draw settings
│   ├── rectangles.rs           a shape the Xbox has and Metal does not
│   ├── state_uses.rs, stage_barriers.rs
│   │                           what has to wait for what
│   ├── record_bounds.rs        limits, so a bad number cannot hang the GPU
│   ├── upscale.rs              the upscaler's settings
│   └── not_expressed.rs        what we cannot do in Metal yet, by name
├── pass/                   records the actual work, one list for each group of draws
│   ├── render_run.rs, render_run/   a whole group of draws
│   ├── compute_run.rs          a run of compute jobs
│   ├── bound.rs                everything set for one draw or job
│   ├── argument_bytes.rs       writes down what each shader will read
│   ├── depth_stencil_states.rs depth settings, each made once
│   ├── clear_pass.rs           wiping a picture
│   ├── counted_queries.rs      "was this object visible?" counting
│   ├── games_memory_for_the_gpu.rs  finds the game's memory for the GPU
│   └── device.rs, host.rs      what a recorded pass needs from around it
├── pipelines/              the shader programs with their settings, made ready for Metal
│   ├── render.rs, compute.rs   one for drawing, one for compute
│   └── made_up.rs              the ones we need that the game does not have
├── rays/                   ray tracing
│   ├── builder.rs              answers the game's ray tracing calls
│   ├── builder_formats.rs, vertex_formats.rs, packed_indices.rs, memory*.rs
│   │                           reads the shapes the game hands over
│   ├── bottom_levels.rs, instances.rs, top_levels.rs
│   │                           single objects, their places, and the whole scene
│   ├── triangle_copy.rs, pool.rs    our copy of the triangles
│   ├── structures.rs, sizes.rs, copies.rs
│   │                           what exists, how big it is, copying it
│   ├── refusal.rs              why something was not built
│   ├── base.rs, base_over_the_library.rs, live.rs
│   │                           connects it to the rest and to the game
│   └── written_down.rs         a stand-in for tests
│
│  ── Being the Xbox's system ──
├── platform/               stands in for the Xbox objects the game holds
│   ├── device.rs, device_object.rs, device_methods.rs
│   │                           the "graphics card" the game believes it talks to
│   ├── resource_*.rs           a texture or buffer, as the game holds it
│   ├── view_records.rs, target_view_records.rs, record_heap_object.rs
│   │                           the notes the game writes about how a texture is seen
│   ├── virtual_memory.rs, page_mappings.rs    the game's requests for memory
│   ├── start.rs                starts our own side: library, queue, window
│   ├── queue_object.rs, list_object.rs, fence_object.rs
│   │                           a queue, a list of work, and a "done" flag
│   ├── game_queues.rs          all the game's queues together
│   ├── metal_queue.rs, around_the_queues.rs
│   │                           joins them to our one Metal queue
│   ├── place_in_a_list.rs      puts our recorded work into the game's lists
│   ├── present.rs, games_window.rs    shows the finished picture in the game's window
│   ├── frame_event.rs, frame_seconds.rs    frame timing
│   └── system.rs               small things the system does
├── memory/                 which memory of the game the GPU may read, and until when
│   ├── book.rs, pieces.rs      what the game took and gave back
│   └── typed_views.rs, waiting.rs    buffers read as pictures, memory still in use
├── submission/             what goes to the GPU, and when
│   ├── lists_of_the_game.rs, list_parts.rs
│   │                           what was recorded, cut where it has to wait
│   ├── order.rs, value_wait.rs which list may go next
│   ├── submitter.rs            sends it
│   ├── owed.rs                 tells the game what is done
│   └── lists_run.rs            how far the GPU is, so we know what can be thrown away
│
│  ── Running inside the game ──
├── live/                   connects everything in the running game
│   ├── windows_entry.rs        THE ENTRY POINT: starts the layer
│   ├── routing.rs              which of the game's functions lead to which of ours
│   ├── start_up.rs, plan.rs, process_images.rs, answering.rs
│   │                           finds the game and gets everything ready
│   ├── draw_functions.rs, dispatch_functions.rs, copy_function.rs, other_work.rs
│   │                           where the game's calls arrive
│   ├── render_pass.rs, compute_pass.rs, copy_pass.rs, games_context.rs
│   │                           from such a call to a finished list
│   ├── pass_targets.rs, places_of_passes.rs    which pictures, and who asked for the pass
│   ├── left_out.rs             what we could not draw, by reason
│   ├── heap_of_views.rs, table_*_heard.rs, textures_in_the_heap.rs, root_buffers_in_the_heap.rs
│   │                           the big table shaders find textures and buffers in
│   ├── textures_of_the_game.rs which of our textures stands for which of the game's
│   ├── *_of_the_layer.rs, textures_of_numbers.rs, views_of_target_textures.rs
│   │                           the textures and samplers themselves
│   ├── memory_of_the_game.rs, locks_for_the_cpu.rs, copies_between_addresses.rs
│   │                           memory both the processor and the GPU use
│   ├── making_clears.rs, clears_read.rs    wiping a picture
│   ├── upscaling.rs, occlusion_counts.rs, streamed_texture_calls.rs
│   │                           the upscaler, visibility counts, texture loading calls
│   ├── written_depth_planes.rs, records_after_writes.rs    two special cases
│   ├── words_by_key.rs         a small fast lookup
│   ├── host.rs                 what we still ask of WinMac
│   └── layer_report.rs         gathers all counts for the report file
├── report/                 the counters behind that file
│
│  ── Seeing what the game asks for ──
├── frame_book.rs, frame_book/   counts every draw, pass, job and copy of a frame, and can
│                           write one whole frame to a file, with GPU times
│
├── bin/seams/              a small command-line tool: what do we find in a game file?
└── lib.rs                  the list of all these folders
```

### `graphics-layer/metal`: talking to Metal

A list is recorded in Rust as plain numbers, then handed over to Objective-C, which makes the real
Metal calls. That is why most things here exist twice, once on each side.

```
metal4/
├── build-library.sh        builds our own Metal library
├── src/                    the Rust side: writes the list
│   ├── native_library.rs       calls into the library
│   ├── list.rs, words.rs       a compute list, and how lists are written down
│   ├── pass_list.rs, render_pass.rs, pass_words.rs, target_words.rs
│   │                           a list that is a whole group of draws
│   ├── arguments.rs, upload.rs what shaders read, and the memory it goes in
│   ├── view_heap.rs, heap.rs, memory_by_address.rs, commit_buffers.rs
│   │                           the big table, and finding the game's memory
│   ├── streamed_texture*.rs, tile_heaps.rs
│   │                           textures that load in steps, and their memory
│   ├── target_texture.rs, texture_view.rs, pixel_format.rs
│   │                           pictures we draw into
│   ├── sampler.rs, samplers_of_the_layer.rs, depth_stencil.rs, stages.rs
│   │                           settings
│   ├── ray_*.rs                ray tracing
│   ├── counted.rs              counts what goes into a list
│   └── upscale.rs, present.rs  the end of the frame
├── native/                 the Objective-C side: makes the Metal calls
│   ├── library.m               THE DOOR: every call from the game's side comes in here
│   ├── library_window.m        our picture in the game's window
│   ├── library_streamed_textures.m    the part of the door for textures that load in steps
│   ├── library_stub.c          the small Windows half
│   ├── metal4_queue.m, metal4_work.m
│   │                           the one Metal queue, and sending work to it
│   ├── metal4_encoder.m        plays back a compute list
│   ├── metal4_pass_encoder.m, metal4_pass_targets.m, metal4_pass_steps.m
│   │                           plays back a group of draws
│   ├── metal4_*_textures.m, metal4_tile_heaps.m, metal4_commit_buffers.m
│   │                           makes textures and memory
│   ├── metal4_*_copies.m       copies
│   ├── metal4_samplers.m, metal4_depth_stencil.m, metal4_sample_counts.m
│   │                           settings, and visibility counts
│   ├── metal4_ray_structures.m ray tracing
│   ├── metal4_upscale.m, metal4_frames_between.m
│   │                           upscaling and frame generation
│   ├── metal4_present.m, metal4_picture_program.m, metal4_overlay.m
│   │                           shows the picture, with the FPS counter on top
│   └── test_host*.m            a tiny stand-in for the game, for tests
└── tests/
    ├── gpu_*.rs                small tests on the real GPU
    ├── native_*.rs             checks that both sides agree on the numbers
    └── *_cases/                the single cases, for example copies, depth and targets
```

## Our strategy

- **Take over at sga, skip D3D12.** Fewer steps and less guessing.
- **Nothing hard-coded about the game's addresses.** We find functions by what their code looks
  like, so a game update should break less. If we are not sure we found the right one, we refuse it.
- **Build whole parts first, then test.** Small tests along the way, the real game when it is ready.
- **Replace, then delete.** When our version of something is in, the old one goes.
- **Stop loudly.** Something we do not know gets counted and named, or stops the run. It never
  quietly draws the wrong thing.
- **Only what this game needs.** Small files, one job each.
- **Correct first, fast later.**

## What we still use WinMac for

WinMac is the open-source program that runs the Xbox game on a Mac.

- **Shader translation.** Turning Xbox shaders into Mac ones. This stays with WinMac.
- **Loading the game, controls, saves and sound.** These stay for now. They have nothing to do with
  drawing.

Everything else about graphics is moving to us.

## Where we are (25 December 2026)

- Nothing in the picture is drawn by WinMac any more. Every draw, pass, compute job, copy, texture,
  buffer, pipeline, the ray tracing and the final picture are ours. A draw we cannot do yet is
  skipped and counted by name.
- The game runs on it: streets, driving, ray tracing, menus, map. About 25 real frames a second at
  1344 x 840, twice that shown with the made frames between.
- What limits it is the GPU, and after about three minutes the heat of the Mac.
- Still open: rare faults in the picture, one rare crash while loading, and WinMac still does files,
  sound, controls, the window and the translation of the shaders.

## Want more?

- `README.md`: the detailed version, with every design decision.
- `../GOAL.md`: the goal and the rules.
- `../TODO.md`: what is left.
- `docs/graphics-layer/conventions.md`: how we write code here.
