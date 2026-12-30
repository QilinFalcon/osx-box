# To do

In this order. One module at a time; a step counts as done when it has been checked in the running game.

## 1. Graphics layer: sga straight to Metal 4 (now, `graphics-layer/`)
- [ ] Compute
- [ ] Drawing: passes, state, draws, clears
- [ ] Creating resources, copies, presenting
- [ ] Texture lifecycle by the game's own facts, all four points of `docs/goal.md` "Textures": changes by the game's calls, sharers from its list, life until it lets go, contents thrown away where it says so. Counted: textures made, made again, bytes uploaded twice, loads and stores left out
- [ ] Texture loading without a wait of ours (asked for by the user 24 Dec 2026): our own path from the game's read request to the GPU texture. Known from WinMac, M1 Max, driving (`docs/engine/render-pipeline.md` section 24): a read runs about 1 ms but is finished after 73 to 102 ms in the middle, because it waits in line; with 8 readers 13 to 17 ms. The game shows finished textures in request order, so one slow read holds back all behind it. Converting the packs ahead of time stays a separate decision (section 3)
- [ ] Memory for our textures: a heap of ours in which targets share GPU memory where the game has them share physical pages (seams110: 512 targets, 1,562 MiB as a texture each, 552 MiB packed by WinMac). Until then each texture of ours has memory of its own. Owed before the layer is called complete
- [ ] The temporal upscale in mid-frame (page `docs/engine/upscale.md`; measured 24 Dec: equal inputs give equal bytes, the scaler writes the game's shared-exponent texture through a view so no pack step is needed, queue barriers alone order it; being built) (1344x840 to 2304x1440), still the host's; needs a rule of discovery for the call
- [ ] Occlusion queries (counted in the game, seams139: 25,789, nearly all at +0x4ade69): WinMac answers every resolved query with a constant (1 << 20, `list.rs` `query_value`), "everything visible". Read by the lead: drawn by 0x1432597F0 from the main lighting pass; the list is made by 0x1452D2EB0 from a pool of small proxy shapes, tested against the view on the CPU; 14 functions read the count (seen or not, or a strength), so the constant is a fault in the picture: what hides behind a wall counts as fully seen. Ours: a visibility result buffer on the pass, after draws from records and before the order of submission
- [ ] Next services in this order (numbers and reasons: `graphics-layer/README.md`, "The order the rows are worked in"): records with bounded counts made in our own list; the work the layer does not see (`dispatch_indirect_b`, both kinds); what the host draws or dispatches itself; then textures and views, memory, order and the bridge
- [ ] Clean up and test until it is solid
- [ ] Checks out of the core (review of 24 Dec): `render_pass.rs` asks one question "may this pass be ours"; `compute_pass.rs` without its comparison; `HostServices` split into services and checks; the layer without a "compare" mode; `watching_resources.rs` split and its answered checks deleted; at the end the checks in a feature or crate of their own. Counted then: about 18,600 lines stay, 14,400 are checks; expected end near 16,000 before ray tracing and upscaling
- [ ] The host's, not the layer's: small black square tiles just above the lower letterbox bar with the game's idle camera, near the character (`local/live-game/shot-seams72-m1.png`; run seams72-closing, `WINMAC_NO_DEPTH_WRITE` empty). A control without the layer (plain73-letterbox: `SEAMS` unset, the workaround empty, same road and camera) shows them in 5 or 6 of 38 pictures with bars, so the layer is cleared. Read and not shown: WinMac's own note in `pipeline/no_depth_write.rs` (the bar's fill writes depth 1.0, the depth of field's tile pass spreads it into the picture); whether its workaround hides the tiles is not tested. A dark block of the same kind with the workaround on: `local/live-game/shot-seams63-m1.png` (m2 to m4 not examined for it). To find when the layer draws those passes itself: what the title's own state does there on a console and why the picture differs here. No rule for it goes into the layer
- [ ] Ray tracing, last. Until then runs use WinMac's `RAYS=0`. Notes: `docs/graphics-interface/ray-tracing.md`

## Without WinMac's graphics, except its shader translation
Controls, saves, sound, files and the loader of the executable stay on WinMac for now (the user, 24 Dec 2026).
The user's goal, settled 24 Dec 2026, see `docs/goal.md`. In this order:
- [ ] Our own native host: device, queue, order of submission, command buffers, residency, instead of WinMac's Metal bridge
- [ ] GPU memory: our own, instead of WinMac's mapping of the console's memory
- [ ] The shader pipeline called directly by our layer (shader in, Metal pipeline and argument layout out)
- [ ] Every other row of the table "What we take from WinMac" in `graphics-layer/README.md` replaced and deleted

## 2. Shaders
- [ ] Count which shaders need 64 lanes, weighted by GPU time
- [ ] Test best-case versions of five expensive shaders (20-30% faster: go on; under 5%: drop)
- [ ] Group shaders into families, write our own for the most expensive ones
- [ ] The mask over a quad of pixels (16 bits a pixel, fades levels of detail): the fragment program drops the masked pixels; Metal has no state for it (`graphics-layer/src/translation/not_expressed.rs`)
- [ ] Rectangles whose pipeline reads vertex buffers (about 24,000 passes of one draw in run seams57, seven places in `docs/graphics-layer/pass-table.md`): the exact way needs the vertex program changed; they stay the game's until then
  - Decided 24 Dec: they stay refused and counted (`Rectangles(PipelineReadsVertexBuffers)`; 7,988 draws in run seams76: 6,342 with vertices in the call, 1,646 indexed from a record) until this item is built. The host's way is not copied into `graphics-layer/`.
  - What the host does (read in its source, Metal path; not run): a plain triangle pipeline and a copy of the vertices, six a rectangle, the fourth corner = a + b - right on every component of every attribute whose format it knows, each vertex slot on its own. So the corner comes from what the program reads: exact only for a program that is a straight-line function of its per-vertex inputs.
  - The host has two rules for the corner with the right angle, both judged on the first float attribute of two or more components of the slot: for counted draws the corner opposite the longest side; for counts in a record (a compute kernel before the pass) the corner whose two sides have the smallest absolute dot product. They differ for degenerate and tied rectangles and wherever that attribute is not the position; two slots of one rectangle can disagree. Equal to the host is therefore no proof here.
  - What the exact form needs: the game's vertex program in an object stage that fetches the three corners itself by number (so it is told first corner or first index, base vertex, the byte count of an index, and the address and stride of each buffer it reads); a mesh stage that gives four vertices and two triangles, the fourth from what the program gave, the right angle from the three positions it wrote; a rule for outputs that are not interpolated. Then these draws go the way `completes_rectangles` goes, the record forms through the step before the pass.
  - Not known: whether the programs of these pipelines are straight-line in their inputs (not read), and which of the five places of seams76 has which form.

## 3. Convert the game's data ahead of time (idea, not started)
Goal: no Xbox unpacking or texture conversion while playing. Convert once, store in a form an Apple GPU can use directly, and load it with native macOS reads.

Known: the dump has 22 `.rpf` archives (RPF version 9) and 57 `.ttpf` texture packs, about 222 GB in big files. The game reads all of them through DirectStorage calls, which WinMac answers; WinMac unpacks zlib and BCPack.

- [ ] Measure first, on one fast drive: how long from request to screen, and is the wait disk, unpacking, conversion, upload or the engine's own decisions?
- [ ] Find where the engine asks for a resource (above DirectStorage), the place to take over
- [ ] Understand the texture packs well enough to list what is in them
- [ ] Try one texture pack: convert it, compare the result with what the game gets today, measure load time and size on disk
- [ ] Decide what to convert: everything, or only the most used, and how much disk that may take
- [ ] Always keep the original files untouched and fall back to them

Expect smoother streaming and fewer hitches, not a higher frame rate when standing still.

## Waiting for the user's word

- [ ] **One mixed pass a place a run, in the run without checks.** At one place of the game (seams174: 149 passes) a pass begins with triangles the layer draws and goes on with rectangles it cannot draw without shader work. docs/goal.md says whole passes only. Built as a test mode: the first such pass is cut in the middle, counted, and the place is WinMac's for the rest of the run. Either this is fine until the rectangles are done, or the rectangles' shader work is begun.

## Strip WinMac now (the user's word, 24 Dec 2026)

"Dude, I want you to aggressively strip Winmac, man, dont be a scared". And before: "why the fuck is the WinMax still drawing texture, man? Just switch it to ours."

- What the layer does, WinMac no longer does beside it. No fallback is kept "in case": when ours is in, the other way is deleted in the same delivery, in the layer and in the host.
- The checks against WinMac (compare modes, shadows, the gate by pictures, their rows) are deleted as soon as the last piece that still needs them is in. Git has them if one is ever needed.
- The rectangle passes with vertex buffers are begun: I had asked, and stripping WinMac cannot be done without them. This is the only shader work covered by it.
- Order: textures (C streamed, A the rest); argument tables and heap (lead), then `stage_arguments` out of every draw of ours; rectangles and the last passes; the host's own graphics files.
- What stays, as before: shader translation; controls, sound, saves, loading the binary. Ray tracing and frame generation are the host's until ours exist.
- The only caution kept: what can hang the Mac (an empty id, memory freed or not resident while the GPU reads it, unbounded work).

## No game launch until WinMac is out of rendering (the user's word, 24 Dec 2026)

"So, don't launch the fucking game until you have completely stripped winmac from rendering"

- Nobody starts the game: no drives, no compare runs, no play launch by us. This replaces "one compare drive" everywhere above and in messages to the agents.
- What is proved until then is proved without the game: unit tests, reading of the sources, and bounded GPU cases in the test binaries.
- "Out of rendering" = everything graphics except shader translation: textures, argument tables and heap, pipelines, all passes, queue, memory and frame order, upscale, present, frame generation, ray tracing.
- The checks against WinMac need the game, so they prove nothing any more: they go with the pieces they check.
- Known open facts: seams202 (heap: strides of nothing, 577,615 addresses); frame generation never starts with our upscale (its snapshot stands in the host's upscale command); play1 was 15 frames/s with rays, bound by the GPU.

**How we build (the user, same day):** "testing is fine, but it has also set us back ... instead of following my advice of like building out massive modules first and then testing them." So: a module is built whole, then tested once as a whole. No small deliveries, each with its own checks, reports and runs. The modules: (1) textures, (2) argument tables and heap, (3) every pass and pipeline, (4) upscale, present and frame generation, (5) device, queues, memory and frame order, (6) ray tracing.

**Who builds what (24 Dec, after `docs/graphics-layer/host-left.md`):** lead: argument tables and heap, then the base (device, queue, residency, memory with the buffers the host allocates, fences and values read back, commit order, pipelines from translated functions). A: upscale, present with drawable and pacing, frame generation; then every pass left, targets, a written texture the game reads back (`texback`). C: every texture with bytes from the game's memory, depth in one form. B: ray tracing (worktree `rays`, branch `seams-ray-tracing`). The first launch waits for all of them.

**Module 7, game data converted ahead of time (the user's word, 24 Dec 2026):** "we should look into faster low level file system APIs and as well as ahead of time unpacking so we get rid of Xbox proprietary format completely." So section 3 is no longer an idea only. Known when it was said: the disk is not what waits (reading keeps 0.1 to 0.5 hands busy, unpacking 0.2 to 1.0; reads wait in line, in busy spots 100 to 270 ms); BCPack is the slowest step (80 to 184 MB/s a thread). 40 GB free beside a dump of 209 GB: how much is converted, and where it lies, is the user's to decide after the trial on one pack. The original files are never changed.

**Module 8, the frame book (the user's word, 24 Dec 2026):** "we should have full insights into what the engine is requesting and how many draw calls we are pushing and what the fuck we are pushing." In before the first launch, so that the first run already shows it. It describes the game and our layer, never a comparison with WinMac.

- One frame on request, and averages over some seconds, as one table by pass in the engine's order: the engine's name for it (from the calling place and its programs' names), context and queue, targets (format, size, load, store), draws, instances, triangles where the call says them, dispatches and thread groups, pipelines, barriers and what they wait for, copies and their bytes, textures brought in, why a pass or list was cut.
- Beside it our cost: GPU time of the pass (Metal 4 timestamps at its begin and end, vertex and fragment apart), CPU time to translate and encode. Passes overlap on an Apple GPU, so times are given as intervals and the frame's busy time apart; their sum is not the frame.
- Off: no cost and no other path. It is not a check, and must not change how passes are cut.
- Order for speed work afterwards: by this table, largest first.

**Module 7, decided (the user, 24 Dec 2026, after the trial on one pack):** "I don't think we wanna like keep fully uncompressed textures ... minimal compression is fine as long as it's like way faster than Xbox proprietary shit." So: packed again lightly, not unpacked whole. LZ4 is the candidate that fits: about 62 GB for all 57 packs by the trial pack's ratio (counted unpacked: 151.6 GB; as they are: 61.9 GB), one hand unpacks 7,200 to 7,600 MB/s in memory against about 500 MB/s for today's path. Read by pread past the cache. Page: `docs/textures/texture-loading.md` part 10. The originals are never changed, so the converted packs are extra disk (137 GB free that day). Built after the first launch; measured end to end on one pack before all are written.

**Later, noted while WinMac was stripped (24 Dec 2026):**
- The byte at device +0x18 stays 1. With 0 the game takes other paths in 11 places (0x14006ddee, 0x142479239, 0x144d9f5cd, 0x144da8eda, 0x144e31cd0, 0x144e6d10a, 0x144eecd58, 0x144fd2b77, 0x144fd2c1e, 0x144fd2c87, 0x14555eb94): an optimisation to look at.
- `WINMAC_RAY_EMPTY_PROGRAMS=b58eb3ca6ee46427` (the second tier of the world radiance cache traced against an empty structure) was about 0.9 frames/s by WinMac's launcher notes; gone with its renderer, ours could do the same.
- Drawn by our present, not there yet: the settings panel (F10; `settings.ini` works), screenshots. HDR is there since 27 Dec 2026 (`hdr = true`, `docs/engine/hdr.md`).

## The dark world: what is known (24 Dec 2026, night)

First lit 3D world by our layer: 24 Dec 2026, about 19:23. The light is the open bug; geometry, depth, normals and textures are right.

- **Run 22 (daylight, 13:00, `load street-day`), frames 3854-3861:** the sun's shadow mask (+0x15cd453, +0x3284999, +0x1116e8d) is right; the lighting draw at +0x35dc036 writes 0 where the mask says sunlit, and a few NaN. The gathered light (+0x356cd9a, 2048 x 144) is 0. The lit surfaces kept for rays (+0x357e19f, 1280 x 2560) hold 356,372 NaN. The sky (+0x1184b08) is 67 there and 12,000 in the one frame after a lit one.
- **Run 16:** frames 4908 and 4912 are lit, the others not. Not 4909, as noted before: 4909 only shows the sky after a lit frame. Two sightings; a period of four is not proved.
- **Not the cause:** lists' buffers not resident; rows copied to the CPU never made (both mended, still dark in run 22: 2,070 made); root buffers in no memory (0).
- **Open, seen on the way:** the game reads the 5 x 1 read-back (format 2) at bytes 0x00, 0x80 and 0xC0 (0x140b96c2b), so its texels are 64 bytes apart for it; ours lie 16 apart. Texel 1, which it skips, is the empty one. The former host wrote them 16 apart too and had a sun.
- **Open:** a buffer "with no size of an element" is staged once a world frame and reads nothing; textures "none of the layer's owners has" are staged 952,501 times in run 22.
- **Speed:** the search over the whole heap under one lock is gone (6a8d34d1). About 10 frames/s in run 22, GPU 70 to 85 ms a frame.
- **Metal's capture of a whole frame does not work here:** 24 GB written, the GPU served one commit in 5 s, the game's own watch ended the game (write to 0 at +0x23cf683), and the file cannot be opened. The frame book is the tool.

### Correction and finding, 24 Dec 2026, 20:30 (run 23, `inputs of`)

- The sun is NOT always zero: the user's picture shows right sunlight and shadows at some camera angles.
  The fault depends on the view; bounced light is missing at every angle seen so far.
- The lighting steps read textures the layer shows as nothing (frame 4696, dark view):
  sunlight +0x35dc036: five of 1344x840, 2048x144 (4 levels), a cube of 128, 2304x576;
  gathered light +0x356cd9a and surface lighting +0x357e19f: the same atlases, 1280x320 and 768x192.
- Known causes: views of the stencil plane are refused; format 86 written by programs is not made.
  The atlases' cause is not known yet. Whether these explain the darkness is NOT proven until a run shows it.

### CAUSE FOUND, 24 Dec 2026, 21:00 (run 24)

- Stencil reads fixed: characters and sunlit ground are lit (seen by the user). Sky and shade still black.
- Every empty picture still read by the light and the sky has ONE cause: the game writes it as 32-bit whole numbers
  and reads the same memory through a second view in format 67 (shared exponent). The layer showed that view as nothing.
  Fix ordered from the lead: such a view becomes a view of the same Metal texture. Not proven until the next run.
- Freeze at frame 6413 in run 23: no frame for 30 s with all fences reached and the Metal queue empty, then the game's
  own watch ended it (+0x23cf683). Cause open. Run 21 ended the same way, so Metal capture may not have been to blame.

- UI flicker under frame generation (user, 24 Dec 2026): the interpolator is never given the picture before the UI
  (`SeamsFrameToShow.underTheUI` is empty), so it moves the UI with the world. The game draws its UI into a texture of
  its own and joins it to the scene in one last pass, so the split exists. Ordered from the lead, after the light.

### Cause of the freezes, 24 Dec 2026, 21:15 (run 24)

- Ours. `heap_of_views/copies_of_slots.rs`: two threads writing the same target slot at once put it into a list twice,
  the list becomes a circle, and the thread "seams streamed textures" walks it forever with the lock of `textures` held.
  The game's own watch then ends the game after 30 s. Seen in a thread sample. Fix ordered from the lead.

### THE LIGHT WORKS, 24 Dec 2026, 21:45 (run 25, main 0cf42047)

- Sky, clouds, water, sun shadows and light in the shade are right, seen in two pictures at Vice City's shore.
  The cause was the one written down above: second views in format 67 of textures written as whole numbers.
- Frames in between are OFF: "the last draw reads no texture the GPU writes of the picture's size" on every frame.
- Next: that, then GPU time per frame (53 to 59 ms at 100 %, 17 to 19 FPS without frames in between).

### Seen by the user in run 25 (24 Dec 2026, 21:20)

- [ ] **Models near the player break.** A car lacks its hood and fenders and is black; facades and far people are black;
  the nearer an object, the lower its detail, until it dissolves. Suspect, not proven: a buffer's record in our heap goes
  empty (286 slots) or stale when the game maps other pages at its address, and never comes back. Ordered from the lead.
  Run 26, while driving: 5,826 to 8,401 such blankings in 26 s. Read in the code: a buffer over a run goes whole with any byte
  under it, and `hide` blanks every slot in it, also those whose own bytes still stand. Fits, not proven to be the cause.
- [ ] **The map and the minimap lack land** (run 26, 21:38, the pause map): roads, borders and icons are whole and join across
  cells, but the land under them is missing in many squares of a regular grid, in some squares only in part (sand without
  the grey), and water shows. Open: meshes with blanked buffers (as the models), or textures of the cells not shown.
  Names in the image: `minimap_%s_%s`, `minimap_hd_buildings`, `minimap_v2`; program `minimap` made at 0x145b3e600.
  The user, who sees it in motion: the tiles are right but sit in the wrong cells. In the one picture the land that shows
  meets its roads, so not settled; a cell showing another (sea) tile through an old slot, layer or number fits both.
- [ ] **Frames in between are not made for every frame.** Run 26, driving: 13.8 real frames a second, and 53 of 179 frames had
  none because "another pass drew into the picture after the UI was laid over it"; each gap also costs the made frame after
  it (the history begins anew). The rows of `present` and the interval the game sets are not in the report.
- [ ] **VISE menu (F4)**: the layer can lay it over the picture, but the launch script did not name its picture file and the
  mod did not load it. The script names it now; not run yet.
- [ ] **Textures pop in** (module 7: data converted ahead of time; longest way from a view's change to its levels 1.08 s).
- [ ] **Crash in a commit** at 21:21:41 (0xC0000005 inside the native library, under `queue_object::submit`), while a whole
  timed frame was probably being recorded. Cause open. Until it is known: no whole-frame recording while the user plays.
- No freeze, but the run lasted two and a half minutes only: the fix of the copied slots is not proven by it.
- Frames in between: the scene and the UI go into the same picture, so the scene must be copied before the UI's pass. Done in 6eaf2f02;
  the user confirms in run 26 that the UI no longer flickers.

### Run 28 (24 Dec 2026, 21:49), with "slots follow the game's memory" (06ba8a05)

- **The models are still broken: that was not the main cause.** The new rows are small: 9,034 slots written with other pages,
  27 that came back, 3 not blanked although their buffer went.
- A parked look at one car: hood, fenders, front bumper and rims are missing; tyres, brakes, a row of lights and doors are
  right; thin shards at the back (points in wrong places); black speckled panels, partly see-through. To look at: the
  program `vehicle_deform` (made at 0x1412cb1a0), what it writes, and the draws that read it. A guess until a frame is recorded.
- **The map is still wrong.** The layers not brought are only textures of 512 by 512 with 6 layers, so they are not a set of
  map tiles by their shape: that lead is dropped. How the map picks its tile is not known.
- The trainer menu works over our layer (the user, run 27).
- Next: record one frame with a broken car, one with the map open, not timed; the user is asked first.
- [ ] **Run 28 ended in a GPU timeout** (21:51:24, `kIOGPUCommandBufferCallbackErrorTimeout`), about two minutes into play; after
  it the layer commits nothing more. Which commit it was is not recorded. First run with 06ba8a05, so that change is a
  suspect. Ordered: name the failing commit and its pieces, and read that change for a cause.

### Runs 29 and 30 (24 Dec 2026, 21:55 to 22:01), without "slots follow the game's memory" (branch run29-without-following-memory)

- **Made frames: 20 real and 20 made a second** (run 29, the panel). Done in 7d746c21.
- **The GPU timeout came again in run 30** (22:01, frame 4523, driving), so 06ba8a05 is not its cause and stays in.
- **The recorder's crash can be repeated**: `every target` while textures stream in (run 29, frame 4839). After loading had
  calmed down the same kind of request went through (run 30, frame 3743). Reading: each piece is committed alone, and what
  is given back after its last list goes too early. Not proven.
- **The car's body is missing already in the first G-buffer pass that draws it** (piece 45, +0x5215856), and no later pass adds
  it: geometry, not materials or light. In front of it stands the meshlet culling (piece 44): the init of the arguments
  (return +0x325c499) and the indirect cull (return +0x325cc58). The recorder waits after every piece and the car was broken
  all the same, so a missing barrier between pieces is not needed to explain it.
- The cull's own arguments and 456 bytes at args + 0x60 lie in an allocation per thread (TLS + 0x8b0 + 0x20 * parity). When the
  dispatch is recorded it still holds old bytes: the game seems to fill it later, while it records the draws.
- Asked of the lead: what we read too early, what the copies of mesh records see, and rows for records beyond a bound.
- **Taken out on the user's word (24 Dec, 22:20): "slots follow the game's memory" (109612ae)**, the attempt at the car models. It did not
  repair them, and the GPU timeout came with it (run 28) and without it (run 30). This replaces "stays in" above.

### How WinMac (winmac-up381) handles the culled models, read 24 Dec 2026, 22:30

- `shadow.rs` `for_view`: a view that does not start on a whole element of its copy gets a copy of its own; refused, "every meshlet culled"
  (the cull's 456-byte constants). OURS shows those 456 bytes at their address (book30/i2), so this is not our fault.
- `7f3814e`: barriers name aliased memory. Ours do too, since 5c641c9b also in front of the records of a pass. Run 32 had it: the car is still broken.
- `9c956b1`: waits for the GPU in front of the cull 4fb41636, whose count was stale. Its symptom is blinking for one frame, ours stands still. Ours
  does not wait there. Not tested.
- Records of mesh draws are run as (n, 1, 1), as ours. Run 32: no record beyond a bound, the greatest row 2303. So no senseless counts there.
- Found on the way, NOT the car: 415 typed read views of three floats (format 6, 12 bytes an element, 44 or 46 elements) show nothing in ours,
  staged by the dispatch at +0x107411a. WinMac widens such views (`widened.rs`). Owed.
- Next: the inputs of one draw of a missing body part, ours against WinMac's with the same car.

### The cause of "inverse LOD" (24 Dec 2026; repaired in run 33, the user: "its fixed")

- The user: not only cars, every object, also distant buildings, which are cut off.
- **A root buffer showed a program only the mapping its address lies in.** The game maps geometry in blocks (64 KiB in the report's example)
  and binds it by an address without a size; past the block's end a program read 0. Large detailed models run on into the next block, small
  distant ones do not. WinMac gives "the wrap (or contiguous multi-wrap span)".
- Now: at least 1 MiB behind the address where memory stands (`memory/stretches.rs`). Row "root buffers given the memory behind their mapping
  too" says how often it mattered: 0 would mean the reading is wrong.
- Checked and right: the depth pyramid of frame 3743 (every level is the farthest of the four below it; the second one fits the depth).
- The sampler forms for minimum and maximum were never asked for; WinMac's repair of the pyramid's first level is in our translation too.
- **Run 33 (22:27): repaired.** 848,208 root buffers in the first minute were given memory behind their mapping; 247,000 ended with their memory.
- **Owed: the length.** 1 MiB behind the address is a choice (and WinMac's number), not the game's. The user wants the engine's own rule: find
  where sga binds a root buffer (context +0xDA40, +0xDA80, +0xDAC0, +0xDB00) and whether the buffer object there says its size.
- Open after it: the map's tiles in the wrong cells, the GPU timeout after minutes of driving, the typed views of three floats.
- **The map and the minimap are right too in run 33** (the user: "map works too"). Nothing else changed for them, so very likely the same cause; not traced.
- **The way it should be, to be tested in a small program first:** one range of GPU addresses laid out as the game's memory (placement sparse
  buffer), so that an address needs no length and no window. Open: whether the CPU can write the same pages, and the game's commits, which are
  in no Metal heap today. The console gives a root buffer no length either, so "the engine's length" may not exist.

### One range of GPU addresses for the memory the game maps in blocks (measured 24 Dec 2026, 22:32, M6; being built)

- A small program, Metal's debug layer on: a private placement sparse buffer over a SHARED placement heap (tiles of 64 KiB). The CPU writes the heap's pages
  at the game's addresses (`mach_vm_remap`), the GPU reads four blocks out of order by one address (0 wrong), writes over a block's edge (0 wrong), reads 0
  where nothing is mapped, and the next work sees a block mapped anew. 4,096 mappings: 0.16 ms for the call, 2.1 ms until the queue is past them.
- A sparse buffer must be private and is held to `maxBufferLength` (18.7 GiB here). A texture buffer over it is refused: typed views stay over the section.
- The game's blocks lie at 0x80_0000_0000 to about 0x84_5000_0000 (17 GiB) and low, from 0xb10000 on. All of them are views of the 3 sections, which are the
  layer's own buffers, so they can lie in placement heaps. The 9 commits are whole buffers and need nothing.
- Plan: sections in shared placement heaps; ranges by the game's address; mappings gathered where the game maps, given to the queue in front of the next commit;
  a root buffer is the range's pair, with 32 bits of offset. `memory/stretches.rs` and its 1 MiB go.
- **Runs 33 (22:31:18) and 34 (22:37:45) froze the same way**: a GPU timeout in a commit of the same 5 pieces, +0x1109ad4, +0x28ea094, +0x28e9902,
  +0x28e9392 and the upscale. In 33 `vmmap` had stopped the process just before, in 34 nothing had, so `vmmap` is not the cause. Before 34 froze the user saw
  15 FPS fall to 1 or 2. Never run `vmmap` or `sample` on a game somebody plays all the same.
- Built: `graphics-layer/src/memory/ranges.rs`, sections in shared placement heaps, mappings given to the queue in front of each commit. The host tells `reserved`.
  The clean-room host (branch `host`) must tell it too before it is merged with this.

## The drops to 1-2 FPS (24 Dec, runs 35-37, 22:44-22:57): one dispatch, `CS_ScreenProbes_TraceRays`
- **Measured.** Run 36: two whole timed frames in a drop, piece from +0x358a2d1 (the light caches and what follows) 974 ms and 870 ms; 2.0 ms in a healthy frame of run 37 with the same count of threadgroups. Run 37, each command inside that piece timed (`SEAMS_TIME_INSIDE=358a2d1`): command 38 took 140.9 ms, 0.178 ms in the healthy frame; the other 40 stayed under 0.3 ms.
- **Which.** Command 38 is the second indirect dispatch of 0x1435744E0 (`frames/lighting-steps.txt`: 2 indirect, 2 dispatch, the same order), call returns to +0x3574b7c: `CS_ScreenProbes_TraceRays_RayBinning_BVH_Mixed_ShaderBinning_WithFar`, program f22a76fcb967ee59 (`local/code-analysis/rayshaders`). Matched by order, not read from the pipeline.
- **Its loops** end by themselves or after 16,384 rounds (`LOOP_LIMIT` in the translator, `emit/lower.rs`). Three step through levels of a volume while `count - 1 > level`, with the counts at bytes 1836 and 1840 of a buffer: a count read as 0 runs to the limit. The five others step through hits of ray queries.
- **NOT KNOWN:** whether it has more rays than usual, whether its loops run long, and on which input. Being recorded: `inputs of +0x3574a5d +0x3574b7c`, healthy and in a drop. The book writes only the first 1,024 bytes of a root buffer.
- Whether the GPU timeouts of runs 28, 30, 33, 34 are the same thing is not shown.
- The crash of run 35 was the timed recording (a counter heap made per commit; cause suspected, not shown). Now one heap is kept (most entries Metal allows: 4,096); recordings in runs 36 and 37 worked.

### The same, 23:03-23:10 (runs 38, 39)
- The address of the dispatch is +0x356bc6d (not +0x3574b7c, which is another branch): found by asking the inputs of all indirect dispatches and reading their order.
- **Not the counts of levels**: both are 5 in the drop, as the CPU has them.
- **Refit or build** (`ray updates refit|build` beside the frame book, for this measurement only). Run 38 refitted until a drop: commits of 800 to 1,109 ms. Changed to building at 23:05:08: single ones up to 1,054 ms for 14 s more, then in the next 2.5 minutes none above 162 ms (49 slow ones, median 130). One run, one change, other places: likely a large part of it, not proven.
- With builds the dispatch still took 24.8 ms of a frame of 68 ms (healthy 0.2 ms).
- `rays of the scene` writes the instances to `<book>.rays` and the triangles to `<book>.pool`. Healthy scene: 3,966 and 2,030 instances, no bounds that are no numbers, boxes overlap 13 deep at most. 940 and 507 instances named nothing built, just after loading.
- Wished by the user, 23:07: a flat line of frame times.
- **Seen, 23:07, South Vice Ave: the road near the car wholly black while driving**, the farther road fine, sharp edge between (picture from the user). Cause not looked at yet.

### Broken triangles in the ray scene (run 39, 23:10, South Vice Ave)
- Scene written down in a drop (commits of 449 to 4,493 ms): **6 of 999 bottom levels hold corners that are no numbers** (0x83a8800100 with 87,552 triangles, 0x7e84e00100, 0xd0c5f8fb00, 0xd0c7599600, 0xd0c894cc00, 0xd0c637b000). Healthy scene of the same run, a minute before: none.
- The damage is two values only: 0x7fc00000 (22,389 words) and 0xf8003c00 (110), in runs that begin with one 0xf8003c00. Corners that share a vertex share the damage, so it looks like the vertices, not the pool. Not proven that this is what makes the rays slow.
- That run ended in the GPU standing still: commits made 62,840, run 62,758, no frame for 25 s, then the game's own crash report. So the freeze and the drops are likely one thing.
- Next: `<book>.vertices` holds every build whose vertices are damaged at the call, and the same vertices later. Damaged at the call = somebody writes there, or the build comes before the data. Whole at the call, damaged later = written over between call and GPU.
- **Seen by the user, 23:22: ray-traced light is unstable even when driving slowly.** A dark area follows the car "like a rain cloud", and patches of road go dark and light again at random. May be the same broken triangles (a stretched triangle of the player's own car or character would block light all around it); not proven. To be judged after that fix.
- The damaged bottom levels of runs 40-41 are mostly those of moving characters (mask 0x80, usage 3), damaged in the pool at two readings 300 ms apart although built again every frame and although the CPU then finds the vertices whole. `uses of memory` (new request) writes the order of dispatches, builds and lists handed in to `<book>.uses`.

### Cause of the broken ray triangles, and the fix (23:20-23:30)
- `uses of memory` (run 42): the dispatch that writes a character's vertices (+0x2951ba) and the build that reads them are in the SAME list, dispatch first. The committed frame had the build first.
- Cause: a thread holds its run of dispatches back (`compute_pass::OPEN`) until something else follows in the list. Draws, copies, clears, the upscale and occlusion counts put it in first; the ray builder's calls did not, so a build overtook the skinning in front of it and read vertices half written or of an earlier frame.
- Fix: build, rehydrate and copy put it in first (`rays/live.rs`, `the_list_goes_on_with_the_builder`). No filter of vertices: upstream WinMac has one (commit ba0508c: no number, or beyond 100,000, becomes NaN), which would hide the stretched triangles and leave the old poses.
- Run 43, standing at the start: 0 of 8,684 and 0 of 10,021 instances with broken corners; run 42 at the same place had 3 such bottom levels. NOT YET SHOWN: the drops and the flickering light while driving.
- Open: whether updates refit or build anew (measure in one run with `ray updates refit|build`), then remove the switch and set the two unit tests right.
- Module 7 (LZ4 packs) was started by the user's word at 23:28 in a worktree of its own: one pack first, then numbers.
- **Run 43 while the user drove (23:30-23:33, five places, a distance of over 1,100 units):** 0 instances with broken corners in each of five readings (8,830 to 10,555 instances), and no commit of 100 ms or more in 7,459 frames. The runs before (37-41) had drops of 1 to 4 seconds within minutes. The user has not yet said whether the light still flickers.

### Car bodies and trees vanish after minutes (run 43, 23:33) and two leaks (repaired in ed3ebd18, run 44)

- Cause: the book kept at most 65,536 typed views over one buffer and gave back 79 of 74,766. Once full, every new view with a format read nothing.
  Now the records are looked through every 4,096 views made, and a view that two looks find in none goes; the limit is gone.
  Run 44 after 3 minutes: 53,855 made, 42,842 let go, 10,999 standing. The longest look took 14.6 ms: a hitch every so often, owed (not on the thread that submits).
- Ray structures inside a loaded asset end only in the game's lists of ended ones (`ray_structures_end`, +0xbfaea0; flag 1 of an entry), which was not heard:
  8,619 stood where the scene of run 43 named 860, and the pool of triangles was full (5,976 builds refused). Run 44: 1,642 stand, none refused.
- Memory still 21.1 GB as the overlay says it, 3 minutes into run 44. The two leaks are not the bulk of it. Next: what the rest is.

### The black road is a MISSING road (run 44, 23:47, position -482.3, 180.8, 2.8)

- `book44/b.frame4316.pictures`, G-buffer +0x5215856: no colour and no DEPTH in the patch, a straight edge to the next piece. No lighting, no texture: the piece is not drawn.
  It stood for 40 s with the car standing. Before the leak repair too (23:07), so not caused by it.
- NOT KNOWN: whether the game leaves it out (model not streamed in, culled) or a draw of it comes to nothing in ours. Needs a list of every draw with its counts at such a place.
- The dispatch of three-float views (+0x107411a) is one over tiles of the screen: read in the code, not the road.

### Late textures (the agent's reading, `docs/textures/texture-loading.md` part 11, branch `seams-converted-packs`)

- A read with its unpacking takes 5.2 ms in the middle, 23 ms at the worst of ten. The 1.08 s begins AFTER that, so LZ4 does not shorten it.
- Read in our code, cost not measured: one thread untiles and commits all; it can sleep up to 50 ms on the GPU without being woken; up to 151,000 of 390,000 uploads were of levels we had.
- Order: split the clock, wake the thread, skip what did not change, several threads; converted packs after that, judged by heavy loading.

## The missing road, found (25 Dec 2026, 00:50)

- What was seen: the ground tile's vertices were zero for the GPU and right for the CPU. Pages of the game's memory were not mapped for the GPU at some of their addresses.
- Cause 1: `mapTiles` took no lock where the commits and the textures' tile changes do. In a test 28 of 60 runs lost mappings, with the lock 0 of 60 (9e741972).
- Cause 2: a tile unmapped and mapped again soon after can end unmapped: Metal seems to carry the unmap out late. From a recorded stream of all changes (run 49): of 9,472 standing tiles mapped again within 16 flushes of their unmap 137 were lost; of 17,483 mapped again later 0; of 1,860 mapped over an old page without an unmap 0; of 165,853 mapped once 0. Read by the section's own buffer the pages were there, and a second map brought every one back.
- That Metal is late is inferred from this; a small test (150 rounds of 64 tiles, 8 ways) did not reproduce it.
- Fix: ranges are not unmapped when the game takes pages away. The memory is the section's, so an unmap frees nothing, and the next map replaces the page. Only a freed section is unmapped (the game frees none).
- After it, same route: 11 checks in two runs, no tile zero for the GPU (before: 87 to 206 on the first checks).
- Also: a plain commit where a reservation was is read by its own buffer (b6bde3a6).
- OPEN, same pattern: streamed textures lose and get tiles all the time (117,000 and 118,000 changes in run 51) by the same kind of queue call. A level given again soon after it was taken could be lost the same way. Not looked at yet; may be part of the late or black textures.
- The tool that compared GPU and CPU is deleted. Scripts to start the game with a memory guard are in `tools` (`start.sh`, `guard.sh`, `ask.sh`, `chk.sh`).

## The Mac went down (25 Dec 2026, 00:16)

- Panic: WindowServer did not answer for 121 s. By the panic report 30.2 GB of the 32 GB were wired and 18 MB free; the game held 22.9 GB. While playing in run 44 it was 23.4 GB wired in all, so about 7 GB more than usual. Whose they were is not known: run 47 was started right after run 46 was closed, ten runs of the scratch mapping test and a build, without a look at the wired memory.
- Run 47 stood still from frame 1979 on, while loading.
- Before every start and every GPU test: wired memory must be back to its idle level. No GPU stress tests of mappings in a row.

**Dispatches wait where the game asks: measured, run 55, 25 Dec.** One place, Jason standing, the two ways changed over every 6 s, four times each (`tools/frames.js` on `<book>.frames`, first second after a change left out):
- everywhere (as before): 17.9 frames a second, 1 % of the gaps 69.5 ms or longer, GPU 55.2 ms a frame, 3,684 barriers, 5,796 draws.
- where asked: 21.7 frames a second, 56.3 ms, GPU 45.7 ms, 540 barriers, 5,815 draws.
- The GPU's time is the whole gap in both: the frame is GPU-bound there. Pictures not compared; to watch: hair, skinned people, clouds, reflections.
- The three other changes of that merge (steps together, look on its own thread, frame events) are in both sides, not measured apart.
- To remove once the pictures are trusted: `EVERY_DISPATCH_WAITS` and its request.

### Late textures and shadows while driving (2026-12-25, runs 56 and 57)
- The launcher held the game's world detail distance at 0.7 (`WINMAC_DRAW_SCALE`, from WinMac's play script). Found by the user. Removed; run 57 is the first at the game's own 1.0. Crowd and traffic are still held at 0.5.
- Run 56, at 0.7, driving at 35 to 41 by the engine's speed value: 18.6 frames a second, GPU 44.7 ms. The scene mod times each texture by its slot (`reverse-engineering/live-game/scene-mod/waits.log`): from asked to loaded 223 to 318 ms in the middle, 463 to 682 ms for nine of ten, longest 1,052 ms.
- Our part of that chain, from the view's rewrite to the entry programs read: 52 ms on average, longest 322 ms. To the commit 33 ms, longest 286 ms; before the loading thread woke on new notes it was 64 ms and 1,056 ms (run 55, another drive).
- The engine's texture distance scale (+0x7129328) is 1.0 and its pressure control is off. The engine has a rule for speeds from 28 up (+0x98d7810 against +0x98d7830, on by +0x98d781d) that caps new texture levels (0x144fcab50); the scene mod turns that one reader off. Readers at 0x144e3c060, 0x144e7cdd5, 0x1431074c6 and 0x140ca34d2 still follow the rule: not read yet.
- **Run 57, at the game's own distance: far trees still turn from flat and pale to shaded as the car comes closer** (the user's two pictures, 02:26). Not explained yet. Looked at in frame 7750 (standing, `every target of 1 frames`):
  - the traced far shadows run (+0x15cd453) and the final shadow mask (+0x1116e8d) has shadows on near and far trees, the far ones lighter. So the step is not missing; whether its far trees are light by the game's own design is open.
  - the speed rule's readers 0x144e3c060 and 0x144e7cdd5 give the order of loading, and act on speed only with +0x98d781f or +0x98d7820 set; both are 0. 0x1431074a0 sets a number to 5 or 20 (not traced). 0x140ca34d2 not read.
  - next: two frames at speed, seconds apart (`tools/twice.sh`), the same trees far and near.
- The first of the user's pictures also has torn edges and blocks around poles, signs and the rider: most likely a generated frame. Not looked at.

### The dip at speed (2026-12-25, runs 58 and 59, build 2ec707bf)
- Seen by the user: a sports car takes the rate down hard. Run 58, over 5 s slices: 20 to 22 frames a second slow or standing, 13.5 to 16 at an engine speed of 40 and more. GPU 45 ms, at speed 50 to 54; the time a frame takes beyond the GPU's 2 ms, at speed 10 to 20.
- `<book>.frames` now says what the GPU waited for while it stood still (four `idle` columns; `tools/frames.js`, `idle_with.js`, `over_time.js`). Run 59, 1,773 busy frames: gap 55.2 ms, GPU 48.8; nothing handed in 4.0, committed and not started 1.6, being encoded 0.8, not begun 0.0. So mostly the game's side is late, not our commits.
- Nothing handed in by draws: 2.2 ms a frame at 5,550 to 7,099 draws, 7.9 ms at 10,214 to 13,380.
- `tools/threads <pid> [seconds]` (kernel counters, stops nothing): the process used 903 % and 803 % of a core while driven, 279 % once while standing. The Mac has 12 cores, 6 of them efficiency cores. No thread is above 52 %; about 12 without a name are at 25 to 50 %. Inference, not proven: the six fast cores are full, so work of the frame runs on slow ones. Named: streamed textures (ours) 18 to 37 %, six dstorage threads about 110 % together.
- NOT KNOWN: what the unnamed threads do (the game's jobs, our hooks inside them, or waiting in a loop). Next: `sample` at speed, on a drive of our own, not while the user plays.
- Frame events: read, they come at once when a frame took longer than 33 ms; no sign that pacing holds the game at speed.
- Timed fast frames (`local/recordings/run59/fast1..3`): busy 47 to 56 ms. 58 to 62 clears as passes of their own, 1.2 to 4.3 ms, but a 64 x 64 clear at 0.36 ms shows that waiting is counted in it; ray structure pieces 2 to 3 ms; copies of textures 0.2 to 1.7 ms; G-buffer 6.3 to 8.3 ms.
- Corrected by the user: every drive dips, not only a sports car. Run 59 by speed (`tools/by_speed.js`, slices of 5 s): standing 18.8 frames a second, 32 and more 16.8. The drive at 36 to 45: 15 frames a second, GPU 51 to 54 ms as parked, frames of 293, 460 and 538 ms in which the GPU had nothing handed in for 220 to 467 ms.

### Worse to look at than upstream WinMac (the user, 2026-12-25)
- The user: WinMac had neither the low texture quality nor the draw distance that trails behind the car.
- Not the settings: both run as Series X, `WINMAC_MAPDATA_BUDGET` 40, crowd and traffic 0.5, the same dstorage switches, no smaller stream budget. WinMac's own script holds the draw distance at 0.7 (`play-main-mac.sh`); ours is at 1.0 since run 57. The converter's fix for level bias is for GPUs before Apple 10 by WinMac's note.
- Ours: one thread brings levels, and the coarser view stands until they are there: about 70 ms from the view's rewrite to the commit over run 59 (29,798 s in all over some 426,685 views, rough). 465 bringings refused for "a layer past the bytes the game counts": those keep the coarser view.
- The game's part: asked to loaded 199 ms in the middle while driving, 432 ms nine of ten; 530 textures short of wanted. That part goes through the game's threads, so few frames a second and a full processor may stretch it. Not proven.
- To settle it: the same drive in upstream WinMac with the same mod (`waits.log`): asked to loaded, short of wanted, processor use, frames a second.
- Read in upstream WinMac 7f643b4 (25 Dec, clone for reading in `~/Downloads/winmac-upstream`; facts only): before every submission it brings the textures views newly show, and finer levels a view newly names, and submits those uploads first (`metal/queue.rs` `upload_viewed`, `metal/texture.rs` `refresh_untried`). With two or more it untiles on 2 to 8 threads. So a list never runs with a coarser picture than its view names; the price is time in the submission.
- Ours: one thread, not ordered against the game's lists; the coarser view stands meanwhile. On the console a rewritten view counts at once, so the rule to keep is: a list handed in after a view's rewrite runs behind that view's levels. Next: untile on several threads, then order the lists behind the levels their views name; watch the frame times.
- Its other loading changes since 22 Dec: shared buffer heaps of 32 MiB, as making a new larger one held a frame for 46 ms (9e4c8f0; to look for in our own heap making); a stream budget that shrinks only for Macs short of memory (5af76f7).

### The life of a texture, step by step (2026-12-25, run 60, build 79c43cc2)
- Four hands untile beside the bringing thread (`HANDS`), and three files are written beside the frame book: `textures.csv` (our layer), `reads.csv` (disk, winmac-strip bf06cca), `slots.csv` (the engine's slot, scene mod). `node run/tools/textures.js run/data/<name> [last seconds]` puts them together.
- First look, 75 s of loading, NO DRIVE YET. Ms, middle / nine of ten: engine asked to engine switched 208 / 637; texture packs in the disk queue 20 / 143, read and unpacked 0.2 / 0.7; waits for our bringing thread 6 / 56; tiles 0 / 0; untiling 0.0 / 0.1; commit 1 / 3; GPU copy to entry 3 / 27; all of ours 21 / 65.
- So untiling was not the slow step while loading. What keeps our thread from taking a note sooner is not known.
- Reads cannot be joined to single streamed textures yet: their memory is shown at a second address (`map_alias`). The line for it is written in winmac-strip and not compiled; needs the next build.
- **With a drive (run 60, 170 s, speed to 43): the disk is not what makes textures late.** Reads of texture packs wait 3 ms in the queue in the middle, 19 nine of ten, and take 0.1 / 0.8; the engine takes 341 / 1,347 ms from its asking to its switching. Ours after that 37 / 56 (the GPU copy to the entry 16 / 35 of it).
- The disk threads' time over the run: Wine's file reads 34 %, zlib 50 %, BCPack 11 %. Native reads of the largest pack, 16 KB: 0.10 to 0.15 ms in the middle. So Wine's files are not the slow step either. While something waited all six threads were busy 92 % of the waiting (`tools/disk.js`), which matters while loading.
- By speed: standing 20.4 frames a second, 32 and more 15.6.
- No fixed cap a frame (`tools/per_frame.js`): the engine's slots rise in 6.0 bursts a second, 96 levels in the middle, 672 at 99 of 100, 2,695 at most, though it draws 16 to 20 frames a second. Fits the game's rule at 0x140121F20: finished batches are shown in order and the walk stops at the first unfinished one, so one slow batch holds all behind it. NOT PROVEN: needs a line for each batch (its status entry enqueued, written, seen by the walk).

### Compression of the GPU's textures, and the denoised upscaler (2026-12-25, `prototypes/metal-experiments/*.m`, M6, game closed, run twice)
- **`MTLTextureUsagePixelFormatView` turns compression off.** 4096 x 4096, a compute step writing or reading it whole, middle of nine, ms: RGBA16F smooth without the flag 0.36 / 0.22, with it 0.78 / 0.86, the same as with `allowGPUOptimizedContents = NO` (0.80 / 0.86). RGBA8, RG11B10F, R32Uint smooth 0.21 / 0.20 against 0.37 / 0.43. Noise gains less (RGBA16F 0.55 / 0.54, the 32-bit ones about nothing). Shader write alone keeps compression; the atomic flag was only tried together with the view flag.
- The device keeps extra bytes for compression in all 17 formats of the frame book asked, without the flag; none with it. A view in the sRGB form of the same format is made without the flag.
- `translation/target_textures.rs` gives every colour texture the flag, so none is compressed today. An earlier try to leave it out on the host's renderer gained nothing (SGA-LAYER-SPEC 55), so the gain in the game is NOT KNOWN.
- Build of run 61 counts the textures seen in another format ("seen in another format: ..." in the layer's report). Next: leave the flag off for all others; one asked for later in another format must not go black.
- **MetalFX denoised upscaler**, 1344 x 840 to 2304 x 1440, Metal 4: 7.0 ms in the middle against 1.1 for the scaler of today, 327 MB against 145. Made-up flat pictures, so nothing is known of how it looks; the game's own denoising steps it could replace are not timed together yet.

### Why a texture waits before the disk (run 61 and the image, 2026-12-25)
- **The batches of reads do not hold each other up.** "Held by an older one" is 0 ms in the middle and at nine of ten (20 ms at speed 20 and more, smallest first). Oldest first gives nothing: at speed asked to seen 18 / 45 against 23 / 42 ms, and standing nine of ten 86 against 19. The order stays as it was (`WINMAC_DSTORAGE_BATCH=1`); the trial switch can go. Tool: `tools/batches.js`.
- **Run 61, middle / nine of ten, ms:** the engine's asking to the disk queue 186 / 722, disk queue 8 / 96, read and unpack 0.2 / 1.9, read to the engine's switch 64 / 276, ours 37 / 73; asked to on screen 393 / 1,111. The pool of the game is not full (at most 4.1 of 6.2 GB). Before that "wanted to asked" 753 / 9,792, over the whole run, standing and menus too: not explained.
- **Two gates in the tick 0x144FD22D0, before a batch's reads are given out [image]:**
  1. a frame number: the batch's +0x88 against the game's frame number 0x14A9437AC. The maker of the batch (end at 0x1443C5414) stamps "now + 2" if any entry takes levels away that were shown (the flag set at 0x1443C5255), else 0. One texture that loses levels makes every texture of its batch wait two frames.
  2. the room for reads in flight (0x144F2A440): requests and 512 MB, tried without waiting. Not measured how often it says no.
- Read as: on the console the two frames let the GPU finish with the memory before it is given up. The layer's GPU reads its own textures, so that wait should have no use here. TO PROVE FIRST: that nothing on the GPU still reads the game's memory of a streamed texture, and that a level leaving ours waits for our own lists.
- How much it costs is NOT MEASURED: two frames are about 120 ms at 16 fps. Count first how many batches carry the stamp.
- **Textures seen in another format, after a drive with the map:** 59, all R32Uint seen as Rgb9E5Float, of about 840 colour textures. No other pair was met.

### Run 62: compression on, and what holds the batches (2026-12-25)
- Only R32Uint that programs write is made to be seen in another format now (8dbbd802). No new refusal in the layer's report; the pictures are the user's to judge.
- GPU ms by speed, run 61 then run 62: standing 43.0 / 37.8, 8-20 55.7 / 48.8, 20-32 54.9 / 49.7, 32+ 55.1 / 53.4; frames a second 19.7 / 22.8, 15.5 / 19.4, 16.1 / 18.2, 14.8 / 16.6. NOT THE SAME DRIVE: draws differ (standing 4,965 / 5,282, 32+ 9,615 / 7,637), and run 62 began on a rested Mac. Standing is the fairest line; not proved.
- About four of five batches carry the two-frame stamp (`tools/gates.js`, `batches.csv`).

### What holds the line of texture batches (run 62 and the image, 2026-12-25)
- **Not the room for reads.** Read in the running game six times: 13 to 16 of 16 lists of reads free, 4,095 requests each. Gate 2 above is out.
- **A third gate, 0x144FD26E0 [image]:** for each entry that takes levels away the tick asks whether the pages it gives up are in use (0x144FD2870: one byte for each 64 KiB page, at the table 0x1471BFAB0 names; taken to be the count of reads still writing there, NOT READ where it is raised and lowered). One page in use ends the loop: that batch and all behind it wait for the next tick.
- **The tick runs about once a frame.** With ready batches left behind, the next go came 57 ms later in the middle, 106 at nine of ten, and gave out 1 batch (3 at nine of ten) while 4 (19) more stood ready.
- `tools/gates.js data/run62`, last 90 s, 1,531 batches, middle / nine of ten: own frame 61 / 97 ms, behind the batch before 0 / 372, at the front with its frame reached 0 / 56; made to given out 80 / 463.
- **Next, in this order:** (1) count at the front of the line which gate says no, so this is measured and not read; (2) run the game's own tick more than once a frame. It takes the game's lock and is entered from two places already; which thread may call it, and whether levels may be shown in the middle of a frame, must be read first; (3) the two frames, once nothing on the GPU is shown to read that memory.

### Where a driving frame's GPU time goes, and time by program (2026-12-25)
- Three timed frames of run 59 (before compression), own ms: compute dispatches 19.7 / 24.1 / 24.9 (97 to 111 pieces), draws 16.9 / 18.7 / 21.5, copies and other 4.7 / 4.6 / 5.3, clears and passes without a draw 4.3 / 1.2 / 2.2, upscale 1.9 / 2.3 / 2.3. Nothing on the GPU for 17.1 / 19.3 / 7.8 ms between pieces. Largest place: +0x5215856 (G-buffer) 6.5 and 8.3 ms.
- **Wished by the user: GPU time by program hash.** The host's `Shader` has it (`pipeline/shader.rs`, 16 hex digits); it is dropped on the way to the layer (`for_the_layer.rs`), so the frame book writes pipelines as pointers. A time behind each dispatch exists for one place at a time (`SEAMS_TIME_INSIDE`, `metal4_work.m`). To do: the hash in the book, and the times for every place of a recorded frame. Draws of one pass run mixed on this GPU: a time for each program in a pass needs Metal's own profiler.
- **Batches, from the agent (image and WinMac source; its report follows):** WinMac keeps the same gates and the one tick a frame, so they delay both and do NOT explain why ours looks worse. Pages stay "in use" until the whole list of reads is done and the game asks; the tick looks before it asks. A busy lock of the reads (0x1478F6940) also ends the loop. To count: refusals by reason with the thread's id. Then a second call of the tick, argument 0, behind its return at 0x14011FDC3.

### Can the console's shader code be skipped? (2026-12-25, asked by the user)
- **Not for all of them.** 19,056 kept programs of the game looked through (8,523 pixel, 6,685 mesh, 2,682 compute, 1,166 vertex): every one holds the console's compiled code and none the LLVM bitcode (DXIL) Apple's converter could read. sga names a program and binds its inputs; what the program computes is in the console's code alone.
- **For a few, yes:** a program is known by its hash, and sga tells its inputs, targets and formats. The most costly ones can be written anew for this GPU and put in by hash, each compared with the converted one on the same inputs. Which ones: the list of time by program (`SEAMS_TIME_INSIDE=all`, names in the frame book, `pipelines/names.rs`), from run 63 on.
- What sga allows without any program: passes joined, clears folded into the pass that follows, targets that never leave tile memory.
- **Timestamps (runs 63, 64 crashed, 2026-12-25):** a process gets 32 counter heaps of at most 4,096 entries, whatever their size; where the driver (macOS 27.3) refuses one it writes the reason without looking, so `error:nil` crashes. Shown in a small program: 20 heaps fine, 40 and one of 16,384 crash with nil and are refused politely with a pointer. One heap for all commits now.

### GPU time by program, first list (run 65, frame 1553, 2026-12-25; `tools/programs.js`)
- Only the first 76 commits of the frame: 4,096 entries were used up. Precise times split the encoders, so every number is too high; compare them with each other only, and measure a change by the frame's own time.
- 55.1 ms timed: plain dispatches 25.3 (1,139), dispatches by a record 15.2 (1,216, of which 925 have no time: probably nothing to run), **our own bounds in front of them 10.7 (1,268)**.
- Most costly programs: e30970f1727063fd 5.1 (388 dispatches), 17af15c4015cb4b6 4.0 (7), 06bb6e728c7c99bf 2.4 (1), 3cf39f4495b908d0 1.4 (104), 660814153af43185 1.2 (48).
- Next: the bounds of a list in ONE dispatch in place of one each, the check itself stays (it guards the Mac against a senseless count); leave the bounds out of the timing so that a whole frame fits.
- Second go of the texture tick (run 64, every other 20 s): 449+117+133+137 batches by the first go, 6+0+4+7 by the second. Gives next to nothing; to be taken out of the mod. Refused at 20 and faster: pages 148, lock 45, room 0.
- **CORRECTED (2026-12-25): the times by program above mislead; no program is to be chosen by them.** The precise times themselves cost far more than small dispatches, and a time runs from the one before it, so waiting is counted too. The same places in frames without them: +0x3ded59 (17af15c4015cb4b6 and others) 0.48-0.59 ms a frame (run 65: 0.85 for its pieces, while the list said 4.0 for this one program), +0x2951ba (e30970f1727063fd and others) 0.4-2.8 ms (run 65: 8.8). The 10.7 ms of our own bounds is doubtful for the same reason. Rank by the time of whole pieces in a frame without `SEAMS_TIME_INSIDE`, then test one suspect by switching it.
- e30970f1727063fd [read in its code]: 32 threads; for each instance of a 16-bit index list reads a 3x4 matrix and scale, takes one of 8x8 directions of an octahedron (from a fixed direction of the frame, or a set one), writes two rows of four floats that place world positions in that cell of an 8x8 atlas: distant stand-in pictures (impostors) [L]. 388 dispatches of about one threadgroup each.
- 17af15c4015cb4b6 [read in its code, not every branch]: 64 threads, 5,587 instructions; instance culling: matrix and box of each instance, distance fade, view tests, four reads of a depth pyramid, then counts up draws and writes the instances that stay. 7 dispatches a frame.

### Textures straight into Apple's layout, looked up on the web (2026-12-25)
- Asahi's documentation (docs.mesa3d.org/drivers/asahi.html, read; for older Apple GPUs, NOT checked on M6): uncompressed "GPU-tiled" = tiles in raster order, one per 16 KiB page, Morton order of pixels/blocks inside (8 bytes a block: 64x32, 16 bytes: 32x32); small levels use smaller tiles. Linear textures take neither mipmaps nor block compression.
- Apple (Optimizing texture data): lossless compression is never applied to BC formats, so a BC texture's bytes should be this plain layout [L].
- So possible, not proven: packs converted ahead into this order, bytes written straight into the pages of a SHARED placement heap that a sparse texture is mapped to: no copy by the GPU. Test: fill a BC texture over a shared heap by the normal copy, read the heap's pages by the CPU, compare with the computed order, M6 and M4. Undocumented by Apple: a startup check must prove the order on the Mac it runs on.
- MTLIO loads into textures and unpacks LZ4; nothing found that says it takes placement sparse textures. To be tested.
- Residency (suspect 2): the header of `MTLResidencySet` says `commit` on a resident set tries to make additions resident at once, i.e. in the caller; Apple advises `requestResidency` ahead of need. Unreal forum, 29 Nov 2026 (one report): after bursts of releasing and making resources every pass 5-10 times slower for 30-120 s; one set on the queues with commit + requestResidency every 0.5 s stopped it. Compare with our half-second freezes and the fall over long drives.
- **PROVEN on the M6 (2026-12-25, `prototypes/metal-experiments/apple-layout.m`, `apple-layout-direct.m`, Metal's checks on):** a block-compressed texture keeps its blocks as written above, pages in raster order, Morton inside (x first), with sparse pages of 16 and 64 KiB. 294,912 of 294,912 blocks as computed (BC7, BC1). The other way round: bytes written by the CPU into the pages of a SHARED placement heap, no copy by the GPU, read by a shader equal to the normally loaded texture: BC7 1024x1024, BC1 2048x1024, BC5 512x1024, every level in front of the mip tail, 0 wrong texels; 64 bytes spoiled on purpose gave 64 wrong texels, so the comparison sees faults.
  Open: the mip tail (levels under about 128 texels), sizes that are no power of two, arrays, uncompressed formats, the M4, speed of sampling from a shared heap against a private one, when the CPU's bytes are safe to be read (written before the commit is).
- **The whole rule (2026-12-25, `prototypes/metal-experiments/apple-layout-sweep.m`, stated at its top; 10 formats, block-compressed and not, 14 sizes, all levels, 2 layers, 16 KiB pages):** every size of powers of two is as the rule says, tail and layers included. Of the 5 other sizes the levels in front of the tail are right; in their tails a few small levels are not (576x656, 960x544, 768x1024 for the uncompressed). So: direct for powers of two, and for other sizes only what lies in front of the tail; the rest by the normal copy. Odd: 960x544 BC7 level 6 (15x8 texels) was nowhere in the tail after a normal copy; look whether our own copies lose it.
- Sampling from a shared heap against a private one (`prototypes/metal-experiments/shared-sampling.m`, 32 BC7 textures of 2048): no difference beyond the scatter (near 0.45/0.55 ms, spread 4.95/4.73).
- **In place in the game's own memory: no.** Its levels lie smallest first in 4 KiB blocks, starts at 4 or 8 KiB too; 69,093 of 89,566 different level sets would fit at a 16 KiB start (run 66). So a heap of ours, filled where the read is unpacked, and the game's pages left empty.
- **Who reads the game's copy, from the engine's own code:** the console's layout library is asked in one place (0x145121980) with two callers found: the map function 0x145121690, which needs a resource object, and a description of a copy at 0x14555EADD (footprint of textures kept for the CPU). A streamed texture is only an address (texture +0x20 = 0, `docs/graphics-interface/layer-spec.md`), so neither can read one [L]. NOT covered: own code reading texture +0x18, buffer views, root addresses, copies between addresses. To settle in the running game: (1) count in the layer every raw address a list names that falls in a live streamed texture's memory; (2) a trial that overwrites the game's copy with junk once ours is made: whatever still reads it shows.
- **Others with the same trouble (web, 2026-12-25; facts only, the project is GPL-3.0, no code taken):** BareMetalVI issues #811, #650, #1004, #1085, #1070. Their "slow state": the same build and save starts healthy or slow by chance on 32 GB Macs (M2 Max: 14 of 28 launches slow) and stays so for the run. Sign of it: `IOAccelerator` "In use system memory" swings by gigabytes each second, kernel time far above GPU time. A residency set on the queues helped on some Macs and was worse on others; `iogpu.disable_wired_collector=1` did not prevent it; their lever left is a smaller total. #1070: a released allocation still listed in a residency set panicked the kernel twice.
- **Ours against it:** the layer already has one set on the queue (`metal4_queue.m:48`) and never calls `requestResidency`. Run 66: residency commits 7.1 s in all over a 976 s record, median 0.05 ms, 13 above 5 ms, longest 67 ms: a cause of single hitches, not of the average rate. Record the "In use" row at 1 Hz in each drive to know whether a run is in the slow state before comparing runs.
- **CORRECTION: in place in the game's memory DOES fit (2026-12-25).** The 16 KiB limit belongs to sparse textures only. An ordinary placed texture may start at any multiple of 128 bytes (`heapTextureSizeAndAlign`, M6; M4 not asked). Run 66, block-compressed, counted by the levels used: 136,962 of 137,014 sizes of powers of two fit the room the game gives them; all of those fit; the 52 others are odd sizes, 48 of them too large (keep the copy). The game's room is computed from its 4 KiB blocks, not read from its allocator. Starts: 104,090 at 16 KiB, 32,924 at 4 KiB.
- **Proof (`prototypes/metal-experiments/apple-layout-placed.m`):** CPU-written in Apple's order at 4, 12 and 20 KiB + 128 bytes of a shared placement heap, ordinary texture, all levels, read back by a GPU copy: 216 of 216 right (BC1/4/5/7, 18 sizes, squares and oblongs).
- Metal's size for a texture with several levels is that of the full chain, also when fewer are asked: the reserve then reaches over the game's next memory. Nothing should touch it (levels not there), but near the heap's end creation can be refused. To test.
- **Gain beyond memory:** ordinary placed textures need no mapping calls but that wins no time: see the next correction.
- **Open:** the game's texture memory must itself be a Metal heap (heap memory mapped at the game's addresses); who else reads those bytes; whether levels of one texture are ever loaded into separate memory.
- **CORRECTION 2 (2026-12-25), the in-place idea tried to the end:**
  - Holds: a shared placement heap can be mapped over memory reserved before (`mach_vm_remap`) and written there; 1,311 textures packed at 4 KiB steps, Metal's reserve of 166 reaching over a neighbour, 0 wrong, also after every second one was rewritten (`prototypes/metal-experiments/heap-at-game-address.m`; in a plain program, not in the game).
  - Falls: rows of `textures.csv` are PIECES, not textures, and `memory` is the texture's beginning. 23,950 of 33,702 block-compressed textures of run 66 came in several pieces; the game has the small levels first, Apple's chain the largest first. So most textures cannot lie in place as one ordinary texture. "136,966 of 137,014 fit" is about single pieces only.
  - No time to win: texture mappings do not lengthen two pieces of GPU work, 0 to 2,048 calls, all 7 to 9 ms (`prototypes/metal-experiments/mapping-stall.m`, now the whole time; the "2.4 ms" was a later start, not a loss). Run 66: about 0.2 ms a driving frame. Growing by a new placed texture costs more CPU than mapping (0.3 against 0.02 ms for 128, `prototypes/metal-experiments/grow-placed-or-mapped.m`).
  - Verdict: parked. What is left is memory only.
- **Stalls, run 66, 843 driving frames (`local/recordings/run66/stall-report.md`, by Fable; its joins not checked again):** idle 9.4 ms a frame: 5.0 nothing handed in (7.8 at speed 32+), 3.1 committed and not started (buffer mappings about 1.9, texture 0.2), 1.3 encoding (residency at most 0.8). Next: time `nextDrawable`, `show` and the time to the frame's first list; with the game closed `buffer-mapping-stall.m`, then `residency-commit.m`; hand buffer mappings in early if that is free.
- **Run 67 (2026-12-25, 926 frames, mean 49.1 ms; five looks at the cores, all from about the first 25 s of driving):**
  - NOT the drawables: `show` waits 8.3 ms a frame for the second drawable with the lock of commits held, but only 0.10 of the 5.1 ms of GPU idle lie inside it (`tools/shows_idle.js`). A wait the GPU covers.
  - **Cores (`tools/cores`, `cores_log.sh`; the user's idea):** Super 187 of 200 %, Performance 343 of 400, Efficiency 365 of 600. The 13 unnamed threads of priority 49 (likely the game's job workers) spend 170 of 256 % on efficiency cores, which do 4.8 instructions a ns against 10.5 and 8.4. Six unnamed threads of LOWER priority (40) use 178 %, mostly on Performance cores: not known whose. The game asks for cores by `SetThreadGroupAffinity` (0x1419AFCC0, 0x141AD10EF); macOS pins no thread. The host marks only the sound threads for the fast cores.
  - Not proven: that this makes the GPU wait. Test: name the six; mark the workers user-interactive behind a switch; same drive, compare idle and frame time.
- **`buffer-mapping-stall.m`, `residency-commit.m` run (game closed):** mapping early or as one run starts the next work no sooner than today; a second queue without an event loses the mapping (0 of 256). So no fix there. Residency commits all under 0.03 ms, one of 20,000 entries 1.6: the slow ones were not reproduced.
- **What macOS can do about the cores (2026-12-25, `prototypes/metal-experiments/workers-on-cores.c`, `critical-thread.c`; the game ran beside them, standing):** no call pins a thread. `THREAD_TIME_CONSTRAINT_POLICY` keeps it off efficiency cores wholly (0 %). `QOS_CLASS_USER_INTERACTIVE` and a parallel workgroup do not, and their late batches are twice as late. For a POOL of 13, keeping off the efficiency cores is slower: 200 jobs of 0.1 ms in 3.85 ms against 2.61, 20 jobs of 1 ms in 4.46 against 3.35. So time limits only for the threads a frame waits for; the pool keeps all cores.
- **The game's maker of threads [image]:** 0x141AD0FD0 (function, its argument, stack, priority, name; core mask at entry +0x28): priority through `SetThreadPriority`, mask through `SetThreadGroupAffinity`; the default mask is made in 0x141AD0EF0 from the count of cores at 0x1471BE5C4; 0x141B67CD0 may replace priority and mask from a table of the game's. Six callers. The place to know each thread by name.
- Fable's end report adds from run 67: two residency commits of 40 and 53 ms while driving, each with about 40 ms of idle GPU.
- **The hook on the maker of threads, and what it showed (2026-12-25, runs 68 to 72; `graphics-layer/src/live/threads_of_the_game.rs`, compare with `tools/turns.js <run folder>`):**
  - The six threads of run 67 are named by the game: `Subrender:00` to `:04` (priority 40 for macOS) and `render` (45). The 13 of priority 49 have no name and the game's priority 2: the pool of workers.
  - Compare only inside one drive, in turns of ten seconds (`SEAMS_CORES_IN_TURNS=1`, every odd stretch of `CACurrentMediaTime()/10`). Runs against each other mislead: in run 69 Apple's pipeline cache had begun a new file (`functions1.data`, the first at 485 MB) and the compiler logged about 3,800 lines, against about 50 around run 67.
  - Limits of time for the six (run 70): off the slow cores wholly, but the frames LESS even: jump from frame to frame 44 ms against 25, over 100 ms 9.4 % against 2.4, 17.6 frames a second against 18.7. Six stretches, all three worse than all three without.
  - The six put above the workers (52/57, run 71): worse too, jump 51 against 16; and MORE on slow cores, 41 % against 24.
  - So a frame probably waits for the workers, not for these six (from the two results, not shown directly). Run 72: the workers lowered from 49 to 40 in turns.
  - Run 72, the workers lowered: a tie. Moving stretches 17.8 and 17.5 frames a second as made, 17.4 and 18.0 lowered; slow share 59 against 52 %. No change of priorities is kept, only the names of the threads.
  - **What a long frame of run 72 is made of: work of the GPU.** By fifths of 1,045 frames, shortest to longest: gap 34 / 43 / 50 / 59 / 79 ms, GPU busy 35 / 41 / 45 / 51 / 63, idle 3 / 3 / 6 / 7 / 13; draws 6,815 to 7,497, compute 161 to 213. The gap goes with GPU time (0.82), less with idle (0.52), hardly with draws (0.21). Next: which passes grow in the long ones.
  - Open: a pipeline archive of our own (Metal 4), so that Apple's cache cannot make a drive compile thousands again.
- **What grows in the dear frames (run 73, `tools/listings.sh`, `what_grows.js`; ten timed frames of one drive, so a first look, own ms by laying pieces out in time):**
  - GPU busy 44.7 to 74.3 ms. Without rays and shadow maps 38 to 55: the ground cost, which alone holds the rate at about 18 to 26.
  - Ray structures: 2.8 to 7.0 ms in nine frames, 13.4 in the dearest; there 6.3 ms in 9 pieces of one or a few commands. CORRECTED below: those are compactions, not builds.
  - Shadow maps (+0x6ee85d): 1.9 to 3.8 ms in most, 8.1, 8.4 and 12.4 in three of the five dearest; in the dearest 2,068 draws into 256 x 256 maps.
  - Once 9.3 ms at +0x4ade69 with 67 draws (seen once).
- **Ray structures the console loads ready-made (2026-12-25; `prototypes/metal-experiments/ray-structure-bytes.m`, game closed, no GPU error):**
  - The layer builds them anew from their triangles (`rays/builder.rs`, `rehydrate_called`); run 73: 1,254 calls, up to 16 structures each. How much of the 3 to 13 ms a frame that is: not measured.
  - The SDK (macOS 27) has no call to save or load a structure; Metal allows them in private heaps only, so bytes go in and out by GPU copies through a buffer over the heap.
  - **A small structure's bytes move:** 512 triangles built at three places of two heaps are alike but for two words: its own address at +0x90 and a running number at +0xb0. No other word is an address of the heap or the vertices.
  - From 8,192 triangles on the bytes differ even when built twice in one place (order of a parallel build), so whether they hold more addresses is open.
  - NOT shown: that a loaded copy can be traced; what the number at +0xb0 is for; compacted ones; the M4. The layout is Apple's own and may change with every macOS: a kept file must name system and GPU, and fall back to a build.
  - Building: 8,192 triangles about 1.0 ms fast build, 1.5 default (GPU at rest; 0.35 and 0.5 in a second run); 131,072 about 1.6 against 1.7 to 5.
  - Order: count what is loaded and built each frame; fast build and spreading over frames (Metal's own means); kept bytes only if that is not enough.
- **Kept ray structures WORK, by calls of the driver no header names (2026-12-25, M6, macOS 27.3; `prototypes/metal-experiments/ray-structure-saved.m`; the idea to look at private calls came from the user, DXMT itself has none for rays):**
  - On the Metal 4 compute encoder: `writeSerializedAccelerationStructureSize:toBuffer:`, `serializePrimitiveAccelerationStructure:toBuffer:`, `writeDeserializedAccelerationStructureSize:toBuffer:`, `deserializePrimitiveAccelerationStructure:fromBuffer:` (buffers as `MTL4BufferRange`); also for instances, on the Metal 3 encoder, and for the CPU on the device.
  - Compacted, written to a file, loaded in a new process, twice: 65,536 rays hit the same triangle at the same distance as before and as a fresh build, 0 unlike. Load against build, GPU: 512 triangles 0.003 / 0.12 to 0.15 ms, 8,192 0.003 / 0.42 to 0.53, 131,072 0.035 / 1.7 to 1.8. About 42 bytes a triangle, the bytes no larger than the compacted structure.
  - Not shown: meshes of the game (several geometries, not opaque, transforms), updates of a loaded one, the M4, another macOS. `isCompatibleWithAccelerationStructure:` on the device looks like the check for a kept file.
  - Moving bytes by hand (the entry above) is not needed any more.
  - Next: count the loaded structures and their time in a drive; then keep each under a hash of its inputs at its first build.
- **How the engine keeps its ray scene, and what the dear pieces were (2026-12-25) [image: 0x143260DB0, 0x1424908F0, 0x142490A20; run 73's own counts]:**
  - Every object has one record of 0x78 bytes in two hash tables (0x14840D850, 0x14840D870). The builder walks its list three times and makes three calls of the context: compact (+0x2e8), build (+0x2e0), unpack (+0x2f0).
  - Unpack: only for a record with bit 9 of its first word, a stored structure (+0x18), a target (+0x20), and bit 14 of the word at +0x40 clear; the bit is then set, so once for a record. The stored header has its own "to be unpacked" bit (bit 24, asked in 0x142490A20).
  - Compact: 0x1424908F0 sends one copy a structure and ONE barrier behind all of them. The layer hears each copy by itself and gives each its own piece of work with four barriers, waiting for all before it (`rays/copies.rs`, `call_begins`, `call_ends`).
  - **So the lone "ray commands 1" pieces are compactions:** their count is the count of copy calls in nine of ten listed frames (one of the ten has a copy call and no such piece). Usual length 0.03 ms; in the dearest frame 11 of them had 6.7 ms of their own, one 2.95 for 35 KB. That is not work of that size: likely waiting. Seen in one frame of ten; the others 0 to 0.9 ms.
  - Unpack calls: none to three a frame, up to 16 structures each. Built bottom levels a frame 4 to 49, builds and unpacked ones together: the layer does not count them apart yet.
  - Every frame: the piece with the top levels 0.84 to 0.90 ms in the four frames looked at.
  - Done since: all builds, copies and unpacked ones of one such call are one piece of work (`rays/calls_that_belong_together.rs`, `rays/piece_of_work.rs`), and work that does not read ray structures runs beside their building.
  - Tracing itself, run 81, nine frames, by the programs known to trace: 4.7 ms a frame (+0x358a2d1 1.91, +0x358fb05 1.13, +0xad5bed 0.86, +0x56bba 0.49, +0x4fd75c0 0.18, two more under 0.1), whole pieces; no render pass traces.
  - Open: skip or refit a top level that names what it named before. A refit takes a tenth of a build (`prototypes/metal-experiments/ray-structure-order.m`). Two rows of the report, "top levels built, of them ...", say how often it could be; they go again with the answer.

### Runs 74 and 75, and saved ray structures of several parts (2026-12-25)
- Run 74: copies the game asks for together are one piece of work. No errors; no gain shown (other drive than run 73).
- Loaded ready-made by the game: 72 % of bottom levels and 79 % of triangles while the world loads, but about 40 % and 31 % while driving.
- Run 75, no draws into the local lights' shadow maps (+0x6ee85d; switch not kept). FPS / GPU ms / idle ms, run 74 then 75: 0.5-12: 17.9/53.1/2.9, 20.7/45.6/2.6; 12-24: 19.3/45.7/6.0, 19.3/47.0/4.9; 24+: 17.1/51.6/6.7, 18.0/46.6/9.0. Two drives, so rough.
- Without them the GPU's work hardly grows with speed (45.6, 47.0, 46.6), and its idle time does (2.6, 4.9, 9.0): NEXT, what the GPU waits for at speed.
- Those passes took 0.6-2.3 ms with no draw in them: part of a pass's "own ms" is no drawing.
- `prototypes/metal-experiments/ray-structure-saved-parts.m`: three parts, one not opaque, three usages, refit after the load: every ray alike. 64 at once: 512 triangles 0.04 ms against 0.41-0.45 built; 8,192 triangles 0.15-0.17 against 3.5-7.6. So a million triangles cost 7-14 ms to build: about 0.2-0.4 ms in a middle driving frame (27,000 loaded), 1-2 in the dearest seen (162,000).
- **What the GPU waits for, from the recordings of runs 73-75 (24 timed frames, holes over 0.7 ms, 7.9 ms a frame):** 3.0 ms before the list from +0xfbf961, in 12 of 24 frames, up to 17.0 ms at once; 1.2 before the local shadow lists, 1.1 before unplaced compute of ours, 0.8 before +0x4ade69, 0.7 before +0x325c499. Of the 1,036 holes over 3 ms of run 75, 670 end in the fourth fifth between two shows.
- Threads (run 75, percent of a core, standing then 24+): `dstorage` and `dstorage burst` 30 to 98, texture threads of ours 12 to 23, the game's workers 333 to 303, Subrender 211 to 238. Super cores 182 of 200, Performance 339 of 400. So loading takes about 0.8 core more at speed while the fast cores are nearly full. That it makes the GPU wait is NOT proven.

### Our own host, and a static ARM64 program (the user's word, 2026-12-25)
- `host` has main merged in (a35d06e8, a512b4c9; no text conflicts; host still 18 commits of its own, not merged into main). 35 trial checks pass, the host with the layer builds.
- **First start of the game on our host:** the layer starts, the game runs its own start and stops itself after about 7 s at 0x142237178 (int3: the word at +0xc of a record is 0; 0x142236f73 -> 0x142237480 is what should fill the record, names in it are scrambled). NEXT: what it asks there and what our host answers. Start: the command in host/README.md; run folder `xbox-host/target/game/run`.
- The emulator (FEX) already keeps its translations on the disk, translates several blocks as one and is built for the hardware's memory order. `prototypes/metal-experiments/emulated-against-native.c`, emulated against native ms: objects and calls 2.9/2.5, hash 1.4/1.4, unpacking 3.2-4.1/3.1, matrices 0.65/0.22, locks 1.3/3.0-3.6. Small loops only; the game's own code not measured.
- So a static translation of the whole program (100 MB of code, 299,257 entries in its unwind table) is not worth starting before the share of time in vector code is known; single hot functions can be replaced through seams.

### Light packs and the ray cache (run 76, 2026-12-25)
- Light packs run (`asset-converter`, seam in winmac-strip `modules/light.rs`): all 57 texture packs made ahead (62.2 -> 86.2 GB in `~/Downloads/gta6-ports/light-packs`), `.rpf` pieces kept as they are first read (5.1 GB after this run, bound 20 GB). No refused read in the log.
- CPU of the loading threads per MB brought (cores.txt against the log, samples over 100 MB/s): run 74 2.61 ms, run 75 2.76, run 76 0.95 (0.34 cores at 353 MB/s; keeping new pieces 0.12 more). Time of the hands per MB only 4-6 -> about 3 ms: what is left is mostly not CPU (waiting for the disk, not split further).
- Frames did not get faster: 24+ speed 17.8 fps (17.1 and 17.5 before; other drives, shadows off in 75), GPU 48.3 ms of 55. The GPU is the bound.
- Ray cache NOT built. 74 listed frames of runs 74-76: 7.3 ready-made bottom levels and 21,164 triangles a frame (middle 4,381): 0.15-0.30 ms of GPU to save; reading the kept ones 1.5-2.6 ms if one after another (0.21 middle, 0.35 mean ms for a read of 80-160 KB). Dearest frame: 1.5-3.0 saved against 14-24 read. Estimate, not a trial. Only worth another look if the bytes can be in memory before the call.
- NEXT: the 48 ms of GPU, and the late list at +0xfbf961.

### Why the GPU runs dry (run 77, `reverse-engineering/live-game/scene-mod/timeline.rs`, `tools/{timeline,dry_frames,passes_taken}.js`, 2026-12-25)
- The list at +0xfbf961 costs nothing itself (0.03 ms on the GPU, terrain feedback). It is often the first list the game hands over behind the early steps of a frame. Idle by tenth of the frame over 46 timed frames of runs 73-76: 4.3, 1.7 ms, then about 1 each: 13.2 in all.
- Not a 10 ms sleep: four holes of 10.8 ms were chance, the lengths in stalls.csv are spread evenly.
- The main thread (0x1423CF6A0 keeps the times of its own wait at 0x14A210D98/DA0) updates about 33-37 ms and then waits 16-27 for the render thread: it is not the limit.
- The render thread hands about 45 passes a frame to FIVE recorders (`0x149C3D660 = 5` in 0x1443C38A0; slots 0x149C3D670.., 0x40 each, room for exactly five). First group of passes from the let-go: frames without a dry GPU 6 to 42 ms, frames 10 ms or more dry 10 to 57 ms; the frame then takes 61.5 against 51.8 ms.
- The recorders use 2.1-2.6 cores together, so about 60% of the time they are at it. OPEN: what they stand still for in the rest (locks of ours, of the game, no core free, the order of passes). That decides between more recorders and shorter waits.
- More recorders need every per-thread table of the game made larger, not only the 5 (WinMac did it, reference only). Async compute must stay as it is.

## The recording threads and the way to the screen (25 Dec, runs 78 to 81)

- **What paced a frame was the recording by the game's five threads (40 ms), and much of that was ours:** a linear search of the tables of a pass for every draw, and one lock for every address asked. Tables are now found by a mark of what is bound, and addresses and ray structures are read by all threads at once. Recording: 38 to 42 ms, now 24 to 33. Driving seconds at 15 fps or less: 29 % (run 78), 4 % (run 79). Not the same roads.
- **Then frames came by turns, 16 and 68 ms (run 80).** The present took drawables on the thread the game submits on: three drawables, two a frame with a made frame, up to 42 ms of waiting, which ended the next frame late. Averaging how long a made frame stands did not help.
- **Now (run 81):** a frame is drawn into pictures of ours; a thread of its own shows them once the GPU has run them (`metal4_screen.h`). The game is held in its own wait in front of a present, until the GPU has run the frame before (`device_methods.rs`), with no lock held.

| First 75 s in the world | Run 80 | Run 81 |
|---|---|---|
| Middle / 90 % of the time between frames | 48.9 / 82.6 ms | 44.4 / 64.5 ms |
| Mean step between neighbouring frames | 39.3 ms | 10.7 ms |
| Longest wait of the game's thread in a present | about 42 ms | 1.7 ms (99 %) |

- The time on the screen itself is written now: `SEAMS_SCREEN`, read by `tools/even.js`. `tools/fps_driving.js` gives frames a second by speed.
- **The GPU is the limit now:** 41 ms a frame in the middle, 54 at 90 %, and it never stands still. Next: its passes.

### Where the GPU's time goes while driving (run 81, 9 whole timed frames, mean 49.8 ms)

- About: compute 29 ms, the world's passes at 1344 x 840 11.5, shadow maps 3.5, upscale 2. **Passes without a draw: 0.6 ms together, not worth work.** (These by kind are of the first 4 to 6 frames.)
- Compute from no place of the game: building ray structures 4.4 ms (1.9 to 7.5), other copies of ours 1.6. The top levels are 0.8 to 1.1 in every frame; the rest swings with what is new: one piece of 23 commands took 3.3 ms.
- Dearest single places of the game: +0x357d567 2.6 ms, +0x358a2d1 (light caches) 1.9, +0x325c499 1.9 in 18 pieces, +0x56bba 1.6, +0x356faaf 1.3, +0x358fb05 1.2.
- After about 14 timed frames no more times came: a timed commit nobody asked for held the heap. Changed in `metal4_work.m`, NOT YET RUN. Count only listings where nearly every piece has a time.

## All packed data from LZ4, the originals' disk given back (25 Dec, run 86)

- `light-packs make` converted every archive too. `light-packs free` turns the packed bytes of the game's own files into holes: they keep size and date, read as zeros and take no disk. Freed: all texture packs, `levels`, `navmeshes`, `core_bvh4`, `story000`. `anim` and `packs` were freed, restored, and freed again on 25 Dec at 20:45 (8 GB; not yet played with on our host). The LZ4 is the larger form (levels 76 -> 104 GB).
- **The game reads some files of its archives as they lie and unpacks them itself** (reader 0x1413308E0, inflate 0x141330CD0; the check that stopped runs 83 to 85 is 0x141330A44), partly with `ReadFile`, not DirectStorage. A look at DirectStorage reads alone misses them.
- **The archives were packed by libdeflate level 12**: 1.24 and 1.27 give the same bytes (48,389 of 48,389 streams of nine archives). So a direct read over a hole is made whole from the LZ4 (`originals.rs`; `make_whole` in the host's `light.rs`), and `light-packs restore` writes an archive back. A texture pack can be made again too (27 Dec, `local/tools/pack-back`): its zlib pieces come out to the byte (19,947 of 19,947 in five packs), what was BCPack is packed with zlib and named so in the index, 5 % larger. Not yet read by a game.
- Older WinMac builds do not know the holes: they need the originals copied back.
- Run 86, first 75 s: 164,059 pieces from LZ4, 0 from the game's files, 177 made again.
- `tools/plain_reads.js <run>` lists direct reads that touch packed pieces.

### Ray structures side by side (merged, run 86, short look: 37 s of driving)

- Driving 21.6 fps on average, worst 10 % 20 (run 81: 20.0 and 18). One short drive on another road, not a measurement yet.
- **Top levels: of 11,480 built 4,150 (36 %) were the same as the one before and 6,340 (55 %) named the same structures.** So a third need no build and about half could be refitted; they cost 0.8 to 1.1 ms a frame. NEXT.

## 25 Dec: bounds of counts in one dispatch, trials inside one run, the scripted way
- The layer checks every count the GPU makes before a draw or dispatch uses it: 11,000 to 14,000 checks in a driven frame, each a dispatch of its own. Now one dispatch a pass, a thread a check. Trial inside one run: 0.5 ± 0.2 ms of the GPU standing, **1.4 ± 0.4 ms moving** (run 90). Bench: `prototypes/metal-experiments/many-small-steps.m` (1,000 checks 77 us one by one, 5 us together).
- Top levels left when nothing changed: standing 0.0 ± 0.2, moving 0.5 ± 0.4 ms: not shown to be a gain, kept since it is less work.
- Vertex work of a pass not waiting for the pixels before it: nothing (0.0 ± 0.2 standing, 0.3 ± 0.5 moving). Closed.
- `trial of K ways every N frames` (frame book), `tools/trial.js`: compare changes this way; two runs differ by 4 % from the Mac's warmth alone.
- `tools/route.sh`: runs 87 to 89 are NOT drives: the camera stood at the start (`load` left its camera there). Good from run 90 on.
- An early render pass of a listing can show 5 to 57 ms (run 90: +0x15d72a7, one draw, else 0.015 ms): it waits for the frame before it, which still runs. No cost: span less that wait is ~41 ms in each. `route_costs.js` takes the middle over the frames, not the mean.
- Moving (run 90): committed and not started 1.7 ms of idle a frame, standing 0.1: to look at.

## 25 Dec, night: what a wait costs, and what was looked at and closed (runs 91 to 96)
- **The heavy flush (`ResourceAlias`) stays on the game's waits.** Without it a frame is 0.7 to 1.0 ms shorter, but `prototypes/metal-experiments/two-addresses.m` shows memory written at one address and read at another comes back stale for all sizes, always. The game has 4.7 GiB of memory at two addresses (76,388 pieces, 815 of them given to programs at both within two frames), and every buffer view has a texture buffer over the section besides its range: whether a program reads through it only the shader says. The wait behind our own steps (written and read at one address) is `Device` now.
- `uses of memory` also writes what stands at two addresses, which views are written and where a dispatch waits: `tools/waits_for_other_addresses.js`.
- **A second queue for the async jobs: closed.** `prototypes/metal-experiments/beside-the-drawing.m`: 4 ms of compute beside a pass saves 0.3 to 0.5 ms with many triangles and costs up to 1.5 with costly pixels: one set of shader cores. The jobs are 2.5 to 4 ms, so a few tenths at best.
- **Dearest single dispatch of the frame: the clouds**, `ce30cb330ef34306` = CS_Gather_Classified_10, one indirect dispatch: 3.3 of the 4.3 ms of the piece +0x358fb05 (standing at road-day; 1.6 to 4 ms by the view). A march through 3D textures for ~40,000 pixels. `SEAMS_TIME_INSIDE=358fb05`, `tools/inside.js`. So that piece is NOT mostly rays.
- Constants read in its loop (~500 floats a step): Apple's compiler lifts them out by itself in every form; lifted by hand 4 times slower, too many registers (`prototypes/metal-experiments/constants-in-a-loop.m`). Closed.
- Ray queries: triangles only gives nothing; every triangle handed to the program costs 30 to 50 % more than opaque (`prototypes/metal-experiments/what-a-query-is-told.m`). 25 of 61 queries of the game ask for that themselves (`FORCE_NON_OPAQUE`), 14 of them in two programs with mask 0x58.
- Top levels (`prototypes/metal-experiments/top-level-ways.m`, 2 x 2,000 instances): behind each other 0.88 ms, side by side 0.52 (ours), fast build 0.45, refit 0.04 each. Rays equally fast after each, in that made-up scene. A refit fits only the builds that name the same structures and are not skipped: ~19 %, ~0.1 ms. Not done.
- **Late frames: most were our own listings being written.** `tools/late_frames.js`: run 91 has 2 others among 2,443 driven frames, run 95 16 in two bursts at places where run 91 had none (something else on the Mac, not proven).
- GPU standing still while moving: middle 0.5 to 0.7 ms a frame over ~97 commits; the 1.7 of run 90 were such late frames.
- **What the checks of the counts before passes still cost** (run 97, each done three times instead of once): +1.1 ± 0.5 ms moving, so about 0.5 ms a frame as they are; 0.2 of it is the encoder and its wait. Little left to win there.
- **Found and fixed: the GPU stood still for every page the game maps (runs 97 to 100).** Each buffer mapping operation cost ~4 us of standstill in front of the next commit, 5 to 15 ms with 1,000 to 3,500 of them, up to 50: most of the long frames while moving. The GPU still had ~38 ms of work at that time: deep in a queue, Metal maps only once everything before has run. So earlier on the same queue wins nothing (run 99, -0.4 ± 0.4). Now a queue of its own maps, and the commits behind it wait for its event (`SeamsQueue mapPages:`): the mapping runs beside the older work, as on the console, where the CPU maps at once and the engine does not touch what it still draws.
  - Trial in run 100, moving: **-1.34 ± 0.32 ms a frame**; 1,000 to 2,000 operations: middle 4.7 -> 0.05 ms.
  - Corrects run 67's note that a second queue is no fix: without an event it loses the mapping, with one 20 of 20 ranges are whole (`prototypes/metal-experiments/map-beside-the-work.m`; also `map-as-the-game-does.m`, `map-in-a-steady-stream.m`).
  - Texture mappings stay on the queue of the work: they cost next to nothing there, and levels that go must go behind the last list that reads them.
  - Tools: `tools/what_came_before.js`, `mapping_costs.js`; `stalls.csv` says how much work the GPU still had.
- **Final form, run 101:** 0.19 ms of standstill a moving frame (0.86 to 1.1 before), worst 5 % of the frames 46.2 ms (50), mean 41.6.
- **+0x357d567 is the shading of the rays** (run 101): `CS_RayMiss` (06bb6e728c7c99bf), one dispatch by a record, 1.3 ms in the middle, up to 2.7; then one program for each material hit (~320 dispatches by a record, most of nothing). Real work on pixels, no overhead of ours found.

### The compute of a frame by the engine's own names (25 Dec)
- **WITHDRAWN: the list by single programs of run 103 (`SEAMS_TIME_INSIDE=all`).** Its time stamps jump by thousands of ms at some commands and the differences around them are wrong: CS_Primary_GatherCopy and CS_BilateralBlurTilingClear "1 ms" stand in pieces that take 0.15 and 0.16 ms in all. Also withdrawn: "CS_RayMiss 2.6, CS_RaytracingResolve 2.3". Use `all` for no ranking.
- **Rank by place from untimed frames:** `tools/places.js <listings>` with the engine's names (`names_of_programs.js`: 14,730 of 19,056 containers carry one). Run 98, moving, middle ms: G-buffer +0x5215856 4.0; clouds and alpha rays +0x358fb05 2.85; hair, cloth, water and trail simulation +0x2951ba 2.15; irradiance cache and ray shading +0x357d567 1.7; +0x56bba 1.6 in 13 pieces; +0x1102807 (GI scheduling, water) 1.36; +0xad5bed (alpha, fog, sky radiance) 1.34; final gather +0x356faaf 1.1; WIND simulation +0x5321859 1.07 and its copies +0x532189f 0.19; depth upscale +0x25f4468 0.57.
- **Joining split passes: closed.** ~20 passes a frame directly follow one with the same targets, 5.5 G-buffer and 3.7 cascade ones after culling only (`tools/passes_to_join.js`). In a bench a break costs 0.04 ms, 0.3 with heavy overdraw (`prototypes/metal-experiments/cost-of-a-broken-pass.m`; suspended and resumed parts are as fast as one pass). But in the game a whole G-buffer pass of 4 draws into 8 targets, load and store included, takes 0.022 ms: all breaks together 0.2 ms at most (the engine draws depth first, so little is hidden late).

## 25 Dec, morning: the engine's own settings, and what they cost (run 104)
- **The engine reads ~2,500 rendering values from a text table in `common.rpf`** ("Visual Configuration Table"), by the hash of their names. 1,373 of them are tied to their place in memory, the value built into the exe and the function that reads them: `reverse-engineering/code-analysis/knob-places.js` -> `local/recordings/knob-places.tsv` (game data, not in git). `tools/files_with.js` finds the game's files that hold a word or its hash.
- **`in way 1 put whole 128 at +0x6b4de10`** (frame book, `graphics-layer/src/frame_book/values.rs`; `float` too, several lines at once, `put back` ends it) puts such a value to another one for one way of a trial. The places come from the request; only the game's writable data is touched.
- Measured, ms a frame against the game's own value:
  - moving: light probes a frame 256 -> 128: -0.8 +- 0.5; their unnamed neighbours 64 -> 32: -1.2 +- 1.0; thresholds of shading again as in the exe: -0.9 +- 0.8; the three together only -0.6 +- 0.4, so none is shown to be a gain worth having. Sun shadow cascades 4 -> 3: -0.2 +- 0.8 (nothing, or not the value in use).
  - standing: **`misc.fog.distance_coverage` (range of the clouds, 22,000 m): 8,000 costs +1.93 +- 0.09, 35,000 saves 0.49 +- 0.07, 60,000 saves 0.80 +- 0.07.** No difference seen in small pictures; not looked at in motion, at sunset or from the air. A change of the look: the USER decides.
  - standing, nothing (within 0.2): precision and precision_low of the fog, its threshold, two unnamed fog counts, imposter distance, tessellation, ranges of small lights, softness of the sun's shadow, height shadow samples.
- **Series X or S:** `0x140075140` answers it (device type 6 = S), 68 callers. Nearly all are sizes of memory. What touches the picture: a size times 0.667 (0x1428EF680), a distance halved (0x143774630), and data entries tagged `anaconda` (X), `lockhart` (S) or `any` that the loader drops for the other console (0x14501AD20); no file in common, script or data carries the S tag. The flag 0x14A9438F4 only says that the interface has its own layer.
- **+0x2951ba, the piece of 1.5 ms, is the WATER**, not hair or cloth: 14 passes of the ocean's Fourier transform, waves, foam, shallow water; ~77,900 threadgroups a frame, the same standing or moving. Each program runs once a frame for its own part: nothing doubled.
- **Shader translation, closed as a source of speed** (302 kept dispatches, `prototypes/first-layer/replay.sh`): bounds checks in every program cost 0.7 to 1.9 % (one program 46 %, 0.015 ms); `uniform_first` 0.4 %. Fast maths, fast flush and native 16-bit floats are ON in the host (`shader_options.rs`). New translations do not fit the kept arguments of all programs: compare only new with new.
- Where this leaves the game's compute (~20 to 23 ms): light probes, water, clouds and ray shading were looked into and are real work of the engine. No waste of the layer was found in them. What is left is ours (next section); and settings that change the look.

## 25 Dec: what building ray structures costs at most (run 106, trial of 4 ways every 40 frames)
- For the trial only (code gone again): way 1 left a top level as it stood while it names the same bottom levels, way 2 left every refit of a bottom level out, way 3 both. GPU ms a frame against way 0:
  - standing: -0.38 +- 0.31, -0.63 +- 0.25, -1.10 +- 0.22. Moving: -0.68 +- 0.30, -0.86 +- 0.35, -0.72 +- 0.34. The gap between frames moves less: -0.9 standing, -0.5 to -0.8 moving.
- **So all of that work together is worth 0.5 to 1.1 ms, and it cannot be left out:** without it moving things stand still in reflections. The 1.4 ms of the time stamps counts work that runs beside. Not covered: new bottom levels and compactions. Ray structures as a source of speed: closed, unless the refits can be made cheaper each.
- **A crash, once (run 105), while `load road-day` ran:** a copy in `ucrtbase` read 0x7fcc013000, not mapped. Registers: r9 0x7fcbe64000 and r10 0x1b0000 look like a block whose last 4 KB were gone (guess), rdi 0x1000. No trial was on; the trial's bookkeeping (a map of names) was in the build. Not in any other kept log; the same build ran the whole route in run 106. Who copies is not known: the trace of the crash has no caller. Next time: look first at who reads that block.
- `want.sh` wants the folder as `data/<name>` or its whole path, not `local/recordings/<name>`.

## 25 Dec: a copy of ours that did nothing, gone (runs 107 and 108)
- Metal lets no program write a depth texture, so a dispatch writes a texture of numbers, with the plane copied in before and back after. `CS_DepthUpscale` (+0x25f4468, 2304x1440, once a frame) is the only writer of its texture: the copy in brought what already stood there.
- **Now left out where nothing but such dispatches ever wrote the depth texture** (`live/written_depth_planes.rs`): no program is recognised; a target of a pass, a clear, any copy, or a second view with numbers ends it for good. GPU a frame, old against new in one run: standing **-0.26 +- 0.04 ms**; moving 0.0 +- 0.4, so not seen there. Picture sound, no GPU errors.
- Left: the copy back of the same texture, ~0.3 ms (run 107: both copies out -0.57 +- 0.08). Not provably needless: a pass after it may read the depth. A way: show the numbers at its read views, or write the depth by a draw instead of two copies through a buffer. The other two dispatches a frame (`CS_GenerateMaterialMasks`, `CS_MaterialTilesInitial`) are on the scene's depth, which passes write: their copies are needed; the ones into depth planes together at most ~0.15 ms.
- Wind (+0x5321859, ~1.1 ms) is a fluid simulation in 3D (advection, projection, wakes of vehicles), its iterations wait for each other: real work.

## 25 Dec: 1280x800 against 1344x840 (runs 109 and 110)
- `WINMAC_RENDER_SIZE=1280x800 zsh run/tools/start.sh <run>`, then `tools/size.sh <run>`. Only this size was tried: others are not on record as safe for the GPU.
- **Moving, middle GPU ms: 39.8 at 1280x800; at 1344x840 six runs gave 41.0, 41.2, 42.0, 41.0, 41.8, 42.9.** So 9 % fewer pixels save ~1.8 ms (1.2 to 3.1; one run of the small size). By that slope about 20 of the 42 ms follow the pixels, and 30 fps while moving (-8 ms) needs ~40 % fewer, around 1024x640. An estimate from one step, not measured.
- **STANDING NUMBERS OF TWO RUNS CANNOT BE COMPARED:** after `load road-day` the view differs from run to run (listed standing frames: 1,542 to 5,559 draws). Run 109's 33.4 ms against 40.0 was another view, no gain. Trials inside one run are not touched by this. `tools/two_runs_by_place.js <run> <run> at-` compares places on the route.
- The dearest translated programs were read as DXIL (scratch copy of the translator with a layout string LLVM 23 takes): mostly float maths, no bloat of the translation found by eye and by counting kinds of instructions.

## 25 Dec: the heavy flush only behind dispatches that wrote a buffer (run 111): closed
- Of ~600 waits a moving frame between dispatches of one list, ~240 stand (by share of programs) behind programs that write textures alone, whose textures never share memory: there `Device` is enough. 396 of 905 programs of the route, read from their DXIL (no buffer store, no atomic).
- Trial of 3 ways, GPU ms: those waits light **-0.07 +- 0.03 standing, +0.1 +- 0.3 moving**; all waits light (wrong, for the ceiling) -0.48 +- 0.06 and -0.6 +- 0.4. So the cost lies behind the waits that need the flush. Not built.
- Our own work by kind, run 110, moving, time stamps (they count what runs beside): ray structures ~1.7 ms, copies ~1.2 in ~48 pieces, clears of their own ~0.3.

## 25 Dec: the crash of run 105 (loading `road-day`): read, guarded; not seen again, so not proven by a repeat
- **What it was.** The process is ARM64EC, so the registers of the report are ARM ones: a copy of 16 bytes (one block of a compressed texture), from byte 0x1af000 of a texture at 0x7fcbe64000, whose level ends at 0x1b0000. It is `untile_level` on a hand of the bringing thread. (The earlier note "caller unknown" is answered; it was the layer.)
- **The memory went during the read.** The same 64 KiB had just been read (three blocks before it in the same row; that the level lies in blocks of 4 KiB is inferred from the address), and Windows calls the address free: a whole reservation was released, not a page unmapped.
- **Why nothing held it.** The layer waited only at the calls that name the texture (swap-in, drop, giving back). Memory released without its textures given back passed by. WHICH release of the game that is was not caught: two trials of ten to twelve jumps saw none (1.34 million levels read: none past the bytes the game counts, no holes).
- **Now:** `memory_is_taken_away`, told by the host before the pages go, waits for reads of those bytes and untiles what is noted in them first. Every note keeps the bytes it lies in. Two tests. Runs 115 to 117: 17 jumps and two routes, no crash, route 40.96 ms GPU as before.

## 25 Dec: the moving route gets slower after about six minutes of play (runs 115, 117 to 119)
- GPU ms, middle of 800 frames, on the route: fresh game 41.8 and 41.6 (117), 42.3 and 41.0 (119, started on a Mac still warm); after ~260 s in the world 52.7, 50.5, 47.9 (115, with 17 jumps) and 46.7, 50.4, 47.7 (118, standing still instead). So the jumps are not the cause.
- **Little stays:** the same game back at the start spot: 43.3, 42.2, 42.2 against 40.8 before.
- Work of a fixed size is slower too (118 against 117: upscale 1.12x, +0x357d567 1.28x, +0x2951ba 1.16x): it looks like a lower clock of the GPU (heat or the shared power budget). LIKELY, NOT PROVEN: the clock was not read (`powermetrics` needs the password).
- **For every comparison:** the route within the first ~3 minutes of a game, or by trial inside one run.

## 25 Dec: the last four dear compute places, and a trap in the listings
- +0x56bba (1.68 ms in 13 pieces: effects, sky and light tables, mip chains), +0x1102807 (1.35: page table and scheduling of a cached radiance, water), +0xad5bed (1.34: alpha and sky cache gather, traced shadows), +0x356faaf (1.00: final gather, screen probes). Run 117, middle of 16 frames. By their programs' names and counts of work: work of the picture; no empty or doubled piece seen. Looked at in the listings only; their code was not read.
- **Trap:** a LISTED frame takes 5 to 35 ms longer than its neighbours, and the GPU's standing still then shows as a long piece, often an empty render pass of ours (at-0900 of run 117: a clear of 32 x 16 "of 16.2 ms"). Ordinary frames beside it: 41 to 43 ms. So "render ours" and "compute ours" of `two_runs_by_place.js`, and its "busy", are not to be trusted; the middle GPU ms of `.frames` is.
- **Joining our copy-only pieces: closed by reckoning, no trial.** 28 a frame (161 KB; 48 bytes to 32 KB each), one mostly 0.001 to 0.003 ms on the GPU (at-0900 of run 117); their middle sum of 0.88 ms over 32 listed frames comes from a few stretched ones (the trap above). All gaps between the 308 pieces of that frame: 0.8 ms, so 28 fewer pieces are worth about 0.1 ms.
- **A time for every program inside a piece is still missing** (run 103's stamps were withdrawn), so nobody can say which program of +0x1102807 or +0xad5bed is the dear one. Read by names only: ray binning, shader binning, screen probes; distant and cascade shadows, irradiance cache.

## 25 Dec: a time for every compute command that can be trusted (runs 120, 121)
- **`SEAMS_TIME_INSIDE=<place or all>` works again.** The old stamps were written inside an encoder and mostly never came (0 when resolved: the jumps of run 103). Now every command of a timed piece has an encoder of its own with a stamp between: 37,521 stamps, none impossible. A boundary costs up to ~20 us and nothing runs side by side, so small commands are told too long: `tools/dear_programs.js` counts single dispatches from 60 us on, less 20 (join the listings into `<run>/b9` first).
- **The dear ones** (moving, middle of 16 frames, ms): clouds CS_Gather_Classified_10 2.43 and _8 0.70; CS_ShadowRenderTiledCascades 1.01; CS_ApplyCombinedDeferred 0.43; reflective probes, final gather 0.32 each. CS_ComputeImposterTransform 1.43 in 12 and CS_ZeroOperation 1.04 in 9 are inflated by the boundaries (all of +0x56bba's matrix work is 0.3 ms untimed). Behind the clouds the game's compute is a long tail.
- **Dispatches by a record of nothing are free:** ~950 a frame go by a record; 1,200 empty ones with the program changed each time add 0.1 ms (`prototypes/metal-experiments/empty-dispatches.m`). No need for an indirect command buffer.
- **Two more settings of the clouds, standing:** `misc.fog.transmittance_threshold` 0.001 -> 0.01 +0.09 +- 0.06, 0.3 -0.09 +- 0.06; `misc.fog.precision` 0.5 -> 0.3 +0.12 +- 0.13, 0.7 +0.17 +- 0.19, 4 -0.03 +- 0.05: nothing, closed. In the same run `distance_coverage` 60,000 gave -0.51 +- 0.06 (0.80 before), so the way of putting values works.
- **Traps:** values and the trial are two requests, one behind the other; sent as one, no value is put. And a moving trial of 4 ways in which NOTHING differed still told -0.33 +- 0.57, -0.43 +- 0.47 and -1.01 +- 0.51: moving, only more than ~1.5 ms counts from one flight.

### The cloud program taken apart (ce30cb330ef34306, kept dispatch of `local/code-analysis/street1`, 320 groups, 0.80 ms)
- **Not worth writing by hand: ~0.1 ms a frame at best**, against the 1.5 ms once hoped for. Each of its 59 texture reads made a constant in turn: the dearest real one is 8 %, the rest 3 to 8 % each (pixel list, depth and density reads give more, but only because the march ends early). No single place to attack.
- Whole-program changes that keep the picture: `uniform_first` nothing; index clamps left out -2.6 % (they guard memory: stay); looser multiply-add ~0; loads marked unchanging +0.3 to -4.7 % (noise); all together -3 to -7 %.
- How: `L4_SAVE=<file>` and `L4_LIBS=a,b,..` of `prototypes/first-layer/replay.sh`; `prototypes/first-layer/withroot.js` gives a new translation the input list of the kept one, so new ones run on old recordings.
- 25 Dec, ~12:00: 16 agents look at one idea each; brief, rules and reports in `local/code-analysis/swarm/` (not in git).

## 25 Dec, afternoon: ready-made compute programs, and what the 16 agents found (runs 122 to 138)
- **WORKS: 21 compute programs of our own making, -1.67 +- 0.06 ms standing, -2.10 +- 0.45 moving** (run 134, four ways in turns; the set was the same 21). `graphics-layer/src/pipelines/ready_made.rs` puts them in by the digest of the translated library, from `local/live-game/ready-made` (`SEAMS_READY_MADE`; not in git: made from the game's programs). `tools/ready_made.js` makes them.
  - **Why:** the translation checks the buffer's length at EVERY read (211 checks in the clouds' dearest program). One check a buffer, against its furthest fixed read, more than halves the two cloud programs (1.81 -> 0.79, 0.81 -> 0.43 ms). For others, reading as constant memory helps instead (-10 to -42 %). Both only for buffers the program does not write.
  - **What changes:** nothing past a buffer's end is read, as before; but a buffer SHORTER than the furthest fixed read now gives 0 for all its fixed reads. Checked in the replay: 16 of the 21 gave the same count of right bytes as unchanged (three of them, 2fe0, a53a and 185f, with much of the output unlike the recording both ways: a weak check); 5 differ a little: both cloud programs, ba8d and 81e7 about as much as two unchanged runs differ, the density shadow in 410 of 9.4 million bytes. Counts were compared, not byte for byte.
  - Left out: four that wrote nothing in their recording (7d16, 65de, 3e82, 585e), 5451 (6 bytes differ), 191e (its recording writes nothing).
  - To add more: names into `local/live-game/ready-made/wanted.txt`, one start, then `checkable`, time, check, `write`. 616 of the 952 compute programs seen have no kept dispatch.
- **Closed: the same for draws.** 381 vertex, mesh and pixel programs: 0.0 +- 0.1 standing, 0.3 +- 0.4 moving. Taken out again (`local/code-analysis/swarm/twins` has the patch that switches pipelines by way).
- **Textures sharper sooner, now on from the start** (`tex soon 3` of the scene mod; `tex soon 0` ends it): for a texture that grows, asked to shown in the middle 214 -> 67 ms (off first, run 122) and 208 -> 88 (on first, run 138). No wrong texture in the pictures of two runs.
- **Copy back of depth nobody reads is left out** (run 122: 21,932 copies less). Names of ray structures outlive an older record: refused updates 0.9 -> 0.17 %.
- **The slowdown after ~3 minutes is HEAT, proven** (run 122, `clocks.txt` of every run): the limiter starts ~3 min after full load, GPU 12.7 -> 11.3 W, and the CPU slows as well. No setting lifts it on this Mac.
- **Settings of the game, standing:** none clearly above 0.25 ms (2 probes a tile -0.23 +- 0.08; wind of 5 steps -0.42 +- 0.28; light probes of 128 -0.37 +- 0.27; shadows, specular, lod fade nothing).
- **Smaller picture (the user's decision):** 1216x760 about -3.5 ms, 1152x720 about -5.1, reckoned. Never a height that is a multiple of 64 together with 1024x640.
- **Traps:** `load` answers only once the world has settled: `tools/load.sh` waits for the position. After it the camera stays in whichever opening shot the game chose (bay 39 ms, petrol station 33.5): standing runs CANNOT be compared with each other, only ways in turns within one. `1c` must check first and turn to constant memory second.
- **Open, seen once each:** run 132 ended while loading, see below. Run 137 (no ready-made programs): the picture nearly white ~20 s after the route. Runs 124 and 126: the lower half of the shirt missing; whole in 137 and 138, the latter with the same programs as 126.
- **Sun shadow shader (191e.., ~1 ms): closed.** The agent on it hung and was stopped; its variants timed afterwards: the "15 % faster" one only lacks the 97 atomics our recording adds, which the game's program never had. One check a buffer gives 1.5 %. The engine draws all four cascades every frame in play (mask 0x1484DE7DA; only the cutscene light track 0x144C875C0 leaves some out), ~0.95 ms.
- **The dearest programs are covered** (list of run 120 against the replay times): of those of 0.2 ms and more that have a recording and something to change, only the two cloud ones gain over 3 % from fewer checks; shadows, combined deferred, projection, screen probes, final gather gain 0 to 2 %. Without a recording, so untested: cabb.., 3cf3.., CS_MaterialTilesInitial, CS_GenerateMaterialMasks and the matrix programs (Place*, VecMatMul, SliceCopy; that network is ~0.2 ms by the earlier count, the single times are blown up by the stamps).
- **Skipping identical top levels, measured in turns (run 140):** 0.08 +- 0.06 ms standing, 0.2 +- 0.3 moving. Right, but next to nothing.
- **29 more cloud programs** (all 32 of CS_Gather_Classified, for other views and weather) are in with one check a buffer: they read the same 11 buffers and none further than the three that were checked. Not timed, their scenes were not met. Eight loop-free programs without a recording: 0.0 +- 0.1, left out. Programs WITH loops and without a recording are not tried: a count that becomes 0 could hang the GPU.
- **The crash of run 132:** the registers, read as ARM ones, are our untiling of a flat texture with blocks of 8 bytes at 0x8290260000. That is a heap the game fills page by page (`map_alias`); the page read, 0x8290280000, was never filled in the whole run. So nothing went away under the read: it read what was never there. The bytes the game counts for the texture were asked only for layers and volumes; now for every streamed texture (`described.rs`). Run 141: five loads and the route, 153,048 textures made, no flat one refused, no crash. NOT PROVEN: that the count was too short in that very moment was not recorded. If it comes again with the count right, ask the page itself. Whether run 105 was the same is open.
- **Pipeline settings of macOS 27: closed.** `forwardProgressUsage`: Metal itself picks "weak" for 951 of 952 compute programs. `contentionRelief` none against automatic: 0.000 ms over 49 programs with atomics (1.12 ms together). The multiple-of-the-SIMD-width promise says nothing beyond the exact group size the layer already gives.
- **Where our own CPU time goes** (runs 143, 144; `tools/sampled.js` names the functions in a `sample` of the game: finds the module's place from the calls, the names from the `.pdb`). Recording threads (`Subrender`) are busy about half the time while moving; some 57 of 182 busy samples lie under our `draw`, 26 under `dispatch`, spread thin with no single dear function.
- **Giving back a streamed texture went through the record of every streamed texture** (`records.retain`): 10 of 58 busy samples of the game's releasing thread, with the shared lock held. Now found by texture (`records_of_views.rs`): 0 of 58 in the same flight. Saves CPU, not frame time in a fresh game, where the GPU is the limit.
- **Runs 122 to 145 were flown with the game's window covered** by another one: `screen.csv` has no time in it, macOS showed none of the pictures. Turns within one run stay good; against runs up to 121 they are not. The route seen (run 146): 38.1 ms, GPU 37.6, against 37.3 / 36.9 covered (run 142), one flight each. On the screen from picture to picture: 41.1 ms (run 119), 37.2 (run 146); run 146 had 7 % fewer draws. `route.sh` now says when the game is covered.
- **"Late frames" of 60 to 80 ms are mostly late SHOWS of the CPU**, a short one follows; on the screen 99 of 100 pictures come within 50 to 58 ms on fresh runs (119, 121, 146, 147; 75 on the hot run 118).
- **Made frames stood 25 ms whatever the pace**: half the pace (18 ms) was asked for as it is and the 120 Hz display rounds up, so the picture before stood for 8 only (46 % of the made frames in run 146). Now asked for in whole steps, the nearest (`metal4_screen.m`). Unevenness between before and after 12.0 -> 4.2 ms (runs 146, 147), 2+2 steps for 55 % instead of 3. The rest is mostly 3+2, which a frame of 37 to 41 ms cannot avoid. The rate is that of the main display.
- **The four dear programs without a recording: left.** The recorder for `prototypes/first-layer/replay.mm` (23 Dec) sat in the graphics part of WinMac that is gone. They take ~1.5 ms together; of the 21 replaced programs the clouds gave nearly all of the gain, so ~0.1 ms is guessed here. Only worth a recorder of our own if it is needed for more than this.
- **Engine settings in turns, standing at road-day (run 148, 15 blocks of 60 frames each):** wind pressure steps 10 -> 5 (`whole 5 at +0x9ff0160`) -0.19 +- 0.05 ms GPU; tessellation of Series S -0.06 +- 0.06; light probes 128 (`+0x6b4de0c`, `+0x6b4de10`) -0.04 +- 0.05. The last two are closed. Wind is a coarser simulation: the user's choice, off.
- **Whether a commit ended in an error is told by `tools/errors.sh <run folder>`.** `grep 'GPU error' layer.txt`, used until run 147, could never find one. Read again by the counter: runs 118 to 148 have none.
- **Drawables are only drawn into now (`framebufferOnly`, `library_window.m`).** Wine turns it off, and Metal then keeps no compression for them. Measured apart, a texture of 2400x1448: drawing it 0.110 -> 0.047 ms, reading it 0.099 -> 0.044. Two drawables a frame: ~0.2 ms RECKONED, not seen on the route (run 149: 37.84 ms with 4,249 draws; runs 146 and 147: 38.11 and 37.15), where single flights differ by ~1 ms. Picture sound, no errors.
- **What costs a texture its compression on the M6** (allocated size): `PixelFormatView` and `ShaderAtomic`, in every colour format; `ShaderWrite` does not. Of our targets only R32Uint ones that programs write carry them, and the game reads many of those as RGB9E5: needed, nothing to win.
- **Closed, 25 Dec, 15:00:**
  - *Less CPU against the heat.* Busy samples of run 143: ours 129, the game's code 501 (what the system shows as busy, `iokit` and `read`, are mostly threads that wait; read from the stacks, not proven). Ours is a fifth at most, spread thin: nothing to cut that would cool the Mac.
  - *Depth with stencil without `PixelFormatView`.* Metal's checks refuse the view of the stencil without it, and it costs a depth texture nothing: same size, 0.028 / 0.027 ms to draw, 0.042 / 0.042 to read.
  - *Copies.* Run 149, moving, middles: between textures 0.39 ms in 12, buffer and texture 0.26 in 8, buffers 0.09 in 29. Those between textures looked at are the game's own, 256 to 512 wide, 0.002 to 0.025 ms each but for one now and then that shows a wait.

## 25 Dec, afternoon: runs 152 to 154, upstream's shader passes, work shaped for Apple
- **Frame limit:** the game's own setting, 30 by default; `WINMAC_FRAME_RATE=60` in front of `start.sh` lifts it for one start.
- **Heat:** the user's fan curve held 6000 of about 8000 rpm, last night included. In run 152 the GPU was slowed from ~6.5 minutes on.
- **Run 153, upstream's clean-up passes 64 and 128 (branch `shader-upstream` of winmac-strip: cc2a2d1, 36ce671, cf3200d): GPU timeout after 2 minutes**, not hot, in the commit of +0x1109ad4, +0x28ea094, +0x28e9902, +0x28e9392 and the upscale. Runs 33 and 34 ended in the same commit without them. Run 154 on the older translation: 17 minutes, no error. A suspect, NOT proven. Not in the play build. Fast maths of 18-20 Dec was already ours and on.
- **Run 154 was closed by `guard.sh`, not by the game:** wired 22.7 -> 26.7 GB within 5 s. The game stood still at 22.7; the spikes of 3 to 4 GB for seconds (15:49:12-17, 15:49:43, 15:52:43, 15:53:13) fall together with log lines of the user's dictation app. By time only, its memory was not measured. The guard now closes after 8 looks above 26 GB, or at once above 27.5.
- **Sorting of rays: closed** (`local/code-analysis/apple-shape/rays/NOTES.md`). All of it 0.06 to 0.18 ms (run 120). The engine's ways without it need programs we cannot run or another picture. Resolves are different programs and lie side by side already.
- **One length check a buffer, from the translator: possible, not built** (`local/code-analysis/apple-shape/reads/NOTES.md`). The checks come from converter flag bit 0, which `converter.m` passes for every program. Way: the translator makes its own guard for each buffer (furthest fixed read against the length, else the null view) and says so, and the host drops the flag for that program alone. Worth it for ~41 programs, 32 of them clouds: it replaces `ready_made.js`, `ready_made.rs` and the folder. A program with a dynamic read must guard that too. Settled by the kept cloud dispatch: 1.81 ms now, ~0.8 expected.
- **Waves of 64 in halves: OPEN AGAIN, the test below was wrong (the user doubted it)** (`local/code-analysis/apple-shape/waves/NOTES.md`). 1,531 of 2,682 compute containers are 32 already, clouds and most ray programs among them. 90 programs a frame hand values between halves, ~2.5 ms of whole programs by halved stamps. The dearest, the sun shadows 191ecaed66eea3b1, without 24 of its 30 barriers: **1.182 ms against 1.113, 6 % SLOWER** (30 times each in turns, kept dispatch). One program, one dispatch; the smaller ones were not timed. Its variant without the recorder's atomics (0.940) is no gain, the game never had them.
- **The freeze (runs 33, 34, 153), a candidate, NOT shown:** the two compute programs of +0x28e9902 are depth of field, CS_PrefilterBoundaryColor and CS_MainBlur (03c01507703d7449). Both plain, no barrier: pass 128 cannot touch them, pass 64 does touch MainBlur. MainBlur has two nested loops to the tile's largest radius, ended only by the translator's 16,384 rounds each. Read in the console code: the step is max(4, radius / 3.5), so a large radius ends after a few rounds; NaN does not pass the test in front (8 < radius) on the console; an INFINITE radius never ends, there too. So: where would an infinite radius come from in ours? The build of run 153 had the fix cf3200d. To settle: the radius texture's largest value just before a timeout. The counters of nested loops also multiply: 16,384 x 16,384 rounds are no protection.
- **The blur's radius, followed back (25 Dec, 16:40).** It comes from CS_DOF2TileClassificationDownsample8x8 (291822a279c07067), then 6aa0d2e1c65940f3, 2b17036bf3a1d615, f8a6133bfedc5759 in the same piece +0x28e9ae7. The first clamps what it finds to +-23, so its maths cannot give an infinite radius: that would have to be a value never written, or written over. NOT SHOWN which, or that the radius was infinite at all.
- **Upstream's passes on these four, one by one** (`local/recordings/passes`, not in git: `translate_one <container> <31|95|159|223> <out>`): pass 64 leaves two undefined joins in 291822a279c07067, pass 128 takes 2 of 10 barriers out of 2b17036bf3a1d615 and f8a6133bfedc5759. On the kept dispatch (work/keep7) 291822a279c07067 writes all 17,808 bytes right with every set. 2b17036bf3a1d615 writes its list in another order each run, the old translation too, so its bytes tell nothing; the dispatch of f8a6133bfedc5759 writes nothing. **Neither cleared nor convicted.** Missing: a recording with strong depth of field.
- **Why the test of the sun shadows was wrong:** x-nobar only left the waits out and kept what they guard: every half stores its ballot in `@lockstep`, all eight slots are read and joined. Without the wait a thread reads old ballots and goes into work nobody needs, or past work it needs. Its 1.182 ms says nothing about the cost of the waits.
- **What the votes really do:** the program has groups of 16 x 16, so a vote binds 256 threads, where the console's wave is 64: one lane that needs a part takes 256 through it. 11 votes; none is needed by the console's code.
- **The right variant** (`local/code-analysis/swarm/shadows/half`, not in git): 10 votes by the half itself, the outermost still the group's, the two swaps inside (@exchange4, 5: "is one of my 64 at an edge") by the half too, so NOT exact there. 8 waits left, none behind an own vote (`cfg.js`). `half/time.sh` compares what it writes, then the times; needs the game closed. It shows the most there is to gain, not a finished change.
- **25 Dec, 16:37: our own host goes on (the user's word: "i really want to get rid of winmac").** The host's agent works on branch `host`: merge main, the stop at 0x142237178, records of every end, then saves and XMA. Starts are made by the coordinator, never beside another game. In parallel, branch `votes-by-half` in winmac-strip: votes of a thread group decided by the narrowest set of threads that is right.
- **Our host, second start (25 Dec, 17:14):** past the first pack. The stop at 0x142237178 came from the missing drive `G:` (the game opens `G:/appdata0.rpf`). New stop after 1.3 s: XGCreateTextureComputer refuses a volume, the game does not check it, fault at 0x1416f71fb. Device and window are made, 44 programs converted. The game's crash reporter tries to send after a fault: the sandbox's closed network stops it, keep it closed. Saves (a copy) and XMA (fork of xma-rs, equal to FFmpeg within 2.4e-7 on 10 streams) are built, not yet run in the game. Next: volumes, unchecked refusals up to the menu, keys as a controller.
- **Votes by half, built and measured (25 Dec, 18:00; branch `votes-by-half` in winmac-strip, 80784fe, NOT in the play build):** all 19,056 kept containers translated old and new. 4 votes of 557 can go to the half, none of 191e: its votes stand round two real decisions of 64 lanes, and a swap needs the group's barrier. 191e: 1.114 -> 1.078 ms, from the head alone (30 -> 27 waits). The most there is, with the inexact x-half: 1.113 -> 0.982 ms (-0.13). 19 more programs lose 2-3 waits. 23 programs change, no barrier behind a vote by a half, 428 tests pass, no GPU error. Output equal by the replay's count of wrong bytes, not by a byte dump.
- **So waves of 64 in halves are no big lever:** 12 % of the sun shadows at best, and that not exact. Take the branch along with the next change of the translator, after a comparison byte for byte; no launch for it alone. The cut at the meeting (NOTES.md, 7) is not worth building before another program shows more.
- **Our host, third start (25 Dec, 17:26):** past the volumes, 224 programs, first present reached, no GPU commit yet. Stop 1 at 0x144fb0bd7: MONITORX (0f 01 fa), then MWAITX at 0x144fb0c00, in present's wait; the emulator lacks these Zen 2 instructions (candidates also CLZERO, RDPRU). Stop 2 at 0x140f2cc4b: XMemMapPhysicalPagesScatter refused for three pages numbered 0; cause open, perhaps only a consequence. Keys work as a controller (Enter/Backspace = A/B), untested in the window.
- **Our host, fourth start (25 Dec, 17:32): THE FIRST PICTURE.** The game stands at "ACCOUNT PICKER (Y) PLAYER (A)", about 30 a second, over 2,900 frames, all commits run, no GPU error, wired about 20 GB. MONITORX/MWAITX are replaced at load; page word 0 in XMemMapPhysicalPagesScatter means an empty address. Open: Enter reaches the window (WM_KEYDOWN seen) but the game does not go on; the background is plain dark.
- **Our host, fifth start (25 Dec, 17:40): the A press works, the intro video plays.** The controller had left supportedInput (0x68) empty, and 1402990a0 lists only gamepads. Stop after 13 s at 0x14027d954 on the main thread (reads 0xbc3d0032); before it 19 reads refused ("the game was given no such page, or has freed it"): likely the cause, not shown. Next: those reads, then keys and mouse as on the host before (defaults of controls.ini; the mouse 1:1 on the camera).
- **The shape of the picture (the user's word, 25 Dec):** 16:9 with bars is the default now (`start.sh <name>`, or `--cinema`): the game's own mode 2560x1440 from 1344x756, without the size patches of 16:10. `--full` is 2304x1440 from 1344x840 as before (118 patches). Not comparable with earlier runs in ms: 10 % fewer pixels drawn, 11 % more put out. Our own host shows 16:9 by nature; a full mode there would need patches of its own, only if asked for.
- **Our host, sixth start (25 Dec, 17:47):** reads are looked at on submit now (the game writes the page words after the read is queued): none refused any more. Same fault at 0x14027d954: the processor reads 16-bit vertex numbers at 0xbc3d6052, an address that seems to have lost its upper half. Certain mistake beside it: our XMemVirtualAlloc ignores its 4th word (bit 2 = below 4 GiB; bits 12-14 = limit); whether it makes the fault is NOT shown.
- **How we go faster (the user's question, 25 Dec):** the coordinator reads WinMac and answers questions on behaviour at once; the host's writer still reads none of its code.
- **Our host, seventh start (25 Dec, 17:53): INTO LOADING, the drawn loading picture is shown.** The fault at 0x14027d954 was a missing method of the texture computer (+0x30, a texel's offset): the game took its error code for an offset; no address had lost its upper half. 820 frames, about 33 s. New stop on a thread of ours: the layer copies a texture's bytes from the tiled heap where no page is shown. On the host before, such a reservation is readable and reads as zeros.
- **Later, once the game reaches the world on our host (the user's word, 25 Dec):** rename the host's module `runtime` to `xbox_system` (it is xgameruntime.dll: users, store, network, tasks). `audio` stays a module of its own.
- **The host's writer may read WinMac's source (the user's word, 25 Dec, 18:00: "Can you not give it instruction to look itself?").** This replaces the clean-room rule in docs/goal.md for `xbox-host/`. Reading only: our own code and structure, no ported code, no workarounds. The host is therefore no longer clean room in the strict sense.
- **Our host, eighth start (25 Dec, 18:04): a step back.** With readable reservations (a69048e2) the first XMemMapPhysicalPages of the run never returns; after about 30 s the game's own watchdog ends it (142215c35 writes to address 0 on purpose). Cause inside our mapping, open. A stop at 142215c35 means: look at the main thread.
- **Our host, ninth start (25 Dec, 18:12, 06878aa7): IN THE WORLD.** The hang was our measuring code (mincore wrote four times the bytes, Wine's page size is 4 KiB). The user saw Jason's house appear block by block. Measured while it did: 189 new program files in 10 s (about 2,000 in the run's first two minutes, 8,406 were there before), MTLCompilerService 117 to 274 % CPU, 40 frames in 10 s; disk about 55 to 68 MB/s in pieces of about 25 KB; swap 14.0 of 14.3 GB used, but only about 4 MB/s swapped in. So programs made on demand are the likeliest cause; the reads are not measured yet. The host has no making of all programs ahead, which the WinMac way has. A mirror in a cutscene was black: not looked into.
- **Why our host is a slide show and full of memory (25 Dec, 18:17): it draws at 2560x1440, not 1344x756, 3.6 times the pixels.** Shown by the layer's own counts: the same textures take 88473600 bytes against 24385536 in run156. Targets 4.08 GB against 2.25 GB; streamed textures alike (9.34 / 9.27 GB). Wired 24.5 to 24.9 GB against a middle of 22.4 GB on WinMac. No MetalFX, no frames in between either: only WinMac's start sets them. 37 frames in 10 s in the ninth start, 40 in 6 s in the tenth, while programs are still made. The panel is on through `xbox-host/target/game/run/settings.toml`. Order: drawn size with upscaler, programs ahead of time, measurements.
- **The host may be rewritten from WinMac's code (the user's word, 25 Dec, 18:20: "It should quickly reference WinMac code and just rewrite it in our clean structure").** Its solutions, addresses, patterns and constants may be taken, in our modules and conventions, without what this game does not need. Parts of the host are thus under WinMac's GPL if it is ever given away. Replaces both earlier rules.
- **Shaders ahead of time for our host (25 Dec, 18:27): `xbox-host/ahead`.** Reads the game's shader database and converts everything into the host's own folder: 21,751 parts, 14,382 were there from playing (the names agree), 7,365 converted in 18 s, 4 refused (Apple's converter crashes on them). Not covered: vertex programs that draw rectangles, and Metal's own compilation of pipelines. Whether loading is smoother is not seen yet.
- Eleventh start refused by the host itself: the pattern for the video settings stands five times in the game's code. The right one is 141d7138b -> 1422434a0.
- **Our host, thirteenth start (25 Dec, 18:33): runs with the drawn size 1344x756, WinMac's launch settings and the shaders made ahead by the launcher.** Targets 2.26 GB instead of 4.08. The changes to the game's code come after the layer: before it, the layer did not recognise `device_start` (start 12). In the world not measured yet.
- **Why the world stands at 2 to 5 fps on our host (25 Dec, 18:50, run of 18:43): most likely our Opus decoding.** GPU 8 % busy, 1.4 cores, all shaders made, no swapping. The game's sound thread spends 14.6 of 14.8 s inside XApuEnqueueCommand, 6.6 ms a command, in the crate opus-decoder 0.1.1, which computes sine and cosine inside its transform. Shown by a sample and calls.txt. That the frames wait for this thread is not shown. Fix under way: opus-pure (as WinMac), decoding on a thread of ours.
- **The slide show on our host was the Opus decoder (25 Dec, 18:55, run host14):** with opus-pure on a thread of its own 20 to 25 fps in the world instead of 2 to 5. Speech packets take 19 us each.
- **Menus too large, repaired (menus.rs, 8e300c42):** the game lays out for 3840x2160; places from WinMac's virtual_ui.rs, found by pattern.
- **VISE menu on our host (trainer.rs, 8e300c42):** `trainer = "<folder>"` in the run folder's settings.toml; a copy in `local/live-game/trainer` is used. Its log says it runs and draws. Its mission skip (flow) is off: our hook stands where it looks for the game's own code.
- **Memory, 58,006 Metal pipelines at the title screen (afe43396):** the game asks for all, all runs together drew with 2,215. Now made ahead only if drawn before (or compute), else in the first draw. Title screen: 806 pipelines, footprint 15.2 -> 13.4 GB, malloc 1.9 -> 0.12 GB. In the world soon after loading: 19 GB by `top` against 24 GB minutes into the run before (not the same moment); wired 22.0 GB against 23 to 23.7.
- **What the rest is (title screen, vmmap):** the layer wires 10.7 GB of the game's own memory (4.7 GB of commits, one of them 3.0 GB, and 6.0 GB of its physical pages), because a whole block becomes resident with the first byte the GPU is given; our own textures and buffers 2.6 GB. Leads: (1) targets share no memory (owed since seams110: 1,562 against 552 MiB); (2) pages the game set aside for its targets and for texture levels we have untiled are wired and perhaps never read: count them; (3) residency in smaller pieces.
- **Keys instead of Xbox buttons in the pictures:** with the host agent, from WinMac's prompts.rs.
- **Run host17 (25 Dec, 19:33): menu size and key pictures confirmed by the user. Crash right after VISE's teleport to a waypoint:** thread 0150 went to 0x10000000145cb, which is a code pointer read 2 bytes too far (0x145cb....). Not shown whether the menu, our host or the layer is the cause. Our report of the first fault is empty: it broke itself on the address.
- **Hitches in host17:** 15 pipelines made in a draw, 388 ms in all. One took 266 ms and is the 275 ms frame at 88.5 s. The other twelve frames over 110 ms (31 to 77 s) had none. No heat limit in any row; at full load the GPU stood at P13 for 99 % of its time.
- **One repository (25 Dec, 19:50):** the host is merged into `main` (from 3242ac0d), and the shader translation lies in `shader-translator` itself instead of being fetched from `winmac-strip` (commit cddd179, byte for byte). Not yet built from the main folder. Still outside: the Wine and FEX builds, the SDK and compiler for arm64ec, Apple's converter, the BCPack tables, the menu in `~/local/trainer/menu`, all game data.
- **New folder structure (25 Dec, 19:55):** see `README.md`. Tags `before-restructure-20261225` and `before-move-20261225` are the way back; the move itself is one commit of pure renames. Crates: `seams` is `graphics-layer`, `seams-metal4` is `graphics-layer-metal`, the module `runtime` is `xbox_system`. One workspace, one `Cargo.lock`. WinMac (`winmac-strip`) can no longer be built against this tree; for that, check out a tag. The old WinMac start (`tools/start.sh`) is not mended.
- **Run host18 (25 Dec):** 19.1 fps, 1 % low 5.2, 5.63 % of the frames over 75 ms; 153 pipelines made in a draw, 2.7 s in all. Three of 48 long frames were mostly these, but with 2.6 of 8.8 s and the worst (782 ms). So the GPU code of the pipelines ahead of time is worth it.
- **Every pipeline is built once, before the player plays (25 Dec, 20:30, not yet seen in the game).** Metal 4 archives in `own/finished/<GPU>-<macOS>`; measured on 400 compute programs of the game: built 25.7 s, found 0.005 s (middle 80 ms against 0.05, longest 18.9 s against 0.6 ms); macOS keeps nothing for us (`prototypes/metal-experiments/pipeline-archive.m`). `shader_conversion/built_ahead.rs` has the account. Until all are built no button reaches the game. To look at in the first run: how long it takes, the size on the disk, the memory meanwhile, `own/made_in_a_draw.txt` after it.
- **Cleared (25 Dec):** all clones of WinMac, MacBox and larp, our finished work trees, all shader caches, `own/programs` too. Commits and changes that were only there: `local/archive/old-projects` (git bundles, without what their remotes have); save games: `local/archive/saves`; Wine, compilers, converter: `local/toolchain`. The sources and patches of Wine and FEX are not kept.
- **Folders (25 Dec, 21:10):** the LZ4 packs lie in the game folder now (`GTA6 Xbox Own Dump/light-packs`), the VISE menu with its source in `local/trainer`. `~/macbox-local` is deleted; its save games are in `local/archive/saves`, our own two projects (scene, pipeline) and all notes in `local/archive/macbox-local`.
- **First start, seen in the game (run host19, 25 Dec):** converting 30,824 programs 4 min 20 s, building 22,845 pipelines 6 min (the last 5,000 are the dear ones), 1.1 GB on the disk, wired memory 19 GB meanwhile. `made_in_a_draw.txt` has 2 lines after it, 9.8 and 4.0 ms. The splash with a bar shows both steps now (`launcher/splash-screen`); step 2, over the game's window, is built and not yet seen.
- **A fault at 0x1423cf683 (write to 0) is the game quitting**, not a crash: the player had quit (host19). To do: the reporter should say so.
- **Finished pipelines skip the line (25 Dec, 20:50).** Before, all 60,000 asked for went through it on every start, their files read and thrown away, and the bar called that compiling. Title after 10 s instead of ~35. The bar counts only what is built for the first time.
- **Open: the second batch.** Entering the story the game asks for another ~10,000 kinds; in a first start they are built while the player plays (host20: 5 min of it). All are kept on this Mac now; it returns with a new macOS or a changed translator. Idea: keep the description of every pipeline on the disk and build both batches at the title, or let the asking thread wait while more than a few hundred are unbuilt, so that the loading screen waits as on the console.
- Fullscreen: the player saw it break in host21 (window behind Discord, list still running); at the title of host22 it is right. Not explained.

### Loading threads and slow frames on our host (25 Dec, runs host22 and host23)
- Our reader had a thread for each of the 12 cores; WinMac's DirectStorage workers were 2 of normal priority and 2 below it that help only behind a backlog. Ours are 4 now, all of normal priority (`xbox-host/src/files/reader.rs`).
- The first 4 minutes of play: host22 (12 threads) 20.9 fps, p99 78 ms, 1 % low 6.2, worst 917 ms, 5 frames over 500; host23 (4 threads, fans at full) 22.2 fps, p99 64, 1 % low 13.7, worst 125, none over 500. The user: "much better now was mostly 20 when driving".
- Not proven to be the threads alone: the fans changed too, and host20 (12 threads, 2.8 minutes) had no frame over 500 either. But 4 of the 5 freezes of host22 came before the Mac throttled (from 20:54). Pipelines made in a draw were 35 of 15,400 ms lost there.
- `own/slow_frames.txt`: the stacks of the game's threads while a frame is over 100 ms late. host23 had 3 such frames in play, too few to name a cause.
- Open: a drive of 10 minutes or more; late textures with 4 threads; the reports in `own/` stopped being written in host22 at 20:59 while the game went on; whether the Dock shows the game's name now (given on WM_SHOWWINDOW).

- **Cheaper locks (2026-12-26):** a lock or a small Windows call costs about 25 to 80 ns in our Wine with FEX, 2 to 5 ns in Mast (`local/mast/README.md`). First count how often a frame calls them (SRW, critical section, GetCurrentThreadId); if often, answer them in the host with x86-64 code.

### Static recompilation of the game (parked idea, the user's word, 2026-12-26)
- Size: `.text` 99.9 MB, 298,742 functions in the unwind table, which covers 92.4 MB; 598,282 relocated pointers, 529,045 of them into code. Open: the 7.5 MB outside the table, jump tables, x86's order of memory, exceptions.
- Way: not all at once. ARM64EC lets native and translated functions mix, so the hottest go first, each checked against the original.
- First step: **find the hot functions by samples, not by instrumentation.** `FEX_BLOCKJITNAMING=1` writes `/tmp/perf-<pid>.map`: for each translated block its ARM address, size and the module with the offset of the x86 code. Tried with a small program (`kernels.exe`): right offsets, times within about 9 % of a run without (one run each). Not tried: the game, and `FEX_DISKCACHE` on (translations from the disk may not be named).
- Sampler to build: a native thread of the host reads where the busy threads stand (`thread_get_state`) a few hundred times a second into a buffer; names are looked up after the run. Its cost has to be measured in the game.

### FEX against Apple's translators, and FEX's flags (2026-12-26; small programs, not the game)
- Same Wine for both: the prefix's `Software\Microsoft\Wow64\amd64` = `libcrossarchitecture.dll` takes Apple's CrossArchitecture (in our toolchain, the same file as in CrossOver Preview 27), `xtajit64.dll` takes FEX. Sources and numbers: `local/translators`. The Mac was busy meanwhile (load 6 to 11), so best of a few runs.
- Times native: integers, memory, atomics, AVX2 about alike. Plain floating point FEX 2.0-2.2, Apple 1.07; shuffled FP32 FEX 0.7, Apple 1.16. Rosetta 2 itself 4.6 on AVX2, Apple's new one 1.12.
- **Many functions called through pointers:** FEX with our flags 7.3 (1,000 functions) and 8.8 (20,000) at first, Apple 1.6 and 1.9. FEX's first cache starts small and grows about once a second: after 3.5 s 1.62 and 2.60. With `FEX_DYNAMICL1CACHE=0 FEX_DISABLEL2CACHE=0` 1.6 and 1.7-2.6 from the start; with only the first flag 1.5-3.5 and 2.3-2.6.
- Cost: about 16 to 22 MB more in a program of one thread; with the game's hundred threads up to about 2 GB if all fill theirs, not measured. The launcher turned the second cache off because it is emptied at 2,048 pages of code, and the game has over ten times that.
- NEXT: both flags in the game, one drive each, with memory watched. Then why plain floating point is twice Apple's (`enableafp` changes nothing).
- **In the game with Apple's translator (run apple2, `local/play/apple-test`, build host-next):** it runs once 41 instructions are replaced (`clwb`, `monitorx`, `mwaitx`, `insertq`, `clzero`; `xbox-host/src/instructions.rs`). User: worse than FEX when driving, drops to 16. By number of draws (`local/translators/compare.js`), against the short FEX run on the same save (swap-test): 6,500-8,000 draws 20.3 to 22.3 fps, 8,000-9,500 19.4 to 21.4, over 9,500 17.8 to 20.0 (only 151 FEX frames). Most of it is GPU time (3-5 ms more), the GPU's wait for the processor 0.1-1.4 ms more. The long FEX story runs were as slow or slower (17-17.5 over 8,000 draws). Not the same route or heat, so not decided.
- **FEX with `FEX_DYNAMICL1CACHE=0 FEX_DISABLEL2CACHE=0` (run fexflags1): better in the first minute ("much smoother on same downtown road"), not after more driving; taken out of the launcher again.** At 8,000-9,500 draws, against Apple's translator and FEX as before: GPU waits 0.1 ms (1.9, 0.5), frames over 62 ms 0.7 % (5.3, 1.9), 20.1 fps (19.4, 21.4; the GPU itself was slower in this run). Wired memory at most 23.0 GB (23.2 with Apple's). Only about a minute of driving when judged. FEX stays.
  The whole drive: at 8,000-9,500 draws 19.2 fps, GPU waits 1.1 ms, 4.6 % over 62 ms; over 9,500 draws 17.9 fps, 2.1 ms, 11.1 %: as with Apple's translator. Two bad moments, at 757 s and 818-823 s: frames of 70 to 213 ms in which the GPU waits for the game's processor side. Suspect, not proven: the second cache is full at 2,048 pages and is emptied. To try: `FEX_DYNAMICL1CACHE=0` alone, second cache off, same route, five minutes or more.
  What the flags do (FEX's `LookupCache.h/.cpp`, upstream; ours may differ a little): L1 is a table per thread, 128 KB growing to 16 MB; dynamic = once a second doubled (and emptied) at 250 misses/s or more, halved below 50. L2 is per thread too, 64 KB for each 4 KB page of code, full at 128 MB = 8 MB of code, then wiped whole; the game has about 100 MB of code, so it stays off. Behind both is one list for all threads under a lock where writers (new translations) go first. FEX_PROFILESTATS counts misses, lock waits and translation time per thread; not tried on the Mac.
- **FEX with only `FEX_DYNAMICL1CACHE=0` (run fexflag-l1, 4.1 min; user: "not sure"): no gain, launcher stays as it was.** At 8,000-9,500 draws 18.4 fps, GPU waits 2.6 ms, 14.0 % over 62 ms. Frames over 70 ms a minute: Apple 7.7, FEX before 10.2, both flags 23.0, first only 25.3; over 100 ms: 0.8, 1.1, 2.8, 0.2. Runs one after another on a Mac getting warmer and not on one route, so the order between them is weak. What holds: the GPU needs 45-55 ms a frame and waits 1-3 ms for the processor in all four, so no translator or flag can give more than about 1 fps on average while driving. Closed, unless FEX's own counters show long lock waits.

### Shaders without DXIL: AMD code to AIR (idea of 2026-12-26, nothing built)
- The user: DXIL is a format we have nothing to do with; use DXMT's AIR emitter as the base. Looked at DXMT main f9bff57 (2026-12-14).
- DXMT's D3D12 reports shader model 6.0 at most, wave operations 0, no mesh shaders (`d3d12_device.cpp:279-369`). Its DXIL converter already handles raw buffers, 16-bit, wave and quad operations; not: handles from binding or heap (6.6), mesh output, ray queries, all of which our programs use.
- What fits us is below that: `src/airconv/nt/air_builder.*` (about 2,900 lines, C++ on LLVM 15: textures, atomics, barriers, simd, mesh output; no ray queries) and `metallib_writer.*`. Both are in v0.80 as well, the last release under MIT; later ones are LGPL-2.1-or-later.
- Way: our translator emits AIR where it now emits `dx.op.*`; not DXIL through DXMT's converter, which keeps the detour.
- To write ourselves: resource binding as the layer has it, mesh stage, ray queries, checks of every program against the present ones.
- FIRST: one dear compute program by hand to AIR, same output, GPU time against the present one. The NIR to MSL path gave no fps in December (19.0 to 18.4).
- What DXMT's AIRBuilder has for the 392 instructions the game uses (`docs/engine/gpu-instructions.md`): `node local/tables/dxmt.js local/tables/gpu-instructions.tsv`. Sorted by hand-written rules, not tried by building anything. Without a building block: ray tests, calls and far jumps, 64-bit floats, `ds_bpermute`, pixels in order.
- **First program of the game straight in AIR (26 Dec, by hand, `local/air`):** the user wants this back end, with DXMT as the reference for AIR. A small compute program (clears a buffer view) written as AIR text, assembled with `air-as` and `metallib` of Apple's Metal toolchain: the pipeline is made, and 8 of 8 small dispatches write the same bytes as the converter's version. Library 3,962 bytes against 4,928. No speed measured (first compile of a process is slow whatever it is).
- `metal-objdump --disassemble` of a kept library prints the converter's AIR as text, with the binding: buffer 0 the heap of views (24 bytes an entry), 1 the samplers, 2 the top level table. So the converter is the reference for every operation, program by program.
- The emitter's way out is one function (`emit/shader.rs`, `op`): 41 names of operations in 84 places, beside plain LLVM. That is the list to map.
- **OPEN, hitches at the first use of a pipeline (user, 26 Dec: new areas, explosions, shooting).** Story run host33 (04:28 to 06:51, `run-test/own/made_in_a_draw.txt`): 120 pipelines that rested were put together in the draw that first asked for them, 1.5 s in all, 12.6 ms in the middle of the road, worst 278 and 185 ms; about 26 more were compiled new while playing (archives 154 to 166). Finding a finished pipeline was measured at 0.05 ms, so the time goes elsewhere: reading its library, or asking up to 167 archives one after another (`library_archives.m`, `finished`). To do: time the steps of `put_together_again`; name the archive with the key; join the archives; get them ready off the draw's thread before they are needed. Direct AIR does not touch this.

## The 31 open pull requests of kali113 on WinMac (read 26 Dec; found by reading their text and our code, none tried in our game but #719)

- **#719 anisotropy: in.** `least_anisotropy` in `settings.toml` (1 to 16, default 1, the game's own); one rule for the table's samplers and the programs' fixed ones, `with_anisotropy_of_at_least`. The game asks for: 1 (58 samplers), 2 (1), 4 (17), 8 (9), 16 (1). Built into `host-next`, 16 in `swap-test`, run aniso16. Open: GPU time and picture against 1. It does nothing for textures that come late.
- **We have the same fault, by our source:**
  - #717: 1.0, 0.5 and so on in 16-bit sources of `v_pack_b32_f16` and `v_fma_mix*` are read as 0 (`lower.rs`, `operand` where `f16_operand` is right).
  - #699: six programs of far lamps (over 80 m) read an array of cubes; our view is `CubeArray`, the program declares a flat array: the read gives 0.
  - #700: atomic operations on 8 and 16 bit images; Metal has them for 32 bits only (`may_have_atomic_operations`).
  - #676: the game's own: far corners of the area of full detail jump with the upscaler's jitter (corner function RVA 0x55CA220, eight calls from 0xA1C6C9), small things vanish for single frames.
- **Same code, still to prove in ours:** #721 (`v_readfirstlane` with lanes turned off, 32-lane compute), #706 (each lane of a ray query its own hit), #710 (hair colours read late), #713 (chains of barriers), #718 (draws made once and left out: 17 draws left out for a pipeline not ready in run aniso16, which ones not known).
- **Not ours:** #685 and #678 (our converter always checks bounds), #720 (we keep real 16-bit depth). #677 takes shadows away: no. The rest is WinMac's launcher, sound, HDR, FSR 4, logs.
- #717, #699, #721 and #706 change the translator, so all programs are converted anew: do them in one go.

## Small wins, added up (the user, 26 Dec: they count)

| What | Before | Now | State |
|---|---|---|---|
| Untiling of flat textures, one thread, no game running (`untile_speed.rs`): BC7 | 5.1 to 5.2 GB/s | 7.5 to 11.4 GB/s | in `host-next` since 19:17, run untile1 (`resources/blocks_to_rows.rs`) |
| the same: BC1 | 2.7 to 2.8 GB/s | 7.3 to 7.6 GB/s | " |
| the same: RGBA8 | 1.25 GB/s | 6.7 to 7.2 GB/s | " |
| the same: volumes, by bytes of an element 16 / 8 / 4 / 1 | 3.5 / 1.9 / 0.9 / 0.24 GB/s | 7.2 / 7.0 / 3.2 to 3.7 / 1.6 GB/s | " |

Checked: 1,440 layouts, 5,880 levels, untiled and tiled back, equal to element by element (`local/early-probes/untile_speed.rs`). Volumes: 360 layouts, 1,320 levels equal (`untile_volumes.rs`). To compare in play: `waiting for the hands that untile` over `rounds that brought levels` in `layer.txt`; run aniso16 (old code) is kept beside its record. Next here: the game's memory seen as a Metal buffer, so that levels already in rows need no staging; rows on disk once the packs' textures can be named.
- #719 parked by the user (26 Dec): the setting stays in the source at 1 (the game's own) and is out of `swap-test`; GPU cost not measured.

## Textures in rows on the disk (26 Dec, evening; test folder only)

- **Done:** `light-packs make` keeps every texture pack in `light-packs/in-rows`: the levels of 356,251 of 357,115 streamed textures row after row, each inside the bytes its blocks had, so the game asks for the same pieces. The rest (0.77 GB unpacked) is kept as the file has it, and each piece says how it lies (`Lies`). All 1,026,828 pieces of the old packs are there; the blocks can be made again from the rows byte for byte. The user confirmed the picture in rows2.
- **How the layer knows:** the host tells it of every read (`MemoryToldToTheLayer::brought`), the layer keeps it by the pages (`memory/bytes_in_rows.rs`), and such levels are copied, not untiled.
- **Gone with it:** BCPack at run time (the host's decoder, its tables, `--bcpack-tables`), the second lookup of a piece, the converter's own way for texture packs in blocks. Still at run time: zlib, for pieces an archive's light pack does not hold and for data the game unpacks from memory. Whether any of those comes in play is not counted.
- **The index's count of levels cannot be trusted either way.** Too low for ~46,000; and 380 small textures of `ttdb_graphics` say 2 and have 1. Taken as a tail their texels were lost to zeros: the black car and shadows of rows1. Now a layout counts only if it gives EVERY byte of the texture back from nothing.
- **The 864 left in blocks (26 December, night): 856 go into rows too, by three rules of the packs** (`asset-converter/src/in_rows.rs`):
  - **A pack has a texture by steps** (the low three bits of the index's second word, plus one): the smallest levels of every layer, then the next level of every layer. So the 125 arrays only had to be put layer after layer.
  - **Of cubes with bit 3 of the layout number (477 in several steps) every step is a whole cube of its own**, 64, 128, 256, 512, filled up to a large block. Shown by the data: the largest level of each step is the second of the next, byte for byte on all six faces, in all of them. Between their levels lies what the maker's memory held; it is not kept, so of these the levels come back from the rows and not every byte.
  - **Between levels may be one element over and over** (01 and zeros in BC7, 164 flat textures), which is no texel.
  - **Left, 8 (about 2 MB):** 3 volumes, 5 with a piece the game reads unpacked from its file.
  - **Checked** on a clone of all 57 packs: each of the 856 read by `LevelLayout::untile` from the old blocks and from the new rows, every level of every layer the same. Three small cubes have one level where the index says two; the game loads such cubes with one. The packs only grow, by 455 MB.
  - **NOT DONE: the packs in use are still the old ones** (`light-packs make ... .ttpf`, three seconds, with the game closed), and it was not seen in the game.
- **The archives hold few textures.** Sampled 26 Dec (all of most, 137 of 175 GB of `levels.rpf`): `textures.rpf` 0.49 GB, and in the models nearly only colour strips one texel high, in rows already. So they are not what was still untiled in play.
- **Open: what is untiled over and over.** In rows2 the bytes in rows stood still at 21.3 GB while the untiled ones went from 14 to 25, at least partly while the game was paused: something is brought again and again. The report now names the dearest by size and format ("untiled bytes: ...").
- **The copy by the processor is gone for levels in rows (26 December, night; tests only, NOT yet seen in the game).** Before: game's page, our threads, staging, GPU, texture. Now the round's list copies straight out of the game's pages, which are three large buffers of the layer; a page is anywhere in them, so a level is cut where its pages part, also in the middle of a row (`resources/rows_in_pieces.rs`). Staging is left for what is still untiled and for what is read inside the game's call.
  - **What it asks for:** the pages stay as they are until that list has run. A call of the game's that changes them waits (`ReadBy::List`), as it waited for our threads before. That wait is longer now: the list runs behind the frame's work. In u1-rows a level was committed 12 ms and shown 36 ms after the game's word, on average, and no call of the game's ever waited. To watch in `layer.txt`: "the game's call waited: the GPU had not yet copied its texture" and the microseconds beside it.
  - **To compare in play:** "bytes in rows the GPU copied out of the game's own pages" against "the processor copied"; before, 32 s of waiting for the threads over 107,017 rounds and 20.8 GB.
- **The step after it, not begun:** no copy at all, the read unpacked straight into a shared heap of ours in Apple's order. Proven alone on the M6 (`apple-layout*.m`); it needs packs in that order, a proof of the order at each start, and that nothing reads the game's own bytes of a streamed texture.
- The old texture packs beside `in-rows` are no longer read. They go only on the user's word.

## Dips to 16 frames a second (26 Dec, run rows3; frame times in its `frames.csv`)

- **CAUSE FOUND, FIXED (26 Dec 21:22):** a regression of ours in fa923f54, repaired by af76f3ab (only the 4 instructions FEX does not know are replaced, not 41) and 92a31802 (a dispatch asks only for what it writes whether the CPU reads it). Shown by drives the game makes itself on one route: the GPU waits for the CPU, ms a frame, lower is better: old 427259ed 0.81 (one drive), slow 617f4ba4 1.91, 1.79, 2.15, fixed 0.54, 0.70, 0.63. Frames slower than 17.5 a second: old 10 %, slow 10, 12, 20 %, fixed 5, 6, 8 %. Mean frame rate about the same, the GPU is the limit there. NOT shown: which of the two weighs more. The rows on the disk and the swap of Lucia's model are in the slow and the fixed build alike, so neither is the cause.
- **Still there in every build:** above 10,000 draws the GPU waits 2 to 3 ms and a fifth of the frames is slower than 17.5 a second.
- **Measured:** 100 s of play at 20 to 21 frames a second with the GPU the limit (45 to 50 ms), then down to 16 to 17: the GPU's time about the same, and it waits 2.4 to 6 ms (median) a frame for the CPU. The CPU's clock steps fall over the same drive, as in earlier runs. No frame times of rows2 were kept, so it is not shown that anything got worse.
- **`signpost_reporter`** (Apple's telemetry) took 85 % of a core from 19:54 on. Disabled by the user's word: `sudo launchctl disable system/com.apple.signpost.signpost_reporter`. Its part in the dips is NOT shown: drive the same road again.
- **Small textures made anew each frame (26 December):** a 128x72 texture of 7 levels (R32Float, in rows; probably the CPU's occlusion result) is made anew 14 times a frame, measured over 633 frames, and went the whole way of a streamed texture. Now a small texture the game gives back is kept, with its view and tiles, for the next one alike once every list that names it has run (`graphics-layer/metal/src/kept_for_reuse.rs`; at most 16 MB of textures, 32 MB of stagings up to 1 MB each). Its rows are still copied. NOT MEASURED YET in the game: counts "textures that were one given back before" and the frame times.
- **Next:** the launcher leaves its `log stream` behind when a signal ends it (seven were found). `guard.rs`, `Refusals`.
- **Movies:** each frame's planes are copied by the same way (3840x2160 and two of 1920x1080).
- Without those, about 95 % of the texture bytes of the drive came in rows.

## The GPU's 1.5 to 2.5 ms more after 81134266 and c4b49be2 (26 Dec, night; read only, the game was running)

- **NOT SHOWN that it is real.** The good build itself differs by as much between the user's drive and the route at the same number of draws: fixed-play 47.1 and 47.0 ms at 7,000 and 8,000 draws, t0-fixed and t3-fixed (same build, the route) 48.9 / 49.2 and 48.7 / 48.4. On the route the same build gave 49.1, 49.2 and 50.0 ms; u1-rows gave 51.8 once, behind other windows and hot. The GPU's clock stood in its top state (P13) in all of them (`clocks.txt` laid against the frames, 5 s at a time), so heat did not slow one of them.
- **What settles it** (needs the game closed): `prototypes/metal-experiments/rows-over-a-buffer.m` (NOT RUN YET: the same passes, dispatches and reads on a private texture and on one in rows of a shared buffer); then the route with `host-good-1226` (92a31802), `host-kept` (81134266) and `host-head` (c4b49be2, the same size as `host-rows`) in turns by `local/tools/drive/one-with-frames.sh`, which also keeps four whole frames of the book while she stands where the save loads; `standing.js` lays their pieces side by side.
- **What a pass into such a texture costs** (run117, whole frames of the book, the textures still private): 27 passes into flat colour targets of 64 to 512 a side take 0.28 ms together. Rows would have to make each of them several times dearer to give 2 ms.
- **The game's rule for rows, read in the code** (`texture_describe` +0x4ecc940 and its twin +0xc4b030, which the making of a texture calls): the byte for the mode in the description the maker fills (+8; the constructor of a description +0x501f4a0 takes it as its 7th argument) is 0 for rows, 0xff for the console's choice, else the mode. Rows are what the maker of that one texture wrote, not a consequence of a word of use: of the makers with the word 0x100 ("the CPU has a copy"), +0x5d5dea0 passes 0 and +0x29880e0 passes 0xff. The formats are DXGI's numbers (41 R32 float, 16 RG32 float, 50 RG8 uint, 57 R16 uint, 62 R8 uint, 61 R8 unorm, 2 RGBA32 float).
- **The two volumes** (32x32x36 and 64x64x1, R32 uint, two of each): made by +0x5d5dea0 for an object (+0x35dd8e0) that keeps a grid of cells, a volume with a word a cell and a buffer of 15 words a cell beside it; two grids of each size are made together (+0x35ddb10). It lies beside the light lists (+0x35cc350): most likely the lights of a cell. INFERRED, not read: who writes and who reads them; whether the CPU does at all.
- **A lock** (+0x5121690) of a texture asks the device's object for its bytes (its method +0x40) and adds the place of the level; it waits for nothing. 24 places call it. Which of them lock the two targets (256x256 R8 unorm, 1x1 RGBA32 float) is not read.
- **Not read:** who makes the other textures in rows and who reads them. By shape the 256 and 512 ones of R32 and RG32 float are the water's (known before); the rest is not known. The fastest way to know is a row of the report that says, for each texture in rows, where it was made from and how often it is a target, written by a dispatch, read by a program and locked.

## Memory: ideas from outside, held against the Mac (26 December, night)

- **A second Metal queue does not hold 2.4 GB (measured, M6, game closed, two runs, `prototypes/metal-experiments/second-queue-memory.m`).** Made and used for page mappings only, as ours is: no more than the scatter of the reading (about 50 MB). Scratch for programs that spill is about 48 MB in this test, shared: a second and a third queue that dispatch add no more to the process. So the 2.4 GB nobody has named is still open.
- **One copy of a streamed texture, the plan:** the game's pages are tiles of a shared placement heap, a sparse texture shows those same tiles, the packs hold Apple's order, the game's class table (0x149C3E1D0: +24 level offsets, +32 pages of each level, +44 bytes) and its allocator step by 16 KiB instead of 4. First to read: everything that uses the table; first to try: real textures, smallest levels first.
- **Worth taking: the pool in slabs (64 MiB) instead of one section**, so slabs without a page in use need not be resident. To look at: what the game maps across two slabs, as a buffer cannot reach over both.
- 31.1 % of the 357,115 streamed textures of the packs are under 64 KiB, with 2.0 % of the bytes.
- **PROVEN alone on the M6 (`prototypes/metal-experiments/one-copy.m`, Metal's checks on): the pages can be the texture.** One shared placement heap, seen at a second address; bytes written by the CPU through that address into 16 KiB pages scattered over the heap, the tail first and then level after level, each mapped to one sparse texture as it comes. 36 textures (BC1, 4, 5, 7; 9 sizes, two of them no powers of two), every level there read after every step: 0 wrong blocks; 64 bytes spoiled on purpose gave the 4 wrong blocks they are.
  - So the order in which levels come and pieces that do not lie together no longer stand against it. **The bytes in Apple's order were taken from the pages of a normally filled texture**: the converter can let Metal itself put them in order, and odd sizes need no rule of ours.
  - NOT shown: arrays and cubes, the M4, inside the game under Wine, sampling by a shader in this test (earlier tests did, for powers of two), and the engine's side: the 16 KiB steps and who else reads the class table.
- **Asahi Linux's notes held against the M6 (`prototypes/metal-experiments/asahi-rule.m`; Mesa `docs/drivers/asahi.rst` and `src/asahi/layout/layout.c`, MIT, written for the M1 and M2).** 144 textures, 9 formats, 16 shapes, every element compared:
  - Blocks (BC1, 4, 5, 6H, 7): 68 of 80 wholly as the rule says. **All powers of two are, arrays, cubes and cube arrays too: each layer and face is a chain of its own, with a tail of its own.** The 12 others are 16-byte blocks at 576x656, 960x544, 516x260 and 300x900, and only levels in the tail differ there.
  - Plain texels: 18 of 64 wholly; R8 tails and sizes that are no powers of two differ in a few elements. Not looked into: our restatement of the rule may be what is wrong, not Asahi's.
  - So the rule is a check, not the source: **the converter takes the bytes from Metal itself.** Their notes also say the sparse table maps page to page (16 KiB), which is why scattered pages work, and nothing about the M3 or later.
- **The engine's side, read from the game's file (nothing run): the step to 16 KiB is one function, not many.** About 28 functions name the class table (0x149C3E1D0; found by scanning the code for addresses relative to the instruction, so a pointer kept elsewhere would be missed).
  - **One fills it: 0x1451FB680**, called from one function, 0x143BDD340. It writes offsets (+0x18), pages of each step (+0x20), slices (+0x28), pages of a slice (+0x2A), all bytes (+0x2C). No other of them was seen to write these. The readers looked at turn pages to bytes with a shift by 12, so **the unit can stay 4 KiB if every number written is a multiple of 4 pages.**
  - The sizes of the steps come from words of the class through a table of 32 sizes at 0x1465352F0 (KiB: 4 8 12 16 20 24 28 32 44 48 64 96 128 192 256 512 1024 2048 4096 88 72 320 384 576 768 1088 1536 2112; entries 0 and 29 to 31 are 0).
  - **The allocator seems to need no change.** Sizes to 96 KiB are rounded by 0x144FD2840 (byte table 0x1465F6D20: 4, 8, 16, 32, 48, 64, 96 KiB; 12 KiB takes 16 already) and lie as equal slots in a block (0x14034BC70, slots in a block at 0x1465F6D40); above that, whole 64 KiB. Multiples of 16 KiB stay multiples, so slots begin at 16 KiB if the block begins at 64 KiB (from the pager's notes, not read again here).
  - The place of a level in the file is start page + offset of the table (0x144ED31E0), so changed offsets need new start pages and piece lists: the converter writes them.
  - **Cost of the rounding, from all 357,115 packed textures:** first piece 48.0 KiB on average, 53.0 rounded; for 21,500 alive 0.98 -> 1.09 GiB at most (the game's own rounding of 12 to 16 KiB is not taken off). Whole textures +0.95 %. Apple's padding of odd sizes and tails is not in this.
  - Open: when a page given back may be written again while the GPU still reads the texture on it; the textures the CPU reads; the heap under Wine at the game's addresses.

## One copy of a streamed texture: in the game (27 December)

- **The game's own pages are the texture.** Converter: 353,109 of 357,115 packed textures lie as Metal keeps them (`light-packs/in-tiles`, rule in `resources/tiles_of_metal.rs`), each checked lossless. Layer: `live/streamed_textures_of_the_layer/in_place.rs` and `metal/src/textures_over_pages.rs`. The others (cubes, arrays, not in blocks, padded) lie in rows and the GPU copies them as before. The files stay LZ4, unpacked by the host's readers.
- **Run w7-one-copy (tag `good-20261227`):** 60 s of the route, 1,344 frames, mean 48.7 ms, longest 68, no commit in error; 133,192 textures made over pages. The user drove on and was happy but for late textures. Memory is not compared fairly with the build before yet.
- **What froze the runs w1 to w6 seconds into the drive.** Nobody said that a texture over pages stands, so each copy out of one (`texture_for_a_copy`) waited its 250 ms on the game's render thread and was left out: 18 to 54 a run, 0 now. The GPU stood idle meanwhile, and:
  - **macOS takes a process's GPU memory after about 2 s without work** ("In use system memory" falls to 0.5 GB). It comes back with the next commit: 6 GiB in 90 ms with memory free, 16 s seen in the game with 130 MB free. `requestResidency` does not prevent it (measured). So no wait may let the GPU stand for that long.
  - A commit of the residency set stood in the kernel for more than a second at such times, with the queue's lock held. Now outside that lock, and one for all textures of a round.
- **Traps:** a texture buffer over a section reports the section's heap, so it must not take that heap out of the residency set; the game's size word of a texture (+8, set at 0x1443C4BF0) is of its last step alone up to the threshold, so it does not say whether levels are there; `slow_frames.txt` names the frame shown last, `frames.csv` the late one after it; the host's short stacks hold old return addresses, a `sample` of the thread does not.
- **Open:**
  - Late textures: 4,070 waits of the readers for pages a list may still read, 136 s over four readers, about 33 ms each; 7 gave up at 250 ms. An entry waits for an empty list behind all work, and pages for the lists being recorded then. To look at: change the entry when the mapping's own event has come, and what the game's rule of two frames already gives.
  - 25 refusals `BYTES IN TILES OF A TEXTURE NOT IN BLOCKS`: which textures, and whether the book of how bytes lie is out of date there.
  - The path that copies: take out what nothing uses any more. `tests/gpu_streamed_levels.rs` has not compiled since before this work.

## Anisotropy: what the game itself has for it (27 December, read in the image, nothing run)

- **No setting for all of the game was found.** Not in the visual settings table (3,198 lines), not by name, nor by the hashes of 848 likely names.
- **The table's samplers** go through one lookup (+0x12b9300, body +0x12b9340) to `sampler_make` (+0x12b96b0), which copies the anisotropy from the description. Descriptions come from the shader files (+0x247b6c0 reads 0x24 bytes each) or from constants in code; nothing changes the anisotropy on the way.
- **One shared value exists: the bias of the levels**, +0x13f4500 (value, and whether for all or only for those that take it), which has all named samplers made again (+0x2475f80). Its rule for a drawn size: log2(drawn / shown) - 1 (+0x28f19d0), so -1.93 for 1344 of 2560: the value the layer is told, for 32 samplers.
- **A ladder of 1, 2, 4, 8, 16** is made at +0x57838d0 (indices at 0x149aa5c68). Its step (0x149aa5c9c) is set to 3, so 8, in the same function; one pass reads it (+0x3368fa0, by our label vfx_lightningStrike). No other direct access was found.
- So `least_anisotropy` at `sampler_make` is the place for it: it raises the 28 table and 19 fixed samplers that ask for more than 1, and leaves the others. Which of them draw the roads is not known.

### What 16 costs, and where (27 December, one crossing, nothing moving, setups taking turns every 20 frames)

- **16 against the game's own: +0.46 ms of the GPU, give or take 0.19** (22 rounds, run af5; af4 said 0.49 +- 0.49). 8: +0.17 +- 0.29, so not told from nothing. The user chose 16; `least_anisotropy = 16` is in the settings of the story and the test folder. The story's build `host` does not know it, `host-good-1227` does.
- Edges counted in two pictures each (af4), near / far road: own 70 / 31, 8: 76 / 32, 16: 77 / 36. The table's samplers alone give all of it (79 / 36); the programs' fixed ones alone give nothing seen (71 / 31) and cost nothing measured. Of the levels, those the game has at 4 do the near road (76 / 33); those at 8 alone nothing (70 / 31).
- **Easing the shared bias by 1 does not make 16 cheaper**: +0.56 +- 0.22 beside +0.46 +- 0.19. An earlier +0.22 +- 0.24 was noise. 12 with that bias: +0.55 +- 0.29.
- Not tried: one place along the line a frame, left to the upscaler to average. It changes the translator, so every program again.
- The still scene without a drive: `local/trainer/menu/scripts/stand_here.cpp`.

## Late textures: parked by the user (27 December: "I think the late textures are gone now"); only on their word again

What was found before, nothing of it written as code:

- The four readers still wait for the GPU to let go of pages: about 4,600 waits a drive of 60 s, 129 s over all four, 28 ms each (run w8, f5a59afa). Whether any of it is seen is not known.
- 3,338 of 3,339 waits written down (run w10) were for a texture being thrown out whole, 94 % of them single pages of 16 KiB. The batch maker (+0x43c50a0) first has the view show the last level alone (level 0xF), and two frames later the tick frees the memory, which the next read takes about 2 ms after. The layer takes the view of the last level for one that still shows the page, so its hold begins at the free only.
- The fix thought of: at level 0xF show the last level's few bytes from a small texture of the layer's own, so that the page is held from then on and is free by the time it is taken. `rewrite_asked` (`resources/streamed_views.rs`) makes `level_count - 1` of 0xF; it would have to say that it was 0xF.

### Sharper ground only (open, small)

In the pictures of af4, 16 against the game's own changes the ground alone (near road 70 to 77, far 31 to 36, pavement 43 to 47); walls, towers and the very end of the road stay within what two pictures of one setting differ by. To find: which of the 17 table samplers at 4 draw the ground, and whether raising only those costs less than the 0.46 ms.

**Done (27 December): only the ground.** The table has 16 different anisotropic samplers (the counts above hold some twice). Each was raised alone in the still scene: entry 75 (at 4, repeating, takes the shared bias) alone gives nearly all of it (pavement 7.7 of 7.8, near road 14.9 of 15.1; every other entry stays within the game's own 6.5 to 6.9 and 14.1 to 14.5). `least_anisotropy` now raises that entry and nothing else. Cost, from a run cut short with the terminal in front at times: +0.28 +- 0.78 ms, beside +0.69 +- 0.42 for all; so less is likely, not proven. Seen in one street only: other ground (sand, grass, dirt) may be read through another entry.

## Private switches of macOS 27.3 on the M6 (27 December; listed from the runtime, `prototypes/metal-experiments/private-selectors.m`, against the headers)

- **How long a finished picture takes to the screen** (`present-to-screen.m`, a grey picture, 24 a second and one between, 120 Hz): a normal window 21.8 ms, macOS' full screen 7 to 9, a borderless window over all 14 to 15. `CAMetalLayer.lowLatency` (private, off) changes none of them by more than the runs differ. One case is unclear: a window meant to be small came up as large as the screen and took 7 to 10 too. The game's own full screen is still to be made whole.
- To try, none tried yet, most promising first:
  1. `setGPUPriority:` of the Metal 4 queue (it answers; 1 now, the background's 2): the queue that shows the pictures before the game's, so that a made frame does not wait behind 40 ms of the game's work.
  2. `newPerformanceStateAssertion:` and `enableConsistentPerfState:` of the device: one steady clock, for measuring. No speed is to be expected where the GPU is at its highest clock already.
  3. `lockParameterBufferSizeToMax` of the queue's descriptor (off): by its name, the memory for a pass's triangles at its most from the start. Only of use if a pass runs out of it, which nobody has seen.
  4. `setThreadgroupDistributionMode:` of the compute encoder, `maxNumRegisters` of the pipeline options: meaning of the values unknown.
- Not for us: `lossyCompressionMode` (a worse picture), `commitWithDeadline:` (Metal 3's command buffer only as listed), `commitsImmediately` (residency; what it does to the queue's lock is unknown).
- **The queue's priority, tried in the game and taken out again (27 December).** Beside made work of 40 ms a small pass was done after 1.2 ms instead of 5.2 (`queue-priority.m`), but in the game, the two taking turns every 96 pictures for 115 s of play (23 blocks each), nothing came of it: a made picture on the screen 9.3 ms after it is handed over instead of 9.4 (+- 0.8), the unevenness 7.4 instead of 6.8 ms (+- 0.5), a frame 47.9 instead of 48.4 (+- 1.0).
- **The game's window does not pay the 21.8 ms** of the small grey window: 8 to 9 ms in the same recording, as macOS' full screen in the grey test. So full screen is not expected to bring the 14 ms; not measured in the game.

## Shaders without DXIL on the way (branch `direct-air`, 27 December; the user: "keep our build as it is and only take the shader crate")

From hayt (github.com/dartersfloss/hayt, 2729336, GPL-3.0-or-later, a fork of WinMac): its shader crate writes Apple's own format (AIR) beside the DXIL. Its Mast is the unchanged 1.0.1; there is no changed framework to take, only ways to call Mast less.

- **Coverage:** all compute, pixel and vertex programs of the game; 4 mesh translations still go through Apple's converter (`mesh_incomplete_vout`). The converter crashes on 4 parts, as before; whether they are the same four is not known.
- **Changed by us in the crate** (`shader-translator/crates/hayt-shader/src/emit/air`): entries of the heaps of 24 bytes (Apple's, as our layer writes them); a structured buffer's count from the size's low half only.
- **The check that an access lies in its buffer** (`air_bounds_check`) stays on, as the layer needs it. hayt made a branch for each number, and refused pixel programs of more than 700 blocks (6,545 translations). Now one comparison and a chosen address, as Apple's converter has it: GPU code of 56 programs by the median 0.956 of the converter's, before 1.158, without any check 0.881.
- **A fence before a program reads a texture it may write**, which hayt leaves out and the converter has. One program of 396 gave other pixels without it.
- **Same results?** 396 compute programs without loops, made-up data, one dispatch each (`local/air/tools/same`): 373 to the bit, 13 but for rounding, 10 differ; with numbers above zero only, 385, 2 and 9.
- **The nine are a fault of today's translator:** `fast_legacy_mul` there makes the console's multiplication (nothing times anything is nothing) a plain one, so 0 / 0 is not a number. Against the console's own rule (`strict`) today's are wrong in all nine, hayt's right in seven; 31eed6cd220b4e14 and cc26c084260f2b5d still differ in 24 words.
- Not known yet: the picture and the frames a second in the game; programs with loops, pixel, vertex, mesh and ray programs were not compared one by one.
- **Black spikes on cars and people (28 December): the directly written mesh programs.** In a recorded frame they first appear in the pass from +0x5215856 that draws the other cars (52 mesh programs). With all compute programs through Apple's converter they stayed; with all mesh programs, and the pixel programs drawn with them, they were gone (the user's eyes, in play). So those go through the converter for now; compute, vertex and the other pixel programs stay direct.
  - The cause is open. Run as compute programs with made-up data, the 52 give the same corners as the story build's; the check of buffers and the broadcasts are alike in both. Not tried: the real data of the game, the way the mesh library is packed, the two hints hayt gives Metal for mesh pipelines (`maxTotalThreadsPerMeshThreadgroup`, `meshThreadgroupSizeIsMultipleOfThreadExecutionWidth`), and halving the 52.
- Kept: the user found the picture right on 28 December. `winmac-shader` and `winmac-pipeline` are out. Older notes that name their files mean the same files in `hayt-shader`.

**Patches on people: solved (28 December, from a capture of the real frame).** They are holes, not paint. The game draws a
person first for the depth and then, from +0x5215856, for the colours, and keeps a pixel only where the second is not behind
the first. The two programs spell the position differently: one with `v_mad_f32`/`v_mac_f32`, the other partly with
`v_mul_f32` + `v_add_f32`. On the console both round the product before the sum. The front end fused the first spelling and not
the second (`dxil_fast_math`); Apple's converter fuses both, the direct emitter keeps what it is given (rounding: Fable's find).
- Shown in the captured frame, played back with other programs in it: 685 pixels of her missing; with the 9 separate
  products and sums of each colour program's position fused by hand, as Apple does, 0. The dress alone changed so is equal to Apple's
  dress in every pixel; put together again unchanged it gives the old picture.
- The fix (`may_fuse_multiply_adds`): a direct program that places corners gets a product and a sum for either spelling, as on
  the console. Compute and pixel programs stay as they were. The formula of her position was that of 0 of the 45 depth programs
  of her kind before, and is that of all 45 with it.
- Direct and Apple's programs must not be mixed for one object's passes: 75 of 334 programs round otherwise than Apple's.
- Kept so by `a_finished_mesh_program_places_corners_as_the_console_does` (the finished library, read with Apple's disassembler) and
  `a_position_is_the_same_however_its_multiply_adds_are_spelled`; the first fails without the fix and without `keep_positions_exact`.
- The user saw it in the game: she is whole. Cars, trucks and signs still had spikes, which have another cause:

**The spikes of cars: halves among the data of the corners (28 December, a47b3c0e).** The direct writer gave what the console's program exports
as halves to the pixel program as `half3`, `half4`. Apple's converter always gives whole floats.
- Shown in the same captured frame, with all its 938 mesh programs but 4 exchanged: a wrong triangle above a distant sign (draw 552) and broken
  cars. Pixels outside her clearly unlike Apple's: 133 before, 0 with whole floats. Her 685 are the rounding above, which that copy did not have fixed.
- Exchanging only the pixel program moved the corners too, so it is how the two are joined, not the arithmetic. That is why
  comparing the corners one program at a time, as below, never showed anything.
- The user in the game: fixed.
- WHY Metal does this with halves is not known: its compiler, or something our library says wrongly about them.
- Test: `halves_of_the_console_go_between_stages_as_whole_floats`.
- Found by halving: exchange half of the programs, play up to the draw, look at one pixel; 11 rounds of 7 s.

**A frame of Metal's.** `GRAPHICS_LAYER_METAL_CAPTURE=<folder>` and `MTL_CAPTURE_ENABLED=1`; the place of a piece (hex) written into
`<folder>/now` captures the one commit with it (12 s, 9.5 GB, at most 14.5 GB wired with light settings). A whole frame does not fit into
32 GB. Archives are off in such a run, so everything compiles again. In the `.gputrace`, files under 32 KB or so lie in `store0`, each a
zlib stream, found by `index`: records of u32 size, u32 packed size, u64 place. A library can be exchanged there, or as a file
of its own name, and `gpudebug --oneshot` plays the frame with it.

**The GPU stops in the blur of the depth of field, cause open.** Pieces +0x1109ad4, +0x28ea094, +0x28e9902, +0x28e9392 and the upscaler in one
commit: runs 33, 34, 153, `capture-1` (with a rounding fix in all programs) and `capture-4` (without it), after 5 to 12 minutes. Another one,
`mad-fix`, stopped in a commit of 15 pieces ending with +0x35d9cfc (gpuEvent-wine-2026-12-28-041355.ips).

**The spikes, looked at without the game (28 December, before the capture above).** For the 52 mesh programs of the recorded pass that first shows the
spikes, the direct program and Apple's from the same translation give the same corners and triangles:
- with varied numbers of the draw, offsets of root buffers, uneven addresses, short and empty views, exact
  zeros, ones, infinities and NaN. A step broken on purpose is noticed (12 of 12 near the position, 9 of 12
  far from it). Triangles are covered thinly: 4 of the 52 never made one;
- drawn as real pairs with their pixel programs through the Metal 4 compiler: 50 of 52 had a turn, 35 drew
  something, all the same;
- values nobody set do not reach the corners; Metal's archives do not mix direct programs up.
`metallib` rewrites a program it links. What is tested has to be wrapped as it is (`wrap.js`); the machine
code is then the same as that of the translator's own file, but for an identifier of 7 bytes.
Not tried: the game's own data, and many different draws at work at once. Next: record all that the draws of
that pass read, once, and draw it again with both versions outside of the game.

## The way of a draw through the layer, as a graph (28 December; the user: "an efficient way to travel from A to B while carrying fewer payload")

From the source (`tools/call-graph`, from `the_draw`) and the counts of run whole-floats-1 (85.7 million draws, 26,329 frames):

game's context -> targets -> pipeline by its key -> a table of views for each bank -> bound arguments -> resolved draw -> bytes of each stage -> words of the list -> check of the words -> Metal's encoder

- **How often:** 94 % of the draws count from a record (80.7 million), so each has a step in front of its pass (one dispatch for all steps of a pass). 1.67 tables of views are made a draw. The key of the pipeline is looked up for 31 % of the draws. 33 draws a pass.
- **Done: a pipeline is looked up once for its draws in a pass.** Before, a draw with two stages asked for it four times, through counts and a lock all recording threads share, and copied it. Argument bytes are staged into one memory kept for the pass, and brought only where they differ from those the stage has; the bounds of records likewise.
- **Measured, the recorder alone** (`time_of_a_draw.rs`, made-up arguments that change every second draw, beside the running game): 240 to 260 -> 132 to 137 ns a draw on one thread, 459 to 472 -> 202 to 233 with six. In the game (run one-lookup-1, build host-next, 3 min of the user's driving, seen to be right), against the 90 s of whole-floats-1 with the GPU at full clock and the leftover processes gone, evened out by the number of draws: a frame 49.6 -> 48.9 ms, GPU 48.7 -> 48.5, waiting for the CPU 0.38 -> 0.10. Other roads, one run each: the frame's 0.7 ms is within what runs differ by.
- **Still on the way, not timed:** (1) the tables of views: the game's own fill, and our entries beside it; 2.5 % are used again within a pass, 1.67 are made a draw (one-lookup-1); whether other passes make the same ones is not known. (2) every address asked takes the shared lock on the book of the game's memory. (3) the words are walked twice more on the way to Metal, once to check, once to encode. (4) new memory for the bound arguments of every draw.

## The shaders as a graph (28 December)

The programs' AIR read as a graph (blocks, dominators, equal values), all 1,378 compute programs:
281,253 length checks, 73,295 of them for a fixed place in a buffer.

- **One check a buffer, in the translator** (`emit/air/one_check.rs`): the furthest fixed read of a
  block asks for that block and the blocks that run only after it. 53 dear programs: 7,615 checks
  become 2,316. Size of Metal's code: CS_Gather_Classified_10 0.881 of before, 25 programs together
  0.947 (without any check 0.907). All 2,682 compute parts convert, 160 taken at random compile.
  **Not timed in the game yet.** A buffer shorter than the furthest fixed read gives nothing to all
  reads that share the check.
- **The 21 ready-made programs do not reach shaders translated directly**: they are found by the
  digest of the old translation (`pipelines/ready_made.rs`). They had saved 1.67 ms; how much of it the shared check
  brings back is to be measured, then they and their folder go.
- Metal's options `fast_math_disable` and `framebuffer_fetch_enable` change nothing for compute (0.999 of the size).
- A timed frame of the world (own/frames/book.txt moved away while playing, build host-next): 56.8 ms busy.
  Longest places: rays' structures and other unnamed compute 8.7, shadows +0x5215856 5.3, +0x357d567 4.3
  (482 dispatches), +0x4ade69 3.2, +0xad5bed 2.7, people's corners +0x2951ba 2.7, +0x1102807 2.7, upscaling 2.0.
- `names_by_the_engine` (host-ahead) lists compute programs with the engine's names.
- **Ideas from PengVIn** (GPL-3.0, clone in `~/Downloads/gta6-ports/pengvin-look`; ideas only, no code taken). AMD cards: the
  console's code recoded for RDNA2/3/4. NVIDIA: a graph of lanes with ~60 named rewrites. Counted in our AIR of the 53 dear
  programs, upper limits: checks at places known only while running 1,087, of which 436 stay if one check serves a
  record's fields (batch culling 400 to 221); texture reads not used on every way 142 of 2,284 (252 was wrong: it had choices that hang on the texture's own value, nearly all of the shadows' 54);
  buffer reads alike in each turn of a loop 784 of 9,760, nearly all in the clouds. Next: fields of a record share a check
  (mind a sum that wraps at 32 bits), reads out of loops, reads only where they count; one batch, since each edit converts all shaders.
- **Map of PengVIn's NVIDIA path**: `~/Downloads/gta6-ports/pengvin-look/map/` (`TREE.md` all 107 modules and 2,138 functions with callers,
  `REWRITES.md` the 62 rewrites, `functions.json`). Found with it, outside the rewrites: `merge.rs` puts up to 32 variants of the
  ray-hit programs into one, with the hits sorted into bins; `fuse.rs` joins up to 4 compute passes that follow each other.
  Ours at +0x357d567: 482 dispatches of 340 different programs, 4.3 ms in the timed frame, very likely the ~760 variants of
  CS_RaytracingResolve (not proven by name). To check: how full those dispatches are, and what the changes of program cost.
- **Built from it (28 December), not timed in the game yet:** a record's fields share a check (`one_check.rs`; 53 dear programs: 1,087 to
  397, `CS_Slod_BatchCull` 0.88 of the size of Metal's code); checked buffer reads leave a loop that writes nothing, and reads of buffers
  and textures go to the block that needs them (`emit/air/reads.rs`; texture reads made too early 109 to 4, buffer reads 364 to 74, alike in
  each turn 784 to 522). Size of Metal's code: 25 dear programs 0.987 of the last build and 0.935 of the first; 160 at random 0.954.
- **Names in the frame book:** a program's name is the first 16 digits of the BLAKE3 of its library, so libraries of `compute_directly`
  made with the same code give the engine's names. +0x357d567 is CS_RaytracingResolve (298 of its 334 programs), and so are 80 at +0x326e28b and 218
  at +0x56bba. The last takes 0.457 ms for 242 dispatches, so a dispatch with a change of program costs 1.9 us at most: merging variants as
  PengVIn does could save about 0.9 ms of the 4.3, 1.7 ms over all three places, as an upper limit. The rest is the shading itself.
- **A crash of the test game after 15 minutes** ('mutated while being enumerated', run one-check-1): the queue's empty list of allocations was
  walked while another thread added to it. Mended with a test (`tests/gpu_queue.rs`). The story's build has the fault (since 92b7c1ca).
- **The other three ideas from PengVIn's list, built (28 December), not timed yet:**
  - `emit/air/uncounted.rs`: work whose result does not count is passed over, both "a light that adds nothing before its shadow" and "blocks
    whose result does not count". The branch in front of the work also asks whether a factor is zero or a later question is answered with
    no. 196 places in 12 of the CS_RaytracingResolve programs, 120 in the 53 dear ones; the size of the code stays (1.002 to 1.003). Only
    work that has a branch in front of it already; reads in the middle of a block get none of their own. A factor of zero counts as zero
    even where the work would have given infinity or no number. 6,000 made-up programs are run before and after in the test.
  - `emit/air/first_hit.rs`: a ray nobody asks for its hit stops at the first. 5 of 397 rays, in CS_RaytraceShadows_Mixed and _Shared,
    CS_IrradianceCache_ShadowTrace_WithFar and two of CS_RTDistantShadowTraceLeakPlug; the game says it itself for the other 6 of that kind.
- **Merging the ray-hit programs looked at:** 312 in the timed frame have 277 different sequences of instructions, so merging those that are alike
  but for their numbers saves 35 changes of program. Two of a family share about 70 %. A change of program by itself, on the M6 with 300
  made-up programs of one kind (300 dispatches, the same work by one or by 300): 0 to 0.03 us for small ones, 0.14 to 0.43 us for ones of 2,400 steps.
  About 900 changes in the three places are so 0.4 ms at most; the game's programs are larger, so theirs may cost more. Not worth merging for this.

## Cars close to the camera (28 December, found by the user)

- Same view, time at 1 %, traffic cleared, three vehicles of ours shown and hidden (`near-1`, two rounds, each part twice): 9 to 17 m
  away +1.2 to +1.8 ms GPU; 60 to 72 m away +0.0 to +0.4. All the game's own traffic, none of it near: 1 to 2 ms.
- Timed frames, round 1: the see-through passes +0x25d1841, +0x25d00e2 and +0x25d0db2 went from 0.31 to 1.66 ms with 42 more draws
  between them; round 2 from 0.39 to 1.23 with 60. Next to that the G-buffer pass +0x5215856: +0.5 and +1.2 ms (single frames, they scatter).
- The one pipeline new in each: 979622659c97457d+c1b239db3bb9e201 in the first, 7a9e7439bf3ff17d+fad25e8332fa74d1 in the two others, both
  into the same colour with another depth. fad25e83 is a pixel program of 12,567 lines of AIR, 74 texture reads, two long loops, no rays.
  Most likely car glass (the engine names `alphaTransmission_vehicleglass_backface_draw`); not proven by its name yet.
- Not explained by it: the flight's 46 ms on that stretch against 38 ms with the camera and time standing. Movement is still to be measured.
- Traps: at time scale 0 scripts get no turns; asking DOES_ENTITY_EXIST after a car of the raw pool ended the game; the first camera may be refused.

### The same flight with and without cars (28 December, `traffic-1`, save "Hey Arnold!", in turn, 30 s of rest between)

- With cars 23.35 and 23.77 FPS, without 25.90 and 26.28: 4.1 ms a frame. By stretch 1.5 to 7.1 ms, most from 9 to 18 s: **the slow swell of the
  flight is the cars.** Without them that stretch takes 37 to 41 ms, like the rest. The pictures show the road all but empty (a bus stayed).
- Frames over 8 ms longer than those around them: 22 and 23 with cars, 13 and 8 without. Draws 6,750 against 5,230.
- NOT the building of ray structures as such: in two flights (`spikes-1`) the extra ms of a frame go with nothing that was built, refitted or copied in
  it or the four before (r under 0.1); the fifth with the most triangles built is 0.5 ms longer.
- Timed frames, four with and four without, own ms: G-buffer +0x5215856 +1.14 with 1,089 more draws, the only large one where every frame with cars is
  above every one without. The see-through passes together +0.23. The rest is spread over many passes at 0.1 to 0.4, within their scatter. Two of the empty
  frames hold a wait of 4.8 and 7.4 ms in a small pass (+0xd9fd2d, +0x88d754), so the sums of whole frames say nothing here.
- Tools: `TURNS="flight flight_without_cars" TIMED=1 SAVE=SARC0000 scene.sh`. The autosave 0015 brings phone calls: not used any more.

### Which draws are the cars, and the tools for it (28 December)

- The GPU is the limit, the CPU side is not looked at (the user's word; the GPU waits 0.1 to 0.2 ms a frame for work outside of the sudden dips).
- Of the pipelines of the G-buffer pass +0x5215856 (117 a frame with cars, 100 without) 12 stand in at least three of four timed frames with cars and in
  none without: 8803479e+4b16d9f1, 7dee5e35+270b96ca, 71c65810+31897c49, e4f5b281+a05fe352, 9418db4a+3383b02a, c68397b3+0c6e9d15, ce220d9c+f64ffe21,
  5682cb88+ef16f2b7, 8c289769+857dfbe2, d92948c6+3f345b1d, 2bb06565+6534be80, ce220d9c+68fb2656. Eight of their pixel programs have 8,100 to
  15,500 lines of AIR with 27 to 42 texture reads. Length is not cost: to be timed.
- Order: engine names on passes and pipelines in a capture (`metal4_capture.m` names pieces by address today); the G-buffer commit captured with traffic
  in view, `gpudebug` `profile run`, `performance/commands` for the cost of each draw; then a timeline to scroll through. Tracy has no Metal 4 yet.


## Commits to the GPU, and the game's own waits (29 December, night; flights of `scene.sh flight`, ways switched every 40 frames inside one run)
- Tools: frame book `trial of N ways every 40 frames`; scratch scripts `probe2.sh`, `ways.py` (per way: gap, GPU busy, the four idle columns, and the
  difference between neighbouring blocks). Per-commit logging (`GRAPHICS_LAYER_COMMITS`) costs the many-commit way more: compare without it.
- **Lists that may run at one moment are one commit** (`SubmissionOrder::commit_ready_together`): 98 commits a frame become about 19. Against one commit
  a list: 1.00 +- 0.66 ms a frame less (`four-1`, no logging, 11 pairs of blocks). Kept as the default.
- **A GPU that has run dry gets the first list alone**, the rest behind it: 0.92 +- 0.55 ms less again (`first-1`, 14 pairs): 23.53 against 22.91 FPS,
  idle 2.5 against 3.0 ms. Kept as the default.
- NO gain, measured: the game one frame more ahead of the GPU (+1.09 +- 0.67 ms worse, removed); Sleep(1 or 2) kept exact (+0.04 +- 0.45);
  the two sleeps once a frame cut to Sleep(0) (0x1443ae2a8, 0x143a1a20f; +0.81 +- 0.81, switch `HOST_CUT_SLEEPS_ONCE_A_FRAME=1` left in).
- **Passes encoded on three more threads** (`commitInParts`, `GRAPHICS_LAYER_ENCODERS_BESIDE=<count>`, off where nothing is said): the picture ran,
  no refusals, but 0.85 +- 0.77 ms a frame SLOWER (`par-1`); "nothing handed in" rose from 1.3 to 2.2 ms. Reading: the fast cores are full, the
  encoders take time from the game's recorders. Encoding and committing is about 6 ms of CPU a frame on the submit thread either way.
- Short sleeps of the game, by where they return (own/sound.txt): 1423cf729 (main thread waits for the render thread), 141e951bb, 143a1a214,
  1443ae2ad, 14012073e. None from the recording-block pool (0x140004B06, 0x140031CE8): the pool does not run empty. Not counted: the quota path 0x140037A50.
- 0x1443ae230: method of a graphics object that sleeps `dword 0x149ae9988` ms (set to 2 at 0x1443a64dd) under a flag at 0x149ae9a04; cut = no gain.
- Mesh programs, read offline (1,371 of the frame): real triangle counts are told, no threadgroup memory, outputs 16 floats; 47 of 63 memory reads per
  program are the same for the whole draw (an object stage could read them once; not tried, needs a bounded GPU test).
- One frame's GPU time by kind (`clears-1/frame.txt`, own ms laid out in time): compute pieces of the game about 20 ms, passes about 12, upscale 2.4,
  our copies about 1.5. Dearest compute pieces: +0x357d567 2.65 ms (384 dispatches of 379 pipelines), +0xad5bed 1.82, +0x1102807 1.69.
- A limit of 4 or 12 lists a commit after the first (`lists-1`): no gain (+0.33 +- 0.91, +0.32 +- 0.44 ms); `Submitter::commit_at_most` stays, unused.
  With the first list alone and the rest together: idle 2.1 ms a frame, GPU busy 40.8, gap 42.95 ms (23.3 FPS). What is left is work of the GPU.
- A sample of the game in flight (`enc-1`, 5 s, only 172 samples a thread: `sample` cannot keep up with 130 threads, and takes minutes to name
  symbols): our native layer is 120 of 5,145 running samples, the game's translated code 2,911, Wine's waits and calls about 1,050. The panel draws
  on efficiency cores already. No hot place of ours found; the Mac has no high power mode (plain M6), low power mode is off.
- The first 1 or 4 pieces of the list a dry GPU gets, committed ahead of its rest (`pieces-ahead-1`): nothing (-0.47 +- 0.78, +0.42 +- 0.62 ms;
  the commits a frame stay 19, so such a list seldom has more pieces). `Submitter::commit_pieces_ahead` stays, unused.
- **x86's order of memory (TSO) is not what holds the frame (29 Dec).** The Mac has hardware TSO for a thread (`thread_set_x86_64_compat`, in the
  SDK's `mach_traps.h`; our FEX asks for it unless `HADRON_HARDWARE_TSO` says otherwise), but a plain process gets KERN_FAILURE and one signed ad hoc
  with `com.apple.developer.cross-architecture-support` is killed at start: a restricted entitlement (name from other projects' notes, not Apple's).
  So FEX emulates it. With `FEX_TSOENABLED=0` and a fresh code cache (`tso-off-2`, three flights): 21.7 FPS, idle GPU 3.8 ms a frame, no better
  than with it (22.6 and 3.3 to 3.4 the same morning; the Mac was warm). The first try (`tso-off-1`) reused the cache and proves nothing.
  The test's cache is kept beside the real one as `DiskCache.tso-off-test` in swap-test's prefix (434 MB; may be deleted).
- **Generated frames off, same build, one flight each (29 Dec, `no-between-1` then `with-between-1`):** without them the GPU is busy 36.4 ms a
  frame (41.5 with) but the frame is only 2.3 ms shorter (41.6 against 43.9 ms, 24.0 against 22.8 FPS), because the GPU then stands idle 5.2 ms
  a frame (2.4 nothing handed in, 1.95 while we encode, 0.8 committed and not started) against 2.35 with them: the interpolator's work lies in
  the gaps. So processor and GPU hold the frame together; less GPU work alone does not shorten it one for one. 62 % of frames still over 40 ms.
- **Where our encoding goes (timers in `commit:count:timed:`, 29 Dec, `enc-4`, `shared-1`; a frame is about 19 commits):** passes about 4.2 ms a
  frame (19 us a piece, 32 ns a word), compute 2.8 (15 us a piece, 71 ns a word), committing 2.1, opening 0.4, upload bytes 0.2, upscale 0.1.
  Of committing: the residency set 56 % (about 0.1 ms each time, in 57 % of commits: things the game makes while it streams), Metal's commit
  38 % (40 us), ending the buffer 8 %.
- Tried on it, nothing won: pieces of dispatches that follow each other share one compute encoder (`shared-1`, 90 encoders a frame fewer,
  -0.38 +- 0.41 ms; way 2 of a trial now); new allocations in a small second residency set (`young-1`, -0.42 +- 0.39; a small set's commit
  costs as much as the large one's; way 2 too). Open: fewer residency commits (make what streams from heaps that are resident already).
- What makes the residency commits (`resident-1`, a frame): about 46 shared buffers of the layer's own made and let go (13 MB), 47 textures,
  7 ray structures. Keeping the buffers for the next asker (`pool-1`): residency commits 42 % -> 29 % of commits, frame no shorter
  (-0.21 +- 0.34 ms; way 2 of a trial now). Four trials on the submitting thread's time have now won nothing: with generated frames on, the
  GPU's 40.5 ms a frame is the bound, not our encoding.
- **A frame between of our own (29 Dec, a trial: env `GRAPHICS_LAYER_OWN_FRAMES_BETWEEN`, way 1 of a trial is Metal's;
  `metal4_frames_between.m`).** A dispatch places every texel half its motion on (nearest wins, an atomic maximum), one pass reads the
  picture and the one before through it. GPU busy 40.1 -> 37.6 ms a frame (`between-2`), and the frame is no shorter by that alone
  (+0.06 +- 0.40 ms): the game's side is then the bound (idle 4.7 ms a frame). With the three savings on the submitting thread (way 2)
  one short run says 40.97 against 43.26 ms (-1.24 +- 0.91, 5 pairs): to be flown again. Picture (`GRAPHICS_LAYER_ONLY_MADE_FRAMES` shows
  made frames alone): thin trunks right since the placing pass; a near sign left a faint second copy (search for the background's motion
  widened after that, not looked at yet). NOT SAFE YET: of 7 runs with the env set, two ended in a GPU hang while loading (frames 1269 and
  1337, the same commit of the game's; in one of them our pass was not even built) and one froze after a flight with nothing owed.
- Frame between of our own, flown again: `between-5` (4 flights, 3 ways, no hang): Metal's 41.98 ms = 23.82 FPS; ours 41.69; ours with the
  three savings on the submitting thread 40.55 = 24.66 FPS, 54 % of frames over 40 ms against 66 (-0.97 +- 0.60 ms against ours alone).
  `between-6` on a slower Mac (all ways about 23.1 to 23.4 FPS): ours with savings 42.69 against Metal's 43.18; passes encoded beside
  (`GRAPHICS_LAYER_ENCODERS_BESIDE=3`) win nothing here either (-0.19 +- 0.65). So the gain is 0.5 to 1.4 ms and not the same in every run.
  Switches: `GRAPHICS_LAYER_OWN_FRAMES_BETWEEN=1 GRAPHICS_LAYER_SAVINGS=7` (build `host-between-5`); without them everything is as before.
- Its picture is NOT as good as Metal's yet (`between-look-6`, made frames alone): trunks and the near sign are right; left are a band of
  broken blocks along the screen's edge where the road leaves the picture (mended in the source after that run, not looked at), a second
  faint lamp post beside a trunk, dark blocks beside a sign high up. Nothing here is a default until the user has looked at it in motion.
- **The user's own play, 29 Dec afternoon (frame logs, not the flight; different drives, so rough):** in busy traffic (9,200 to 9,700 draws a
  frame; the flight has about 6,000) `host-between-6` with our frame between and the savings ran 21.7 to 22.0 FPS with 16 to 20 % of frames
  over 50 ms and the GPU idle 6 ms a frame; `host-good-1228-lights` ran 21.0 to 22.0 FPS with 23 to 28 % over 50 ms, GPU busy 43.6 ms.
  Lighter stretches: 25.8 and 25.3 FPS. The user called the between build a complete regression (its made frames have faults; which fault
  they meant is not known yet). The flight's 23 to 24 FPS says nothing of that traffic: measure there from now on.
- **A GPU hang while the save loads, now and then (4 of about 100 starts: `replaced-1` on `host-profiler-before`, `between-1`,
  `between-3`, `jam-held-1` on `host-night-1229`; always near frame 1270 to 1345).** Older than the batching and than our frame between.
  `replaced-1` committed a list alone and so names the piece: the compute list from +0xad5bed (647 words; in play 40 pipelines, 41 dispatches,
  22,813 threadgroups, 1.4 ms: sky radiance cache, irradiance cache requests, alpha V-buffer gather, shader bins, `CS_Alpha_Schedule`, ...).
  Not found which program of it; likely one that loops over counts that are not written yet while loading (inference).
- The user's play on `host-lights-picks` (lights + batching + first list alone + sun shadows per lane), 29 Dec: first minutes after the load
  15 to 16 FPS with 14 ms a frame of nothing handed in; then 21 to 22 FPS in traffic with the GPU busy 42 to 47 ms, as the plain lights
  build. So the three picks win nothing where the user plays: there the GPU is the bound. Long frames: 14 of 100 ms and more in 56,000
  (`slow_frames.txt`: our `show` waiting for free pictures 9 of 27 looks, a render pipeline being made on a recorder 5, the render thread
  waiting for a recorder's job at 0x1443C3D5D 15).

## 29 Dec, afternoon: where the frame stands, and three changes in the lights tree (binja-lights, branch lights-tools)
- **Held traffic is GPU-bound.** Run cpu-lights-1 (host-lights-tools, 7,824 draws): frame 37.9 ms, GPU busy 37.8, idle 0.0. The GPU is at its top step all the time (P13 = 1,735 MHz, 100 %; there is no P14 or P15), under no heat or power rule (`scratch states/watch`), and draws 12.8 W; a compute test that fills it draws 17.9 W.
- **In the user's own driving the GPU also waits:** above 9,000 draws the gap is 48.8 ms with 44.7 busy; 4.2 idle (nothing handed in 2.4, encoded 0.7, not started 0.9). Recorders have priority 31 and spend 27 % of their time on Efficiency cores, the game's workers 39 %. Wine gives threads their rank as a Mach importance, which takes them out of the service classes.
  - `GRAPHICS_LAYER_THREADS_FIRST='render|Subrender'` (metal4_threads.m) ranks them first (importance 16 = priority 47), not in way 1 of a trial. **Not measured:** the one trial drive (rank-1) stood in a menu from second 63 on.
  - Recorders: 29 % of their time in host.dll; SipHash 2.7 % of it. All maps of the layer now hash by multiply and fold (`graphics-layer/metal/src/fast_hash.rs`). Not measured.
- **Profile jam-held-5** (held traffic, 34.6 ms): scene pass 4.6, ray shading +0x357d567 2.7, upscale 2.3, material masks 1.6, +0xad5bed 1.6, bent cones 1.2, our ray models 1.1 (one top level build 0.89), +0x358fb05 1.1, sun shadows 1.1, our clears 0.9, water +0x2951ba about 1.0 with no water drawn.
- **Waits between dispatches: the plain kind where only textures of ours were written** (`pass/compute_run.rs`, `live/compute_pass.rs`). The heavy kind (`ResourceAlias`) on every wait cost 0.7 to 1.0 ms a frame (25 Dec). A run now asks it only behind a dispatch that wrote through anything but a texture the layer made, and wherever a copy is on either side. `prototypes/metal-experiments/texture-views.m`: between views of one texture (another format, one level) the plain wait leaves 0 stale texels, no barrier 80 to 252. `layer.txt` counts the waits that became plain. Build host-lights-waits. Measured: see below when done.
- **The water's simulation only while water is drawn** (`xbox-host/src/start/water.rs`). Pass 17 (0x140A8DD10 -> 0x140A8DDE0) works in every frame the game is not paused: its switch 0x1476AAABB is set by the update 0x140F6AFE0 from 0x1402E9480 alone (paused or not). The same update sets "water is on" 0x1476AAAB4, "to be drawn" 0x1476AAAB5 and "in view" 0x1476AAAB6 (visible quads of the frame, 0x1476AAB00 + slot * 0x1FE4 + 0x1FE0); 0x142623520 reads the three before the water is drawn. The detour asks the same three and leaves the work out when no water is drawn; way 1 of a trial and `HOST_WATER_ALWAYS=1` do not. Not built or measured yet; to look at: the first frames of water coming into view (foam and flow keep their old state).

## 29 Dec, evening: the three changes ended, and a look over every door (binja-lights)
- **Lighter waits between dispatches: no gain.** `waits-1` (host-lights-waits, held traffic): gap 37.98 ms, GPU 37.89, against 37.99 / 37.91
  before. Only 12.5 % of the waits asked became plain (5.4 % of dispatches write textures of ours alone). Picture not looked at. Left in.
- **The water's simulation only while water is drawn: three forms, none flown to its end.** (1) the recording function 0x140A8DDE0 left out,
  (2) the game's own switch 0x1476AAABB set by its update: both stop the game for good, every queue waiting for the frame counter another
  queue writes (`water-1` to `water-4`; the render thread stands in its wait for the GPU, 0x1424846D0). (3) the pass recorded as ever but
  without its compute dispatches (`dispatch_functions::leave_out_while`, `xbox-host/src/start/water.rs`): built, never flown; on in the build
  `host-lights-gamble` only (`HOST_WATER_ALWAYS=1` turns it off), not in `host-lights-ranks`. The piece +0x2951ba (0.74 to 1.1 ms) is hair, cloth, trails AND water: water's share of it is not known.
  The user stopped this line: too small.
- **Trap: Binary Ninja open during a run.** Its command line holds the database's name, so `pgrep -f game_scarlett_maste[r]` finds it: the
  scripts think a game runs (`water-5`: "the save does not load"), and the usual `pkill` would end Binary Ninja. Quit it before any run.
- **The recorders' block quota is not what stops them (closed without a run).** 27,600 looks at the five recorders in `cpu-lights-1` and
  `waits-1` (held traffic): none in the quota wait 0x140037A50, 12 in the functions that ask for a block. They wait for work 34 % of the
  time (0x1443C421E) and are busy 66 %: 24 % in the game's code, 29 % in host.dll (flat: tables of views about a third of it), the rest
  in ntdll, ucrtbase and the emulator. So `HOST_RECORDING_BLOCKS` wins nothing there. Not looked at: the user's own driving.
- **Threads that record and submit rank first by default** (`metal4_threads.m`: render, Subrender, ee295129; `GRAPHICS_LAYER_THREADS_FIRST=`
  empty turns it off). Build `host-lights-ranks` (with the cheap hashing and the lighter waits). NOT started once, not measured.
- **Read again before any new idea, all closed with numbers above or in `todo-gpu.md`:** GPU work beside GPU work (one set of shader
  cores), barriers (about 3 us each, 500 left), clears as the start of a pass (in, no gain), joined passes, empty draws and dispatches
  (free on the GPU), mesh outputs the pixel program never reads (the translator prunes them), top level refits (~0.1 ms), 64-lane
  programs in halves, the block quota. The pieces of the frame have no gaps between them (0.98 ms in 218 pieces, `jam-held-5`).
- **What is left that is large (held traffic, 34.6 ms of the game's work, plus showing):** Apple's frame between 3.8 ms (ours is 1.3 with
  faults the user refused); geometry of the scene pass 3.1 of its 4.6 (all draws are mesh draws; 47 of 63 memory reads of a mesh
  program are the same for the whole draw, an object stage is not tried); tracing 4.7 and the shading of rays 2.7; the upscaler 2.4
  (1.6 alone, 0.7 not explained); clouds up to 3.3 in open views. In the user's traffic the frame is the GPU's 43.6 ms and 2 to 4 ms
  of waiting for the game's side on top.

## 29 Dec, night: first measured gain of the engine patches (binja-lights, build `host-lights-gamble`)

- Build `local/play/host-lights-gamble` = `host-good-1228-lights` + cheap hashing + lighter waits + thread ranks
  by default + the water patch on (`HOST_WATER_ALWAYS=1` turns it off, `HOST_OCEAN_ALWAYS=1` the ocean part).
- Measured in held traffic, inside one run, new against "ranks off and water as built" (trial, 58 block pairs):
  run `gamble-2` frame 37.85 against 38.38 ms (+0.62 +- 0.02 ms, 26.42 against 26.06 FPS);
  run `gamble-3` 37.80 against 38.27 ms (+0.52 +- 0.03 ms). Slowest 1 % the same (40.8 / 40.5 ms).
  Ranks and water are not told apart by these runs. The picture was not looked at; water in view was not
  flown (the patch then runs the game as built).
- The water patch leaves out 27 dispatches a frame while no water is drawn (said in out.txt).
- The ocean detour at 0x140E12E00 left out 0 dispatches at its first call in `gamble-3`: that function does
  not record the 19 ocean dispatches of the step table (or not at first). Unknown which; no gain seen from it.
  The mipmap groups at +0x56bba (0.37 ms) are still recorded.
- Run `gamble-1` ended while loading (Metal commit error at frame 1304, before the patch is active at frame
  3000): the known rare load fault, the next two starts were clean.
- Not done, would change the picture: draws of the water pass (foam history would clear), wind field every
  other frame (about 1 ms), light caches every other frame.

## 29 Dec, late: own interpolator ported from FSR 3, and what the loader's entitlement gives (binja-lights)

- **Own frame interpolator, new** (`metal4_frames_between.m`, shaders in `metal4_frames_between_own.h`; a sub-agent's
  port of AMD's FSR 3 frame interpolation, FidelityFX SDK 1.1.3, MIT; no optical flow stage; off by default, on with
  `GRAPHICS_LAYER_OWN_FRAMES_BETWEEN=1`; way 1 of a trial is MetalFX). Build `local/play/host-lights-interp`
  (= `host-lights-gamble` + this).
  Offline bench (`prototypes/metal-experiments/frames-between.m`, synthetic street): within about 1 dB of MetalFX
  against the true middle frame, 1.06 against 3.21 ms.
  In the game, run `interp-1`, held traffic, trial inside the run (59 block pairs): own interpolator + ranks + water
  36.00 ms (27.78 FPS) against MetalFX with water as built and no ranks 39.12 ms (25.56 FPS): 3.35 +- 0.04 ms a frame,
  of which about 0.5 to 0.6 is ranks and water (runs gamble-2, gamble-3). Slowest 1 %: 41.8 against 44.1 ms.
  No hang, no fault in this one run (the old own path hung while loading in 2 of 7).
  NOT looked at: the picture in the game. Things without motion vectors (smoke, moving shadows) are blended half and
  half; that is where it would differ from MetalFX. The user judges it.
- **The loader's entitlement** (corrects the note of 29 Dec on TSO above): `bin/wine` re-executes itself as
  `lib/wine/aarch64-unix/wine.app`, CodeWeavers' signed loader with `com.apple.developer.cross-architecture-support`.
  So the game already runs with hardware TSO: FEX's call `thread_set_x86_64_compat(true)` succeeds there. Proved with a
  memory-order test (native: 0 breaks with the switch on, 121 to 155 million in 2 s with it off; as x86-64 code through
  FEX: breaks only with both the hardware switch and FEX's own emulation off). The earlier "plain process gets
  KERN_FAILURE" held for a standalone test program only. Files: scratch `crossarch-demo/`, write-up for a gist in
  scratch `gist/` (not published).
- CrossOver Preview ships Apple's `CrossArchitecture.framework` (Rosetta's JIT in-process) behind the same backend
  interface as FEX. Swapped into our Wine (`local/toolchain/wine-arm64-crossarch`, a clone; its loader was later
  re-signed ad hoc for a test and does not start the game) it hung: `ulock_wait failure: 105`. Not followed further.
- Hardware TSO is per thread and stays on while such a thread runs native code (our layer, Wine). Not measured what
  that costs the recorders.
- FEX and TSO, offline bench (scratch `crossarch-demo/membench.c`, one thread of loads, stores, pointer chase as x86-64):
  hardware on 102 ms whether FEX's own emulation is on or off; hardware off with FEX's emulation 138 ms; both off 102.
  So our FEX already drops its emulation when the hardware switch works, and the game has nothing more to gain there.

## 29 Dec, 20:15: what the user's own play says (no run; frame book of the story, `local/play/run-test/own/frames`, 27 Dec build)

- 104,635 frames in the world: mean frame 50.6 ms, median 49.8, 99 % 72.5. Only 3.9 % under 40 ms.
- It is the GPU: busy 45.7 ms in the 40-50 ms frames, 53.1 in the 50-66 ms ones; idle time under 1.5 ms there. Only the
  3 % of frames over 66 ms have real idle time (about 10 ms, "nothing handed in" 6.9): those are CPU-side.
- GPU time hangs only weakly on the draw count: 40.6 ms + 1.44 ms per 1,000 draws (correlation 0.34; 45.1 ms at 3,000-4,000
  draws, 54.2 at 10,000-11,000). So the fixed work of a frame (lighting, rays, upscale, generated frame, post) carries the
  play, not the geometry. Leads on fixed blocks count for more than the held-traffic scene shows.
- The story's settings differ from the test folder's only in `least_anisotropy = 16` (and the look of "her"); sizes and
  densities are the defaults in both (2560x1440 shown, 1344x756 drawn, people and cars 0.5). `docs/engine/upscale.md` still
  says 2304x1296.
- Not known: the same numbers for a lights build. No frame book of the user's play with one is on disk.

## 29 Dec, 21:30: own interpolator, where it stands (binja-lights; builds host-lights-interp, -2, -3)

- The user played `host-lights-interp` and refused the picture: many faults when the camera turns round the character.
  Cause found: the game tells near 10000 / far 0.15 with reversed depth and the port used them as given, so near and far
  were swapped and both pictures were blended beside every near thing. Fixed (`nearOf`/`farOf`), build `host-lights-interp-2`.
- Real frames (dump hook `GRAPHICS_LAYER_BETWEEN_DUMP`, `..._DUMP_PLAN=first,spacing,bursts,frames`; scene pan, 60 frames):
  ours equals MetalFX by eye, 46 to 52 dB; motion vectors right in sign, unit and scale. But at most 5 pixels a frame.
- Letterbox of cinematics: grey line at the bar gone (the game's marker depth 1.0, motion -10000 is passed through),
  build `host-lights-interp-3`. Not run in the game.
- Harder synthetic bench (orbit 45 to 190 pixels a frame, walking figure, broken figure vectors, moving shade), figure region,
  PSNR against the true frame: ours loses to MetalFX in all eight, by 0.1 to 1.8 dB (worst: broken figure vectors 27.4
  against 29.2, slow orbit 34.0 against 35.7: a wrong line in the gap between the legs).
- FSR 3's optical flow ported too (`GRAPHICS_LAYER_OWN_BETWEEN_FLOW=1`, off): closes part of the gap (shade edges), but
  costs 3.4 ms: ours with flow 4.61 ms against MetalFX 3.88, ours without 1.18. Does not pay as ported.
- So: not a match of MetalFX yet. Open: a dump on foot with a fast orbit, and one while driving (the user at the wheel);
  whether skinned bodies, hair and cloth have right vectors in this engine.
- The dump's missing made frames after present 5000 in `interp-3`: the trial (TRIAL=60) had begun, way 1 is MetalFX.

## 29 Dec, 23:00: interpolator variants, dip recorder, the compute graph (binja-lights)

- Own interpolator, best cheap form: `GRAPHICS_LAYER_OWN_FRAMES_BETWEEN=1 GRAPHICS_LAYER_OWN_BETWEEN_VARIANT=7
  GRAPHICS_LAYER_OWN_BETWEEN_FLOW=3` (three changes to the mask, optical flow at a quarter of the picture): 1.70 ms against
  MetalFX 3.88 in the bench; figure region of the eight hard scenes: equal or ahead in 4, within 0.25 dB in 3, behind by
  0.7 to 0.95 dB with broken figure vectors (a thin thing in front of a textured one: FSR 3's block flow is too coarse).
  Mean gap -0.08 dB (plain port -0.96). With flow on, the edge of a cinematic's bar gets worse (blocks straddle it).
  Variant 2 is a rule of the agent's own, variant 4 drops FSR's edge guard. Build `host-lights-interp-4` (also holds the
  dip recorder). Never run in the game in this form.
- Dip recorder: `own/dips.wanted` (minutes, 10 unless said, at most 90) makes `own/dips.txt`: the threads' stacks from
  120 ms before each moment no frame was shown for 60 ms until 40 ms after its frame; at most 400 dips or 64 MB.
  In builds `host-lights-dips` and `host-lights-interp-4`. Never run.
- Pass 36's "neural network": a general compute graph (`compute_graph_ops` at 0x14570C130; jobs put in line by
  0x1406E9820, called from 0x1406E9390 through a table, run by 0x144E7F410; two lists of 0x400 jobs of 0x68 bytes at
  0x1498FC320, swapped each frame by 0x145590B70). About 110 tiny dispatches, about 0.3 ms. What it feeds: not found.
  The wind field beside it (13 dispatches over 128 cubed cells, 10 pressure steps) is about 0.7 ms.
- The story still starts `host-good-1227-keys` (`local/story.sh`); the lights commit holds that checkpoint.

## 29 Dec, late night: real orbit round the player (run interp-5)

- New script `local/trainer/menu/scripts/orbit.cpp`: a camera circles the player where the save put them, 10 s at a
  quarter turn a second, 10 s slow, 10 s with the distance swinging. 26.7 frames a second with our interpolator
  (variant 7, quarter flow).
- Real frames, ours against MetalFX (no true middle frame exists): slow phase no difference seen; fast phase both show
  a band of about 36 px beside head and shoulder (ours a thin dark arc and a striped ghost of the hair, MetalFX coarse
  blocks and a cut-out ghost). Variant 7 removes the one fault only plain ours had (a smear left of the head).
  The quarter flow adds almost nothing on real frames. The player's motion vectors are right within 1 px (standing).
  Not judged: walking, cloth in motion, the shadow, driving.
- The run faulted as the game closed (0x1b477bf30: an address in macOS's own libraries, not game code), cause not
  found. Build `host-lights-interp-5` has one watcher thread instead of two. Not for the story until a clean close.

## 30 Dec, early: forced candidates in ray queries: closed

- Dumped with `metal-objdump --disassemble` over the 2,682 libraries of `local/air/compute-new` (about 25 s); scripts and
  the list of every query (mask, culls, forcing) were in the session's scratch folder `rays/` (not kept).
- 14 programs hold 40 query sites that force every triangle to be a candidate. None reads a texture there. Mask 0xFF:
  one facing commits, the other only leaves its nearest distance, both compared after the loop. Masks 0x58/0x48: a
  116-byte record per geometry + instance contribution decides by flag bits (0x1000 skip, 0x800 and 0x3C000 record
  and go on, 0x100/0x200 with the facing). An opaque triangle would stop rays that now pass: the forcing is needed.
- One narrow way left, not built: geometry whose record has 0x100 and none of the others behaves as opaque in the
  0x58/0x48 queries; needs the layer to read the records, and a scene to know the share.
- The user's play (27 Dec build) by frame time: 40-50 ms 4,400 draws GPU 45 ms; 50-66 ms 6,500 draws GPU 53;
  66-90 ms 8,200 draws GPU 59; over 90 ms (0.1 %) 34 ms of GPU idle. The dips are dense scenes.

## 29 Dec, 21:35: ray build options, and the dip recorder made safe (binja-lights)

- The game's ray structures by options (said once each by the layer now): update alone; none; fast trace; compaction
  + fast build; update + compaction + fast trace; update + compaction + fast build; compaction + fast trace. So the
  game asks fast trace itself for much of the world. `GRAPHICS_LAYER_RAYS_FAST_TRACE=1` (bottom levels never updated
  and without a preference become fast trace): run rays-2 held traffic 38.45 ms, no gain against 37.8 to 38.3 of the
  runs before (other runs, not a trial). Closed; the switch stays off.
- Dip recorder: looks all the time (every 5 ms) faulted the game in two runs of two (rays-1 at frame 1760 while
  loading, dips-1 at frame 3106 as it began). Now it waits for frame 3000 and looks only while a frame has stood
  for 60 ms (so nothing from before a dip). Build `host-lights-dips-3`; run dips-2 (flight, 24.9 frames a second):
  no fault, and no frame stood 60 ms, so no dip was written yet. Builds host-lights-dips, -dips-2, -interp-4,
  -interp-5 and -rays hold the faulty form: `dips.wanted` must not be used with them.
- The fault of interp-5 at its close (0x1b477bf30) is still unexplained; no `dips.wanted` was there.

## 29 Dec, 22:10: forced candidates, the surviving way counted: closed

- The records of 116 bytes are a view of structures (found by the layer as the largest view of that structure size:
  1,900,544 bytes at 0xdfef6a400 in run solid-1). In cef34301c5195b73 they are view 13 of the table of root word 4;
  root offset 96 is the top level's header, not the records.
- Counter `GRAPHICS_LAYER_RAYS_COUNT_SOLID=1` (`graphics-layer/src/rays/solid_count.rs`, build host-lights-solid, off
  unless set), every 300th top level, instances that meet mask 0x58: of 2.9 million triangles the game calls 2.58
  million opaque, and only 133,000 to 623,000 of those (5 to 24 %) have a record that commits both facings (0x100
  and none of 0x1000, 0x800, 0x3C000, 0x200). The rest are one-sided: their back faces must let the ray through.
- So the queries cannot obey the game's flag (back faces would stop rays), and a flag of our own for the solid
  ones would change the queries that already obey flags. Closed.

## 29 Dec, 22:00: the story build like for like, and night

- Orbit scene, story build host-good-1227-keys: 23.49 frames a second (42.6 ms) against 26.73 (37.4 ms) of the
  lights line with our interpolator (run interp-5). About 2.7 ms of the 5.2 are the interpolator by the bench, the
  rest not told apart. So the 45 to 59 ms of the user's own play are their routes, not mainly the build.
- The benchmark scenes take an hour and a weather now: `DEFINES="-DHOUR=22"` (and `-DWEATHER='"name"'`), 13 and
  sunny unless said. Held traffic at 22:00, build host-lights-solid: 40.93 ms (24.4 frames a second, 7,404 draws)
  against 38.13 at 13:00 (run solid-1, 7,302 draws): night costs 2.8 ms here. Other runs, one each, not a trial.
  A run's name must be new: sample-run.sh refuses silently when the benchmark folder of that name stands
  (night-1 read an old run's frames).
- Next: the profiler on the night scene (which steps grow), then rain.

## 29 Dec, 23:10: night against day, profiled (profiles night22-c and day13-c, build host-profiler, held traffic)

- `DEFINES="-DHOUR=22" WIRED_LIMIT=6100 zsh local/tools/profiler/profile.sh <new name> host-profiler held_traffic`.
  The lights-line builds write no commits file, so the profiler fails on them. Names must be new, also in
  `local/recordings/benchmark/<name>-before`.
- Whole frame 35.33 ms at night against 34.19 by day (24 frames each). What night adds, by place:
  - **compute +0x325c499: 1.86 against 0.30 ms.** One piece of 1.67 ms: culling for the shadows of local lights
    (CS_BatchCull..._ParaboloidShadows) and 10 dispatches of CS_DepthCopy (83fc429bf4004a76) with **20 texture
    copies** and 72 barriers, 16,400 thread groups in all. The copies are the layer's: a program may not write a
    depth texture in Metal, so the plane is copied into a texture of numbers in front and back behind
    (`live/written_depth_planes.rs`); the shadow maps are 2048 and 1024 squared and are drawn into by passes, so
    both copies are made every time. The dispatches themselves are about a million texels. Likely over 1 ms of
    this is copying. LEAD: know what CS_DepthCopy writes (its program was never met by day, so no library of it is
    kept) and do it as one pass that writes depth, or copy only its rectangle.
  - render pass +0x6ee85d: 0.90 against 0 (the local lights' shadow maps drawn, 19 passes).
  - compute +0x1428ec9: 0.59 against 0.05 (shadow masks traced for local lights).
  - render pass +0x35ceeda: 0.55 against 0.03 (one draw of 6,992 light shapes into the clusters).
  - Day has instead: +0x111c69d 1.04 (sun shadows), +0xad5bed 1.78 against 0.65, +0x5215856 4.65 against 4.00.

## 29 Dec, 23:25: the copy in front of a dispatch that writes a whole plane of depth: 1.4 ms at night (binja-lights)

- What writes planes of depth every frame (run depth-say-2, `GRAPHICS_LAYER_SAY_DEPTH_DISPATCHES=1`): one program with
  8 x 8 threads in 84 x 48 groups on 1344 x 756; one with 64 threads in 168 x 95 groups on two planes of 1344 x 756;
  the depth upscale, 8 x 8 in 320 x 180 on 2560 x 1440 (its copy in front is left out already); and at night
  CS_DepthCopy, 16 x 16 threads in 32 x 32 groups on 1024 x 1024 (16 x 16 on 512, 64 x 64 on 2048): half the plane
  in each direction, so a thread writes two by two texels.
- `GRAPHICS_LAYER_DEPTH_NO_COPY_IN_FRONT=1` (off unless set; way 1 of a trial keeps the copies), build
  host-lights-depth-3: no copy in front where the threads cover the plane (one a texel, one a block of two by two,
  or one a texel along a line). Held traffic at 22:00, trials inside the run: depth-trial-1 40.10 against 41.48 ms,
  saved 1.38 +- 0.05 ms (21 pairs); depth-trial-2 below. 60 pictures over the ways show no change that goes with
  the ways (the one jump is a message of the game's). NOT PROVEN exact: a program that leaves texels out would get
  old ones back. To prove: read the four programs (their libraries are kept under blake3 keys, not found yet).
- By day the three programs of 1344 x 756 lose their copies in front too: not measured by day yet.

## 29 Dec, 23:35: copies back together: nothing; the user plays the story on host-lights-depth-4

- depth-trial-2 (night, the copy in front left out): 38.29 against 39.69 ms, saved 1.40 +- 0.07 (14 pairs).
- `GRAPHICS_LAYER_DEPTH_COPIES_BACK_TOGETHER=1` on top (depth-trial-3, build host-lights-depth-4): both together
  save 1.38 +- 0.07 ms (42.29 against 43.69, 19 pairs): the same as the first alone. Left off. No change in 60 pictures.
- 23:31 the user's story was started on host-lights-depth-4 with GRAPHICS_LAYER_OWN_FRAMES_BETWEEN=1,
  GRAPHICS_LAYER_OWN_BETWEEN_VARIANT=7, GRAPHICS_LAYER_DEPTH_NO_COPY_IN_FRONT=1 (water patch on by itself), at the
  user's word. play.sh's start limit of 5,120 MB wired refused twice at about 5,200 (idle was 5,100 to 5,240 all
  day): started once through a copy with 5,600, the copy deleted. Open: what the user sees at night.
- 23:40, a weakness of the check: the trials stood nearly still (time 0.01), and a texel a program leaves out would
  get the depth of the frame BEFORE back, which shows only on things that move. So the 60 pictures prove little.
  The rule for threads in a line is taken out of the source (not built; host-lights-depth-4 has it). To do: the
  check in a moving scene (orbit or flight) with pictures by way, and the programs read.
- 23:50, the programs were read already (docs/textures/texture-memory.md, 25 Dec): CS_DepthCopy stores every block of
  two by two and never reads what it writes: leaving its copy in front out is EXACT. CS_DepthUpscale writes every
  texel: exact (was left out already). But the programs on 1344 x 756 (CS_MaterialTilesInitial,
  CS_GenerateMaterialMasks, 8 x 8 threads; and the one of 64 in a line) load from views they write: for them the rule
  is WRONG, and host-lights-depth-4 (and -3) has it; the user's story ran on it from 23:31. Source narrowed to
  groups of 16 x 16 (DepthCopy) and one thread a texel; not built yet. The 1.4 ms is to be measured again with
  the narrow rule: how much of it was the wrong part is not known.

## 30 Dec, 00:15: host-lights-depth-6 (built, not run): the same plane again, and who makes the frames between

- `GRAPHICS_LAYER_DEPTH_SAME_PLANE_AGAIN=1` (off unless set; exact by reasoning, not run): where the copy back of a
  plane was the last thing a compute run recorded, the next dispatch that writes the same plane through the same
  numbers gets no copy in front (the numbers hold it). Meant for the programs of the material tiles and masks on
  1344 x 756, which follow each other every frame, by day too. NOT KNOWN whether the second writes a plane of the
  first: the count of copies in a frame will say.
- The copy in front left out (`GRAPHICS_LAYER_DEPTH_NO_COPY_IN_FRONT`) now only for CS_DepthCopy's shape and one
  thread a texel (since host-lights-depth-5).
- The layer says once who makes the frames between ("layer: frames between are made by ...").
- The user, 30 Dec 00:05, playing host-lights-depth-4 with the own interpolator (variant 7): good; banding only when
  the camera circles the character very fast.
- To do with the first run: night trial of depth-6 with both switches against none, pictures in a scene that moves.

## 29 Dec, 23:55: the user's own play, read from the running game's file of frames (read only)

(The two entries above marked "30 Dec, 00:15" and "00:05" were written at about 23:50 and 23:45 on 29 Dec.)
- local/play/run-test/own/frames/book.txt.frames, host-lights-depth-4, own interpolator: 4,186 frames in the world:
  mean 40.8 ms (24.5 FPS), but 17.7 % of frames over 50 ms and 46 % over 40.
- THE GAPS JUMP: deviation of the gap 11 to 12 ms (5 % of frames at 20 to 27 ms, 95 % at 61 to 65), where every
  benchmark of mine has 1.2 to 3.1 ms (still scenes, flight dips-2, orbit interp-5 with the own interpolator).
  Row of gaps: 37 21 26 37 36 54 33 31 28 39 33 38 50 36 34 37 22 58 29 22. So the user's "dips to 15 FPS" are
  single late frames in a row whose mean is 36 to 41 ms, not seconds of heavy load.
- With 2,700 draws the GPU still needs 36 ms: most of a frame does not depend on the count of draws (about 1 ms a
  thousand draws on top).
- What my test folder has and the story folder does not (settings.toml): `people = 0.5`, `cars = 0.5`,
  `least_anisotropy = 1` (story: 16), `everything_ahead = false`; the story also has `lucia_as`. So every benchmark
  of this session ran with half the people and cars of the user's play. FIRST SUSPECT for the jumping gaps: the
  simulation with all people and cars (CPU side: frames handed in unevenly); then 16x, then input.
- To do: one held_traffic and one flight with the story's settings (people and cars not set, 16x) and the gaps'
  deviation beside the old runs; the dip recorder at 50 ms in such a run (test folder, not the story).
- 23:59, the same file, 6,462 frames: the GPU is never idle (idle under 0.4 ms up to gaps of 45 ms, 2.3 ms at 50 to
  66), and a long gap is followed by a short one whose sum is twice the mean (62+13, 54+33, 58+29). "gap" is taken
  on the CPU where the game presents (frame_book/every_frame.rs), not where the picture is shown. So: the GPU
  works evenly on frames that lie in a queue, and the GAME HANDS THEM IN UNEVENLY. Not the people and cars making
  the GPU slower: the CPU side arriving in jumps. What that does to the eye: each frame's step of time in the world
  is uneven (62 ms of movement, then 13), shown at even distances: judder; and the overlay counts these gaps.
- slow_frames.txt (48 frames over 100 ms): in 33 the render thread stands in the game's wait for a fence value
  (0x144fb0ad0: monitorx/mwaitx loop, ours: pause, then a yield; called from 0x140cd7557 < 0x1424747af).
- Suspects, none tried: the fence value reaching the game late or in bunches (the layer's end-of-commit handler);
  the interpolator's holding of the present; the simulation of all people and cars. To find: dip recorder at 50 ms
  in a test run with the story's settings; and a column "shown at" (the drawable's presented time) in the frames.
- 30 Dec, 00:05: proof the story runs the own interpolator: layer.txt of the running game counts "frames in
  between: shown 8478 ... interpolators made 0" (no MetalFX interpolator was ever made). The user: it feels choppy
  beside MetalFX's. Both are shown by the same code (metal4_screen.m `put`: the real frame after half the mean
  pace), so the difference is in the picture or in the cost, not in when it is shown: not found yet.
  A live switch exists: "trial of 2 ways every N frames" into own/frames/book.txt.wanted (way 1 = MetalFX).
- Source, not built: `GRAPHICS_LAYER_PAYING_FIRST=1` (platform/start.rs): the paying thread at the rank of what the
  user sees. `GRAPHICS_LAYER_SCREEN=<file>` exists already and writes when each picture is on the screen: use it in
  the first run with the story's settings, beside the gaps.

## 30 Dec, 00:45: ghost at the user's car, disk, commits

- Committed: main 4aabde94, lights-tools c9079d54 (= host-lights-depth-7). Uncommitted in binja-lights since: the
  rule of a neighbour's vector (variant bit 8), capture on demand, in build host-lights-depth-8.
- Disk was full (5 GB): deleted scratch dumps, swap-test's programs and finished caches, 78 experimental builds,
  target/debug and trial, host-runs and profiles, five worktrees; 61 GB free. Left: local/openvi/game 281 GB,
  local/winmac-game 209 GB (the user's to decide). The folders beside binja (binja-lights, binja-scrubbed, the
  look folders) were gone from the disk too, not by me; binja-lights made again from its branch. binja-scrubbed
  is to be made again before anything is shared.
- The user's picture (~/Desktop/ghostinh.png, own interpolator, driving): a dark box on the road under and behind
  the own car, about as high as half the road's motion. Reading: the car's shadow (and the dark under it) lies on a
  road whose vector is the road's, so it is moved with the road by half a frame each way. Only the own car stands
  still on the screen over a road that runs. The user says it is the bumper itself too: then the mask "seen
  before" fails where road comes out from behind the bumper. NOT PROVEN: no frames (the capture of 00:16 wrote
  nothing, the disk was full).
- Tried for it, off unless variant bit 8: where the pictures disagree along the game's vector (15 % of the brighter),
  the vectors found 2 and 4 half-vectors away are tried, the one where they agree (under 0.4 of that) is taken.
  Bench scenes fast and drive get slightly WORSE with it (21.22 to 21.01 dB, 29.46 to 29.27): false hits; those
  scenes have no car that stands still over a running road.
- Capture on demand: with GRAPHICS_LAYER_BETWEEN_DUMP=<folder> set, a file `now` in that folder starts the bursts
  (looked for every 30 presents). The story runs on host-lights-depth-8 with it since 00:37; the user says "now".
- From the web (AMD's pages): the swapchain shows the made frame, then the real one, half a moving mean apart, from
  a thread of high rank that waits for the GPU: as ours does (metal4_screen.m). 25 FPS does not fit 120 Hz: half
  of 40 ms becomes 16.7 and 23.3 ms. The user finds ours choppier than MetalFX's: not explained (same showing code).
- play.sh takes its start limit from WIRED_LIMIT (default 5120); one.sh takes a start screen of 11 draws too.

## 30 Dec, 01:00: the second bumper found and fixed; where the memory goes

- CAUSE of the ghost at the own car (the user's frames, dump-user 4447: a second bumper with exhausts on the road
  below the car; MetalFX clean): the mask's test by depth holds the distance a place has NOW (the field's nearness
  is of the picture now) against what stood at its other end before. Road that comes towards the camera was
  farther then, by about as much as the bumper is in front of it: "seen in both", and half of the bumper is mixed in.
- FIX, variant bit 16 (`VARIANT_MOTIONS_AGREE`, maskOfTheFrame): an end is not seen where the motion of the thing
  found there (dilated motion before / now) differs from the place's by more than half the larger plus 2 texels.
  dump-user, the car against Metal's: 4447-4449 32.4/32.5/34.7 to 37.8/37.9/38.1 dB; 3847/3848 lose 2 dB (not
  looked at). Bench against the truth, variant 7 to 23: drive 29.46 to 29.81, fast 21.21 to 21.27, orbit-fast
  28.63 to 28.61, walk 30.50 to 30.45. Build host-lights-depth-9 (GRAPHICS_LAYER_OWN_BETWEEN_VARIANT=23). Bit 8
  (a neighbour's vector) stays off: it made the bench worse.
- WinMac upstream met the same (commits 6e2493c, e135b6e, 765af68: "the road behind the car stays whole"): its
  own synthesis step that checks each motion against both pictures (fg-settle), about 0.4 ms. Reference only.
- MEMORY (a sub-agent, from footprint and layer.txt of the running game; files in scratch ram/): footprint 18.8 GiB
  (the overlay's 20.2 GB is the same number in GB). No growth in two sessions of 20 min: "ballooning" not confirmed.
  1. the game's page pool as three sections wired whole: 6.69 GiB, up to 2.8 unused in the world
     (metal4_memory.m:23, memory/book.rs:475); stock backs it in steps of 32 MiB and gives empty ones back.
  2. commits resident whole at the first byte: about 2.1 GiB wired and never written (book.rs:375, 693).
  3. targets share no memory: 2.11 GiB, about 1 GiB to gain with placement heaps (metal4_target_textures.m:68).
  4. upload blocks of 4 MiB never freed: 0.73 GiB, the one suspect for growth (metal4_work.m:103).
  5. ray triangle pool 512 MiB fixed; 1.15 GiB of small per-texture objects (not understood).
  Textures are NOT kept twice in this line, except small ones (0.45 GiB).

## 30 Dec, 01:20: the interpolator read through; the engine's camera; the submit ring; builds

- CAMERA: the engine's "final rendered camera" is at 0x14A02CF40 (three vectors of 16 bytes, at +0x30 the place
  packed with its tile of 32 units, at +0x50 the angle in degrees); its own reader is 0x14520BD90, the place alone
  0x144F2B0E0 (VISE's notes had +0x30 and +0x50). `GRAPHICS_LAYER_CAMERA_AT=14A02CF40` puts the 96 bytes into each
  dumped frame, as read when the upscale kept the planes and when the picture is shown. OPEN: which frame the words
  are of at those two moments (from a dump, against the motion of things that stand); then the exact test of
  "hidden before" for the world (the distance a place had a frame ago, from the two cameras), which needs no
  motion of the frame before (the user: the ghost fix does badly in a crash or hard braking).
- SLOW FRAMES: 0x140cd7557 is behind the call of 0x1401F6330, the one way into the submit thread (ring of 96
  places, semaphore of free places 0x1475DF2A0). So where the render thread "stood in the fence wait" it waited
  for the submit thread, not for a fence: GRAPHICS_LAYER_PAYING_FIRST is probably beside the point. In two play
  sessions of 30 Dec after 00:50 no frame over 100 ms outside loading.
- THE INTERPOLATOR, READ (not timed): about 240 MB moved a made frame at 2560 x 1440 (RGBA8), about 110 needed.
  * NOT DETERMINISTIC (found, fixed): a secondary walk ends at the fourth primary it meets, and whether a primary
    stands yet is a matter of thread order: the same two pictures gave frames that differ in 2-3 % of texels, up
    to 85/255. `..._TWO_FIELDS=1` (primariesOfTheField, secondariesOfTheField): 0 texels differ between runs.
  * `..._BY_KERNELS=1`: the frame by a kernel of four texels a thread that writes level 0 of the colour pyramid
    too, inpainting by a kernel that writes only its texels, all in the one encoder (was: pass, encoder, pass that
    loads and stores the whole picture). Against the old way with the same uv arithmetic: 4,949 texels of 3.7 M
    differ, all by 1/255.
  * `..._OTHER_PICTURE=1`: the picture before is read in the game's other back buffer (two, used in turn), no copy.
    NOT RUN.
- DIAGNOSTICS, READ: the host's watched calls are about 5,200 a second (cold); the gates' call counter is off in
  the game (CallCounting::NotCounted); the layer counts per list, 69 shared counters, none per draw. No gate built.
- LTO: CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 builds (host.dll 9.1 to 8.4 MB). NOT RUN.
- Builds: depth-9 ghost fix; depth-10 + camera in the dump; depth-11 + by kernels, two fields (the user plays it
  since 01:09 with both on); depth-12-lto = 11 with LTO; depth-13-lto + other picture.
- A memory change (upload blocks shared) was written and taken out again at the user's word: no memory work that
  can touch frame times.

## 30 Dec, 01:30: the engine's two sides of the camera (read from the code, no capture yet)

- The one store of the final rendered camera is 0x145DB2BD0 (copy by 0x1453AF8B0), called once, at 0x140A81BEE in
  the function about 0x140A81900. The same function copies a view of 0x730 bytes to 0x14A94BBB0 + slot * 0x730 and
  a camera frame of 0xB0 bytes to 0x14A94D870 + slot * 0xB0 (base + 0x1CC0, so four slots), slot = [0x14A210D10].
- Two slot numbers stand side by side: 0x14A210D10 (184 places read it) and 0x14A210D14 (217 places). The writer
  takes D10, so D10 is the side that prepares a frame and D14, by elimination, the side that draws it (NOT read in
  a running game yet). 221 places take the base of the views; some take the slot from a word of the thread
  (0x14004BA8C: gs:[0x58]), the engine's usual two buffers between update and render.
- For the interpolator: when the upscale keeps the planes (render side), the camera of the picture is
  slot [0x14A210D14]; the one before must be kept by the layer, the other slot is being written for the next frame.
  In a view, +0x6F0 and +0x6F4 are two floats read together (0x14004BAA1); the rest of the 0x730 bytes is not read yet.
- Capture: build host-lights-depth-14-lto,
  GRAPHICS_LAYER_DUMP_MEMORY=14A02CF40:60,14A210D10:10,14A94BBB0:1CC0,14A94D870:2C0
- Scans without Binary Ninja while a game runs: llvm-objdump of the toolchain on a link with a neutral name
  (scratch dis/engine.bin -> local/game_scarlett_master.original.exe), piped through grep; about 3 minutes a scan.
- The mod menu's key is F4 or Insert, not F10 (F10 is stock WinMac's page).

## 30 Dec, 02:00: cameras confirmed, daylight band under the car

- Capture `dump-user4` (20 frames, with `GRAPHICS_LAYER_DUMP_MEMORY`): the camera of the picture being drawn is
  the frame at 0x14A94D870 + slot*0xB0 with slot = [0x14A210D14]. Reprojecting standing texels with the two
  cameras matches the game's motion to 0.005 texels (median of 433). Angle at +0x50 = the angle told to the upscale.
- Variant bit 32 (cameras): exact distance-before for standing places; needs `GRAPHICS_LAYER_ENGINE_CAMERAS=1`.
- Daylight band under the bumper: a hole (behind the car before, past the bottom edge now) filled by the blur of
  bright road. Variant bit 128 takes what stands on the screen there when both pictures show the same light.
  On dump-user4 the only texels it changes are that band. Bit 64 (brightness correction) and the optical flow
  did nothing visible for it; 64 stays off.
- In-game variant to use: 183. Build `host-lights-depth-18-lto` (not run in the game yet). F10 cycles ours,
  Metal's, none (works, seen in the log).
