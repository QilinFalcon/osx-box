# GOAL

Read this first, at the start of every session, after every context compaction, and before any design decision. The user decides what changes here. Progress does not belong here: it is in `graphics-layer/README.md` (status table) and `git tag`.

## What we are building
A layer that takes over `rage::sga`, the game's own graphics layer, and drives Metal 4 directly:

    sga state -> our translation -> one Metal 4 list per pass -> its place in the submission order

It is NOT done when the game merely stops calling D3D12. D3D12 must be gone from the path, also under another name:

    wrong:  sga -> D3D12-shaped steps -> WinMac's D3D12 translation -> our layer -> Metal

## Architecture that must hold
1. We read what the game has bound, keep our own state tracking, and do not copy the game's bookkeeping.
2. A pass is taken over whole: all its commands ours, or all WinMac's.
3. WinMac supplies only: pipelines; resources and views (addresses, textures, heap entries); our place in the submission order; and, for checks only, what it did itself.
4. D3D12-shaped types live only in `coexistence`, marked temporary, and get deleted.
5. The Metal side knows nothing of the game image; discovery knows nothing of Metal. Dependencies go one way.

## Long-term goal (the user, 24 Dec 2026)
WinMac's graphics go away, except its shader pipeline (`winmac-shader`, and what it needs to make Metal pipelines). Graphics and textures, with their loading, go through our own native macOS layer. Controls, saves, sound, files and the loader stay on WinMac for now.

The user again, 24 Dec 2026: "lets not inherit winmac tech debt we only need their rdna to msl for shader". So:
- The only part of WinMac meant to stay is its shader translation. Every other thing we take from it is scaffolding with an end: a module is finished when WinMac's service for it is gone, not when our code runs beside it.
- We do not copy WinMac's workarounds, structures or names into `graphics-layer/`, and do not extend its services beyond what a check or a takeover needs now. If WinMac does something odd, find out what the game or Metal requires and write that.
- While passes of WinMac and ours share a frame, its order of submission, textures and memory have to be shared too. That is why they go one at a time and not all now.

The user, later on 24 Dec 2026, and this settles what was open: "need to get complete rid of winmac completely except " Shader translation" we want our clean elegant code not their shit heap". So:
- WinMac's graphics go except its shader translation: queue, bridge, memory, textures, heaps, present, upscaling, ray tracing.
- **Stays on WinMac for now** (the user, later the same day: "nooo HLE level stuff like controls, saves, sound, loading xbox binary stays on winmac for now, porting those dont add any value"): the loader of the Xbox executable and the answers to the Xbox system calls (controls, saves, sound, files, threads, windows). No work on them and no design for them.
- The one piece at that border that is ours: the loading of textures, because the user wants no loading delay (section "Textures"). Everything else that reads files stays WinMac's.
- The shader translation stays as it is. No back end of our own is planned; it comes up again only if the user brings it up.
- What replaces it is designed by us from what the game asks for, not rewritten from WinMac's source.

What "their shader translation" is today (read in the source, 24 Dec 2026): not RDNA to MSL. It is RDNA (GFX10) -> WinMac's own IR -> DXIL -> Apple's Metal Shader Converter -> Metal library. The front (decoder, IR) is free of D3D12; the back (DXIL, a D3D12 root signature, D3D12 heap indexing) is not. It stays (decided by the user, see above).

This does not change the order below. It decides designs now:
- What we take from WinMac stands behind small interfaces of ours (`PassHost` and the like), in our words and not in WinMac's or D3D12's, so that each service can be replaced by our own, one at a time. The list of those services is the list of what is left to do.
- No new dependency on WinMac without saying in the README what will replace it.
- Our logic goes into `graphics-layer/`; WinMac's side only answers.
- The loader and the Xbox system calls stay WinMac's (`winmac-loader`, `winmac-hle`), see above.

## WinMac goes completely (the user, 24 Dec 2026, evening; replaces every "stays on WinMac for now" in this file)
"get completely rid of WinMac except the shader conversion pipeline. That would be the only part that survives, and every single line of code apart from it would be our own clean room implementation clean, elegant, modular code."
- So the loader of the Xbox executable, the Xbox system calls, controls, saves, sound, files, video, network answers, settings and the launcher become ours too, in `xbox-host/`.
- (Changed by the user on 25 Dec 2026: the writer may read WinMac to learn behaviour, but writes own code and takes over no workaround. The next line is how it was before.)
- Clean room: who writes `xbox-host/` does not read WinMac's source, except the shader conversion that stays. What is needed comes from the game's own code, public documentation and headers, and what can be observed. A question only WinMac's source could answer goes to the coordinator, who answers with facts about behaviour, never with code, names or structure.
- Wine and the x86 translator are not WinMac. They stay.
- It is built beside the running setup. The layer's work and its launches go on with today's host until the new one can take over.

## Textures (the user, 24 Dec 2026)
"i want no texture loading delay and its lifecycle should be efficient", and "we should do all of it" about these four:
1. Did the CPU change a texture? The game's own copy and upload functions tell us. No watching of memory pages, no checksums. A write the game makes without such a call has to be found by reading the game, not by polling.
2. Do two textures share memory? The game keeps the list of sharers; ours share GPU memory where the game's do.
3. Is a texture finished with? The game says when it lets go. Ours lives from its making to that moment and until the last list that uses it has run. No throwing out by guess, no making again.
4. Can old contents be thrown away? The game says so; then nothing is loaded and nothing is stored.
Loading: from the game's request to the texture being usable there is no wait of our making: no queue in front of the reads, no copy that is not needed, nothing on the frame's thread. What remains is the disk and the unpacking; it is measured from request to finished (middle, worst of ten, worst) on the same road as before.

## Rules
- Hard-code nothing about the game image: no addresses, table slots, structure offsets, sizes, counts. What cannot be derived sits in one marked place and is listed in the README.
- Clean code: separated concerns, first principles, unambiguous names, no hacks. If quality and coverage conflict, cover less.
- The user, 24 Dec 2026: "make sure our layer stays elegant no inherting their shitty tech debt, also I think our code should be less loc and less hacks since we dont implement full d3d12 layer just what the game needs". So: only what this game calls is built, nothing for completeness; small files with one job each; checks and scaffolding stand apart from the layer and are deleted with the thing they check; at every checkpoint the README says how many lines the layer has without tests and checks, and what was deleted. Fewer lines are a result of the right design, never of cutting tests or names
- Metal 4 and the current macOS only, with the newest API that fits (the user, 24 Dec 2026). Built for M4 and newer (GPU family Apple9 on), and features of the M5 and M6 are used where they help. Ask the GPU for what it can do (`supportsFamily`, `supports...`), never by chip name; where M5 or M6 can do more, an M4 must still give a correct picture or leave the pass to WinMac. Check the feature in Apple's tables and headers, not from memory. The list, and when each comes: `docs/graphics-layer/hardware.md`.
- One module at a time, written whole, then tested in one run with a comparison at every stage. We take over only what compared equal.
- Checkpoints: every commit builds and passes its tests; a module verified in the running game gets the same tag in both repositories.
- No performance work until the layer is complete, then one profile of the whole.
- WinMac is open source: change its source with normal commits on our local branch.
- Architecture is reviewed at every checkpoint, not only test results. Working is not enough.
- No long waits. The Mac may be used for game runs, unless the user says they are using it.
- Nothing is pushed. No game data or decompiled code in git. The user's play builds are not touched.
- GPU tests are short and bounded; stop at the first GPU error.

## Order
1. This layer without ray tracing, until it is solid: compute, drawing, resources, copies, present. Until then ray tracing is left out by WinMac's own switch (`RAYS=0`, its fill light): we write no stub and no ray tracing code, and the layer must not break WinMac's own (`RAYS=1`).
   Then, last in the layer: ray tracing (decided by the user, 24 Dec 2026).
   Then WinMac's graphics out of the path: our own device, queue, order of submission, memory and native host, until its graphics code is no longer called except for shader translation.
   There this project's replacing of WinMac ends for now.
2. Shaders: first find where time is lost, later our own shaders for the expensive families.
3. Game data converted ahead of time.

Items are in `docs/todo.md`. 2 and 3 do not start before the user says so.

## Where things are
- Layer: `graphics-layer/`. Old proof of concept, reference only: `prototypes/first-layer/`. Research: `docs/graphics-interface/layer-spec.md`.
- WinMac side: `~/Downloads/winmac-recorder`, branch `caller-recorder`.
