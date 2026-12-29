# Render pipeline

Working notes, updated as findings land. Exe SHA-256 e95020b2... only. [C] confirmed in code or live memory, [L] likely.
Live checks were made on an M1 Max with ray tracing on (RAYS=1), standing in the street from the save.

## 1. Two schedulers
**Job graphs** run the simulation and prepare rendering. **Render phases** record the GPU work.

### Job graphs [C]
- Create a job: 0x141C86590(descriptor, nameHash, group). 2,074 call sites, 2,053 names, 380 creating functions (`local/code-analysis/jobs.tsv`).
- The main frame graph is built by 0x141F128F0 and stored at 0x14A02DFB8. 18 graphs were found live, about 4,100 jobs (`local/code-analysis/livegraphs.json`).
- Graph: +0x3C job count, +0x40 job pointers. +0x2A8.. parallel-loop records.
- Job (0x100 bytes): +0x50 function, +0x80 graph, +0x88 index, +0x90/+0x98 jobs that follow it, +0xDC name hash, +0xE1/E2/E4 enable masks, +0xE8 condition.
- Jobs declare numbered resources they read or write: 0x1412EC180(resource, ...) marks bits in the job's companion record. Order comes from that. [L]
- Run one job: 0x140063CD0. It checks the masks and the condition first, then runs. [C]
- Job names are not cracked. Spelling may be lowercase `module::function`; not proven.

| Graph global | Built by (main creators) | Jobs live | Contains |
|---|---|---|---|
| 0x1478A9968 (= 0x14A02DFB8) | 0x141F128F0 | 253 | main frame, detail scan jobs |
| 0x1493F3628 | 0x141F04CD0 | 133 | render phase walk (0x143D967B0), phase end step (0x140DCBDC0) |
| 0x149165300 | 0x141EF8B50 | 144 | per-phase visibility setup (0x143D83340) |
| 0x1487587F8 | 0x141F28180 | 276 | not read |
| 0x148FE3268 | 0x143F599A0, 0x141F45850 | 784 | not read |
| 0x14751A578 | 0x1421D0CF0, 0x1421C7200, 0x142E1D060 | 651 | not read |
| 0x149F13F20 | 0x1427252A0, 0x14596B5E0 | 277 | not read |
| 0x1499A9F80 | 0x143910450 | 182 | not read |
| 0x1493F3648, 0x149265398, 0x147455E68, 0x147BC4D70, 0x14A210C48, others | | | not read |

### Render phases [C]
- 0x141D87EF0 creates every phase once, in order, and adds each to the manager at 0x14983C0E0 (0x141DFFEE0). 46 live.
- Manager: +0x00 phase pointers, +0x08 count (u16), +0x10 four groups by type, +0x50/+0x58 the phases that passed this frame's checks.
- Phase: +0x08 main pass number, +0x0C view number, +0x751 off switch, +0x752 has visibility, +0x753 on switch, +0x761 passed this frame, +0x768/+0x770 viewport and view.
- Phase methods: +0x10 group, +0x50 needs visibility, +0x60 active now, +0x68 record passes, +0x80 end step, +0x88 update.

Per frame:
1. 0x140C630B0: update each phase, ask if active, keep the ones that pass.
2. 0x14080D250: for each phase that needs it, copy its view into a visibility record (0xB50 bytes).
3. 0x140804960 -> 0x140804A30: walk phases in list order, each queues its passes.
4. The render thread (0x1423CEFB0, frame body 0x1423CF4C0) runs the queue in 0x1443C38A0. [C]

### Recording in parallel, submitting in order [C]
- Worker threads (function 0x1443C4140, 8 live, count at 0x149C3D660) take passes from a second ring at 0x149C3BA30 and record them.
- Results are waited for and submitted in queue order, whatever order they were recorded in.
- A table at queue+0x530 holds one number per pass. Passes 0, 62, 63, 64 and 91 are marked 0x80000000: all earlier passes are finished and submitted first, then that pass runs on the render thread itself. Every other pass holds 31 and goes to a worker.
- Phase methods in the walk: +0x70 for every phase, then pass 90 is queued, then +0x78 for the phases that passed, then +0x68 to queue passes.

## 2. How a pass is decided [C]
- Queue one pass: 0x144FF02E0(phase, passNumber, recordFunction, ...) -> 0x144FF03C0. Ring of 128 at 0x149C3B740, 0x30 bytes each, with a sequence number, so order is fixed when queued.
- The big scene phase (vtable 0x1463DDB40, method 0x140137470) reads its visible-object counts and queues a pass **only if its count is not zero**:

| Count at | Pass | Record function |
|---|---|---|
| +0x24 | 67 | 0x140FD2D90 |
| +0x144 | 68 | 0x140D85530 |
| +0x174 | 69 | 0x140DC0130 |
| +0x1A4 | 70 | 0x140DC05D0 |
| +0x1D4 | 71 | 0x140D8B450 |
| +0x234 | 73 | 0x140D606B0 |
| +0x414 | 75 | 0x140E50C90 |
| +0x504 | 76 and 72 | 0x140F08D30, 0x14096A620 |
| +0x594 | 77 | 0x140EC9F40 |

- All 68 queue sites with guards: `reverse-engineering/code-analysis/passes.json`.

## 3. Live phase list, in order
Group, main pass, view number and record functions. "View -" means none.

| # | Group | Pass | View | Records with |
|---|---|---|---|---|
| 0 | 1 | 19 | 40 | 140652960, 14550C7C0 |
| 1 | 2 | 6 | - | 140DB6510 |
| 2 | 2 | 17 | - | 140A8DD10 |
| 3 | 2 | 45 | 42 | 140F23EB0 |
| 4 | 3 | 44 | 43 | 1432BAB40, 1409AD250 |
| 5 | 2 | 3 | - | 14082F3B0 |
| 6, 7 | 2 | 7 | - | 1408D8220 |
| 8 | 2 | 8 | - | 140986AF0 |
| 9 | 2 | 36 | - | 140D3AC70, 1404413C0 |
| 10 | 2 | 58 | - | 140C02540 |
| 11 | 2 | 33 | - | |
| 12 | 3 | 41 | 38 | 143299FA0 |
| 13 | 1 | 18 | 19 | |
| 14 | 0 | 35 | 29 | the big scene phase, passes 66 to 82 |
| 15 | 2 | 20 | - | empty function |
| 16 | 2 | 37 | - | 14093CD10 **builds the ray tracing scene** |
| 17-32 | 3 | 21 | 0-15 | 140657290, sixteen copies, likely local light shadows [L] |
| 33 | 1 | 22 | 16 | 14132B9B0, 1406B6710 |
| 34 | 2 | 42 | 41 | 14122D9D0 |
| 35 | 2 | 40 | - | 140557AA0 |
| 36 | 2 | 4 | - | 14082F3B0 |
| 37 | 3 | 46 | 17 | 1432B1100, 14048D690, 14048D6C0 |
| 38 | 2 | 47 | 18 | |
| 39 | 3 | 43 | 20 | 14329C030 |
| 40 | 2 | 1 | - | **1415B4AB0 main lighting** |
| 41 | 2 | 10 | 29 | 141258AE0, 1411544C0, 141304DE0 (transparents and alpha resolve) |
| 42 | 2 | 60 | 30 | 14329D920 (EntityMask) |
| 43 | 2 | 15 | - | 1404ADB70 -> **1417BD7F0 post processing** |
| 44 | 2 | 30 | - | **140FDAAE0 HUD** |
| 45 | 2 | 16 | - | 1408E8EC0 |

## 4. How objects are picked
An earlier version of this section described the scan at 0x142200FC0. That was wrong, see docs/engine/visibility.md.

### The visible object lists [C, read live]
- Table at 0x1497DFE58: two frame slots of 0x548 bytes (slot number at 0x14A210D10). Each holds one pointer per **view number** at +0x210 + 0x18 * view.
- The view number is phase +0x0C. The pointer leads to about 32 lists of 0x30 bytes: +0x20 capacity, +0x24 count, +0x28 entries (section 7).
- **Main camera = view 29.** Live counts in the street: list 7 = 844 static batches, 26 = 257 far imposters, 3 = 97, 29 = 100, 27 = 167, 23 = 98, 21 = 89, 15 = 71, 8 = 49, 18 = 43, 0 = 33, others smaller.
- Views 0-15 = local light shadows (12 in use, 20 to 90 objects each). View 16 = sun shadow cascades (list 12 = 95).
- Lists feed the passes one to one: pass 69 draws list 7, pass 76 list 26, pass 67 lists 0-4, and so on (section 6).
- Lists are created by 0x1425BEF70 and 0x1425C31D0.
- What each view wants comes from phase method +0x48, a 64-bit set of flags read in 0x14544D850 when the visibility record is made (0x14080D250).

### How visibility is decided [C]
Starts in job 0x143D83340 -> 0x14080D250.
1. One record of 0xB50 bytes per view is built (0x14544D850), up to about 56 views, each with its own bit number (record +0x718). Scan settings live at 0x14854FE80.
2. **Scene nodes first** (0x145385F30). Objects belong to nodes: outside, streets and rooms (node type 0, 1, 2 at +0x30). Each node has a mask of the views that could see it; a node no view can see is skipped whole.
3. The rest is cut into **chunks of 320 objects** (0x1406ED3B0), each a job (0x1423E00F0 -> 0x144F2B980).
4. A chunk is tested against all views at once with vector code: 0x140096F50 (93 KB: view shape tests, not read in detail) and 0x144F2EA90 (distance and detail level).
5. Survivors are appended in one go to the **world list** at 0x14940BFF0 (0x144F2AAD0, limit 47,500). Each entry holds a 64-bit mask at +0x10. **Bit = view number + 8.**
6. Per view, 0x1403DD460 picks a filler by phase type: main camera 0x1425F7910, local shadows 0x1425FC3D0, sun shadows 0x1425FADE0. It keeps entries with that view's bit, asks the object for its detail level (draw data method +0x60) and drops it into one of the 32 lists.

Live in the street: 3,735 objects in the world list. Main camera (bit 37) 1,679, sun shadows (bit 24) 1,488, other views 51 to 1,685.

### Distance scale: a tested control [C]
Final scale = global (0x14A15E200) x time-of-day setting (0x14AB4A20C) x zoom, then x a per-level base. Computed each frame in 0x143E571F0, passed to the scan at 0x148550AC8 (7 levels, all 0.70 here).
Other per-level tables next to it: 0.3 0.6 0.4 0.4 0.4 0.8 1.0 and 0.7 0.5 0.5 0.4 0.4 0.7 1.0 (meaning not proven).
The game multiplies what is written to 0x14A15E200 by 0.7 once, so writing 1 restores normal.

| Written | Final | Main camera objects | Sun shadow objects | Entries in main lists |
|---|---|---|---|---|
| 0.5 | 0.35 | about 1,435 | about 1,380 | about 1,710 |
| 1 | 0.70 | about 1,680 | about 1,485 | about 2,100 |
| 2 | 1.40 | about 2,315 | about 1,905 | about 2,960 |
Four alternating rounds each, all consistent.

**Effect on frame time: none measurable** (M1 Max, rays on, three alternating rounds): 86 to 110 ms at normal, 97 to 138 ms at 0.5. Fewer objects did not make the frame faster here. Not tested with rays off or on the M6.

## 6. The frame, pass by pass [C]
From `frames/street-chains.txt` (one clean copy of the game, rays on, 736x416 internal). Counts are **per frame**. "Empty" means the GPU culled everything, so the indirect command drew or ran nothing. Full detail with shaders and targets: `frames/pass-table-street.txt`.
What a pass does is read from its shader names.

| Order | Pass | Function | What it does | GPU commands | Empty |
|---|---|---|---|---|---|
| 1 | (no pass) | several | Cascade shadows (1280x5120 atlas), imposter and skinning compute, shared culling setup | 223 indirect, 144 dispatch, 22 draws | 152 |
| 2 | 65 | 141353D50 | Depth first pass: position only, plus last frame's culling and a depth pyramid | 1,181 indirect, 34 mesh, 5 dispatch | 1,044 |
| 3 | 17 | 140A8DD10 | Water simulation: flow, waves (FFT), disturbance by objects | 148 draws, 82 dispatch | 8 |
| 4 | 36 | 140D3AC70 | Neural network layers (matrix ops), wind field, fog volumes | 221 dispatch, 19 copies | |
| 5 | 58 | 140C02540 | Tone curve lookup tables | 2 dispatch | |
| 6 | 33 | 1409AD250 | Virtual texture feedback read | 4 dispatch | |
| 7 | 66 | 140CEF7F0 | Clear G-buffer, build depth pyramid | 3 dispatch, 8 clears | |
| 8 | 67 | 140FD2D90 | G-buffer: main objects, cables | 184 mesh, 13 indirect | 9 |
| 9 | 76 | 140F08D30 | G-buffer: far imposters, foliage | 310 indirect | 117 |
| 10 | 69 | 140DC0130 | G-buffer: static world | 1,180 indirect | 483 |
| 11 | 70 | 140DC05D0 | G-buffer: static world, second culling round | 1,236 indirect, 34 mesh | **1,225** |
| 12 | 73 | 140D606B0 | G-buffer: cut-out materials | 156 indirect | 104 |
| 13 | 75 | 140E50C90 | G-buffer: remaining groups | 38 indirect, 5 mesh | 31 |
| 14 | 74 | 1411CE1A0 | Special materials and eyes, G-buffer fix-up | 7 mesh, 4 indirect | 3 |
| 15 | 81 | 140D01B20 | Projected decals, fill in motion vectors | 4 indirect, 2 dispatch | 4 |
| 16 | 82 | 140C4CE60 | Ocean mips and gradients, depth tiles, reset of virtual shadow and light cache tables | 26 dispatch | |
| 17 | 42 | 14122D9D0 | Puddle detection | 1 dispatch | |
| 18 | 40 | 140557AA0 | Decal bookkeeping | 2 dispatch | |
| 19 | 1 | 1415B4AB0 | **Lighting**: ray traced resolve, water surface, distant windows, skin, sorting particles | 580 indirect, 185 dispatch, 154 draws | 450 |
| 20 | 11 | 141258AE0 | Transparents part 1: alpha depth, refraction rays | 274 indirect, 156 draws, 98 mesh | 212 |
| 21 | 13 | 1411544C0 | Transparents part 2: glass and eight-layer materials, distant lights | 112 mesh | 1 |
| 22 | 14 | 141304DE0 | Transparents part 3: light through alpha, denoise | 188 mesh, 29 dispatch | 1 |
| 23 | 15 | 1404ADB70 | **Post**: bloom, blur, glare, colour tables, upscale | 61 dispatch, 37 draws | 11 |
| 24 | 30 | 140FDAAE0 | HUD and text | 4 draws | |

Passes 77, 44, 8, 27, 79 and 3 were queued but drew nothing here.

**Lead for less work:** pass 70 repeats almost every draw of pass 69 (1,236 against 1,180) to catch what the first culling round missed, and 1,225 of them are empty. Pass 65 does the same for depth: 1,044 of 1,181 empty. Cost not measured.

### Who issues the draws [C]
| Path | Used for |
|---|---|
| 0x144EBD630 -> 0x144EBE530 -> 0x14006B210 | Static world batches, one indirect draw per material group |
| 0x140033CC0 -> 0x14325B4F0 -> 0x144DA1150 | Second culling round and depth: indirect draws from the mesh cluster culling |
| 0x1443C5570 -> 0x140033CC0 -> 0x14325B4F0 | Skinned and per-object meshes, direct mesh draws |
| 0x144FFF520 -> 0x144EBE530 -> 0x14013EFB0 | Imposters |
| 0x1410642A0 -> 0x14517A440 -> 0x14325C500 | Sets up the GPU culling (CS_BatchCull...) |

- 0x144FF4760(list, ...) draws one list of visible objects. 47 pass functions use it. A list is 0x30 bytes. A phase keeps its lists at +0x210, so the "count" offsets in section 2 are list numbers: 67 = lists 0-4, 68 = 6, 69 = 7, 70 = 8, 71 = 9, 73 = 11, 75 = 21, 76 = 26, 77 = 29.

## Tools (in `local/live-game/` and `local/code-analysis/`)
- `reverse-engineering/live-game/stop.sh` stops the game and confirms it. `reverse-engineering/live-game/launch.sh <log>` starts it and refuses if one is running, `reverse-engineering/live-game/up.sh <log>` waits, `reverse-engineering/live-game/key 0.3 Enter` loads the save (about 2 minutes with rays on), `reverse-engineering/live-game/shot <name>`.
- `reverse-engineering/live-game/probe.js` reads and writes live memory by exe address. `reverse-engineering/live-game/phaselist.js`, `reverse-engineering/live-game/views.js -s`, `reverse-engineering/live-game/world.js`, `reverse-engineering/live-game/findgraph.js`, `reverse-engineering/live-game/dumpgraphs.js`.
- Captures: `local/live-game/frames/`. Since the `chain1` run each command ends in @N, and `chain N ...` lines list its return addresses (offsets from the exe base).
- `reverse-engineering/code-analysis/fn.js`, `local/code-analysis/callers`, `reverse-engineering/code-analysis/up.js`, `reverse-engineering/code-analysis/reachjs.js`, `reverse-engineering/code-analysis/passes.js`, `reverse-engineering/code-analysis/jobs.js` for static questions.

## Caveats on the live data
- During the `views1` run two copies of the game were running by mistake. Structures and counts read then were consistent, but frame times from it mean nothing. The draw distance test was repeated later with one copy.

## 7. Drawing one list of visible objects: 0x140139BB0 [C]
Called by 0x144FF4760(list, drawKind, bucketMask, ...). List: +0x24 entry count, +0x28 entries of 0x20 bytes.
Entry: +0x08 object to draw, +0x10 packed detail level, +0x12 category bits, +0x14 flags, +0x18 distance, +0x1C state id, +0x1E detail level mask.
For each entry:
1. Skip it unless its flags hold every required bit (context +0x40) and none of the excluded ones (+0x44). Same for category bits (+0x48, +0x4A).
2. Optional check by the object itself (method +0x50): results under 4 are skipped.
3. Optional callback in the context (+0x00) may refuse it.
4. When the state id changes, a second callback (+0x08) sets state. Entries are therefore grouped by state.
5. Call the object's draw method (+0x30) with the context.
Draw kind (second argument 0-7) adds required flag bits: 0x4, 0x10, 0x80, 0x20, 0x40 or 0x80000000. The last one depends on the pass number.

## 8. Static world batches [C]
A batch is one group of identical or merged world models with many instances.
- Draw method 0x1435A4D50 -> 0x144E54970 -> 0x140040120, once per detail level that exists (up to 4, bits 0x10000, 0x20000, 0x40000 and the sign bit say which).
- 0x140040120 walks the models of that level; 0x144EBD630 walks each model's geometries and keeps the ones whose material bucket mask matches the pass.
- 0x14006B210 issues one **indirect draw per geometry**. The CPU does not know the instance count. It only knows where the GPU will have written it.
- Argument address = base + 20 bytes * (view slot * draws per view + first draw of this level + model + geometry). 20 bytes is one indexed-draw argument.
- **Why so many empties:** every level of every batch is issued, and the GPU's culling leaves zero instances in the ones not needed.
- A batch without GPU culling (flag 2 at +0x88 clear) uses a normal instanced draw instead.

## 9. GPU culling of batches [C]
- Each scene phase queues a culling pass before its drawing passes: 0x14032B490(phase, pass). Pass 84 from 0x14032B450, 85 from 0x14200DE80, 86 from 0x1432B0F90, 89 from 0x143299E20.
- The pass runs 0x14047DF70 -> 0x14047E1B0: gather the batches the CPU accepted (phase record +0x158, count +0x18E), sort them by shader type (0x144E4AF00), dispatch (0x1425D8590).
- Shader per type: CS_Prop_BatchCull, CS_Tree_BatchCull, CS_Grass_BatchCull, plus "NoCull" and "ImposterOnly" versions.
- Then CS_PackInstances packs the survivors, and CS_AllocBatchCSCullOutput + CS_BatchCullBatchCSMeshlets cull mesh clusters.
- It runs on the compute queue when 0x14522DD70 says the current list is a compute one.
- Individual objects cull their clusters inside the drawing pass: CS_BatchCullInitArgs, then CS_BatchCullMeshlets or CS_BatchCullPreSkinnedMeshlets ("Prev" versions test against last frame's depth).
- Local light shadows use paraboloid maps (CS_BatchCullMeshlets_ParaboloidShadows, pass 21).
- The depth pyramid is mixed with a CPU occlusion result (CS_InitDepthPyramidWithCpuOcclusion...).

## 10. Lighting, step by step (pass 1, 0x1415B4AB0) [C]
Order and shaders from the capture. Every step with its function and counts: `frames/lighting-steps.txt`. Groups and wording are mine.

1. **Shadow masks ready** 0x140369A50: hair and scene shadow masks, denoise.
2. **Water** 0x1426226F0: build water patches on the GPU, cull, draw depth and normals. 0x142624330: under-water tiles, light rays, decals. 0x1433A2280 and 0x145004200: water height from above, wind and foot ripples.
3. **Weathering** 0x14359BC80: classify tiles (wet, dust, underwater...), draw only the tile types present.
4. **Particles** 0x143375C50: emit, update, cull, sort on the GPU. 17 sorting dispatches.
5. **Ray tracing setup**: 0x143589E60 updates the "Primary" light cache table, 0x1435D93D0 material masks, 0x140AD53A0 places screen probes and sorts their rays, 0x14358F5A0 opaque tiles.
6. **Trace** 0x143598EF0: screen-space rays first (CS_RayPrePass_Opaque_SSR), then a **ray budget** step drops rays, then the rest are sorted into bins and traced. 0x1435744E0 traces the light cache and screen probes.
7. **Light lists** 0x1435CC350: cluster depth, draw light shapes into clusters. 0x143571820 lights the scene cache.
8. **Shadow decisions** 0x141073360 classifies each screen tile, 0x140F66A80 **balances raster and ray traced shadows by cost** (CS_ShadowTileBalanceRTCost), 0x143598FE0 traces the ray ones, 0x1415CCD00 far shadows, 0x143295290 draws the raster ones (18 indirect dispatches by tile type).
9. **Second light cache** 0x1435764F0 to 0x14357C1D0: the irradiance cache asks for space, gets scheduled, traces.
10. **Sky and fog** 0x143279490, 0x14200CB00, 0x143279D40, 0x143272D10.
11. **Shade what the rays hit**: one indirect dispatch per material type (CS_RaytracingResolve), done five times: Primary cache 0x143575930, irradiance cache 0x14357B990, main rays 0x14359A320, alpha 0x143582A00, screen probes 0x143572850. 184 dispatches a frame.
12. **Filter and combine**: 0x14357CCB0, 0x1435855E0, 0x1420307E0 caches; 0x14356EC40 final gather; 0x14356FD10 and 0x1404D57C0 use of earlier frames.
13. **Light the screen** 0x1435DB660: deferred lighting by material tile. **180 indirect draws**, one per material type and variation (standard, clear coat, each with wet, underwater and so on).
14. **Skin** 0x1435DD400: 12 subsurface resolve draws by tile type.
15. **Extra lights** 0x1435CDED0 spot, point, capsule and quad lights; 0x1435D4260 and 0x1435D3A30 distant windows; 0x1435C4CB0 far vehicle lights; 0x14146C320 coronas.

**The pattern everywhere:** classify tiles, count each type, then issue one indirect command per possible type. Types that are absent still cost an empty command.

## 11. Other passes, step by step [C]
Details: `frames/other-steps.txt`, `frames/post-steps.txt`.
- **Depth first (65)**: clear depth, draw everything position-only in one 0x144FF4760 call, then build the depth pyramid mixed with CPU occlusion.
- **Transparents 1 (11)**: fog volumes; water surface with refraction rays (0x142622EB0, 154 small screen-space draws); alpha depth pass (0x1432B9E60); clouds (0x1450CC3C0 sorts tiles, 0x1404ADE10 gathers light with one dispatch per tile class, 64 of them); reflections on alpha get their own trace, bins and shading.
- **Transparents 2 (13)**: distant lights, then the main transparent draws (0x142030A80).
- **Transparents 3 (14)**: light passing through leaves and cloth (0x1425D21F0: depth layers, 5 blur levels, denoise with history), then late transparents, then their motion vectors.
- **Post (15 -> 0x1417BD7F0)**, in order: colour table, depth upscale, disocclusion mask, autofocus and depth of field, temporal resolve (0x1428FE780), heat haze, in-air glow, bloom down, motion blur (0x1406FE260), exposure (0x141467660, 0x1425F32E0), glare (0x1428F6960), bloom up (0x1428E3CA0), colour grading tables (0x140122190), local contrast (0x14067E110), final composite to 1280x720 (0x141B9EEB0), dither (0x141B9ED90).

## 12. What switches lighting steps on and off [C]
The lighting function runs nearly all steps every frame. Each step checks its own switch first (all steps: `reverse-engineering/code-analysis/early.js`).

| Switch (byte) | Live value | Turns on |
|---|---|---|
| 0x14876D283 | 1 | Both light caches (Primary and irradiance), about 25 steps |
| 0x14876A0D8 and 0x14876A180 | 1, 1 | Screen probes and final gather |
| 0x14876E10C and 0x14876E1C0 | 1, 1 | Traced reflections, opaque and alpha |
| 0x1484E2B70 + slot * 0x3360, bit 0 | 1 | Sun shadows: tile classes, cost balancing, raster shadow masks, far traced shadows |
| 0x14876E1B0 | 1 | Second reflection pass (alpha) |

- **No separate master switch for ray tracing.** 0x140229B60 reads +0x753 (the on switch) of the phase stored at 0x14876A0D0, and that phase is the lighting phase itself (live check: pass 1, class 0x1463DDC10). It is false only while 0x144F46290 is true. The per-frame setters 0x14022CBA0, 0x14022A3B0 and 0x14022AEE0 copy it into the switches above. So in this build tracing is on whenever lighting is.
- Shading of ray hits also needs 0x144FD8550(0), which asks whether the ray structure at 0x148527DC8 is ready.
- Reflection history resets on a camera cut or when 0x14AB48E98 or fast camera turning (over 150 units, 0x143565E20) says so.

## 13. Virtual texture pages [C unless marked]
Pass 33 (0x1409AD250), on when 0x1487BA1A1 is 1. System globals 0x1487B2900 to 0x1487BA200.
1. While drawing, shaders note which texture pages they needed. The GPU sorts that into a short list (CS_ProcessFeedbackBuffer, CS_ComputeFeedbackList; 0x140FBF540).
2. The CPU reads the list and looks pages up in a hash table (0x1487B33A0, insert 0x143287AA0, remove 0x1432876B0).
3. New page jobs for the frame go in a list at 0x1487B53E0, 32 bytes each, one list per frame slot. 0x14328AD30 runs them: it updates the page table.
4. Page contents are painted by the GPU, then compressed there (CS_CompressBC1, BC3, BC5 and BC7 shaders exist). Which surfaces use this is not proven; terrain is likely [L].

## 14. Synchronization
### Between CPU threads and GPU [C]
1. Main thread finishes the update, then waits for the render thread to be idle (0x1423CF6A0), swaps the frame slot (0x14A210D10) and lets it go. So rendering runs one frame behind the simulation.
2. The render thread queues passes, 8 workers record them, results are submitted in queue order (section 1).
3. A separate submit thread (0x142481E90) owns the GPU queues. It submits lists, signals fences, waits for the frame event and presents. Details in docs/graphics-interface/map.md section 6.
4. Frame pacing: the submit thread waits on the console's frame event (WaitFrameEventX) before starting a new frame's lists.
5. Each frame's first list writes the frame number and waits for one GPU memory value (seen as wait64). Pass markers are also written to GPU memory, as crash breadcrumbs.

In these captures all 394 lists of two frames went to one queue. Async compute exists but WinMac turns it off when it adds recording threads.

### Between passes [C]
There is no automatic graph for GPU resources. **Each pass's code names the state it needs** (0x144DBCE00: list, resource, part, new state). The graphics layer remembers the last state per list, joins requests, and issues one barrier call just before the next draw or dispatch (0x1400320E0 graphics, 0x144DA61B0 async).

Per frame: 724 barrier calls for 7,735 draw, dispatch and indirect commands. Where barriers fall, the usual run between two of them is 1 command.

| Change | Per frame | Meaning |
|---|---|---|
| compute write -> shader read | 887 | normal hand-off |
| compute write -> compute write | 790 | order two writers |
| shader read -> compute write | 534 | reuse |
| nothing -> compute write | 414 | start of a temporary resource |
| shader read -> nothing | 368 | end of a temporary resource |
| compute write -> indirect arguments, and back | 97, 95 | GPU-written draw counts |
| render target -> shader read | 83 | after drawing |
| nothing -> render target | 67 | start of a temporary target |

- "Nothing" (no access) at both ends of a life means the memory is shared with other temporary resources: **transient memory aliasing**.
- Nearly every barrier waits on "all shading" (sync 0x1000) instead of one stage. That is broad: it holds back vertex and pixel work when only compute needed ordering. A native layer could narrow these. [L, not measured]

## 15. Picking the detail level [C]
Each drawable type has its own level method (+0x60) and draw method (+0x30). Live count in the street:

| Type (draw data +0x138) | Count | Level | Draw | What |
|---|---|---|---|---|
| 6 | 1,577 | 144EC70C0 | 1435A4D50 | static world batches (kind 12) |
| 27 | 829 | 144F14A10 | 1435A4D50 | batches, also used by single objects |
| 26, 2 | 325, 42 | 144E9AF50 | 140D8A230 | single models |
| 15 | 223 | 144E72A00 | 1435A7220 | objects |
| 8 | 122 | 145579A80 | 1435A3710 | kind 13 |
| 7 | 109 | 144E72B90 | 141823FD0 | single models |
| 1 | 64 | 144E72B90 | 1435B7040 | vehicles |
| 9 | 47 | 145579E20 | 1435A5670 | kind 10 |
| 0 | 35 | 14523B610 | 144EACCA0 | people |

- **Single model** (0x140051BC0): one level from distance, plus the next one with a fade value while crossing over.
- **Static batch** (0x14006DFE0): distance to the nearest and farthest point of the batch's box, a level for each, then **every level from near to far is marked**. All of them get drawn; the GPU culling gives each instance its own level. Big batches therefore always issue empty draws.

## 16. When a phase runs [C]
Method +0x60 answers "active now". Most simply say yes. The others:

| Phase (pass) | Condition |
|---|---|
| Local shadow slots (21) | the shadow record in that slot has its on bit (0x1484BE480 + record * 0x2F0) |
| Pass 41 | byte at phase+0xF4C |
| Pass 42 (puddle detection) | global 0x1484DB920 |
| Pass 43 | 0x1401ACB10. Not active in these captures, purpose not known |
| Pass 60 (entity mask) | viewport flag and 0x140633770 |

After that, +0x751 (off) and +0x753 (on) can still stop it, and the view must be valid (0x1455BC840).

## 17. Which lights get shadows [C unless marked]
- 0x141518430 runs once a frame: gathers up to 350 lights, scores them, and keeps a **cache of shadow maps** (records of 0x150 bytes near 0x1484C57D0). A light whose surroundings did not change keeps its old map. [L for the last sentence]
- Lights due for a new map get one of 20 shadow records (0x1484BE240, 0x2F0 bytes each). The table at 0x1484CE040 maps the 16 shadow phases to records. So **at most 16 local shadow views are drawn per frame**.
- Maps are paraboloids (shader names).
- Sun: four cascades in one 1280x5120 atlas, one pass each (23 to 26), plus far shadows and ray traced ones for some tiles (section 10).

## 18. The ray tracing scene
- **Pass 37** (0x14093CD30 -> 0x1416EF290) builds it on the GPU; pass 78 is the same code in a second place. The builder 0x143260DB0 issues builds, copies and "rehydrates" (unpacking stored structures) through context slots 92, 93 and 94. [C]
- Scenes are records of 0x460 bytes at 0x14840A500, count at 0x14840A4F4. Live: two. The main one had about 1,390 entries in 4 parts (count at +0x9C), the small one 33. [C]
- Objects are kept in hash tables (0x14840D850, 0x14840D870), so an object keeps its structure between frames. At most 384 new objects are added per frame, 1,024 when 0x1484207D8 is set (0x1406A8870). [C]
- The CPU side runs in graph 0x1487587F8: 0x140046660 starts the frame, 0x144E5F6D0 scans the world by range from the scene's settings [L], 0x14325ED20 updates each scene.
- **The global distance scale (section 4) controls it too** [C, four alternating rounds each]: 0.3 gave about 1,234 entries, normal about 1,389, 2 about 1,559. Cost of that difference not measured.
- The detail scan (docs/engine/visibility.md) does not affect it. [C]
- Stored structures: the WinMac log of one run counts about 2,650 rehydrates against 282,000 bottom-level builds.
- On this M1 the hit shading dispatches still have size zero, see docs/engine/frame-graph.md. Not explained.
- **Why nothing is shaded here** (clean capture, two frames): screen probe tracing ran 2,188 groups and the "miss" shader ran 2,175. So about 99% of probe rays hit nothing, and every hit shading dispatch is empty. The scene does hold instances. [C for the counts] The likely cause is ray tracing under emulation on this M1, not the engine. [L] A capture on the M6 would settle it.

## 19. How textures and high-detail assets are chosen
1. The **detail scan** (docs/engine/visibility.md) walks the world list with sphere views around the camera and keeps objects close enough for extra detail. The limit comes from hdTextureDist or texture density, scaled by screen resolution. [C]
2. For each kept object 0x14062B9E0 lists the assets it needs, per drawable type. [C]
3. The needs are merged per asset in hash tables at 0x147129070 and 0x147129080 (0x140F49CF0, 0x1452F42A0). Live: 1,528 entries, all for different assets. An entry holds a key, a number, an asset handle and 500, a time to live. [C] The number (median 0.00014) looks like the texel size needed on screen. [L]
4. The asset handle is an index into the streaming engine's table (0x1498CC2C8, 16 bytes per asset, 0x144FD0820). Its top 3 bits are a **priority**, raised when a closer object needs it (0x1405E6010). 0x14528F760 passes the need on to the streaming engine. [C]
5. 0x14003A170 cleans both tables once a frame and drops old entries. [L]
6. The streaming engine reads files through DirectStorage; mips arrive already tiled (docs/graphics-interface/map.md section 10). The queue between step 4 and the file read is not traced.
7. **Virtual texture pages** are separate: chosen by the GPU, see section 13.
Whether an entry is a texture or a model was not told apart.

## 20. Open
- Job names (2,053 hashes) and most simulation graphs.
- Passes 8, 45 and 80 were seen running (section 34). Pass 27: GPU skinning for the ray scene is likely, no capture with it running yet.
- Why traced rays miss on the M1: likely its missing ray tracing hardware. They hit on the M6 (section 33).
- Scenes: nine places plus night and interiors are captured (sections 23, 29, 30). Driving is not.
- GPU cost per pass: done on the M6 in section 33 (streets). Not measured while driving.

## 21. Texture storage and the copies to remove (user request, in progress)
Goal: know how textures are stored on disk, read, and laid out in memory, so our own layer can skip (a) the console AMD tiled layout copy, (b) the hash table emulation, (c) duplicate copies.
- **The untile cannot be skipped by a flag**: the bytes on disk are in tiled order. It can be moved to once per texture at load, or done ahead of time in an own cache on disk.
- **Game code** (RVA + 0x140000000): decide levels and issue reads 0x140122CE0; release levels 0x140121C70; swap finished levels in 0x1443C4BF0; free memory 0x14516B5D0; build a view 0x14501F530; set a view's first mip 0x144ECC510; loaded texture's constructor 0x140325090; release 0x144FB0460. [C from WinMac's table, these are replaced whole there]
- **WinMac today** (built in on this fork): replaces those functions. Read -> decompress -> untile on CPU into staging -> GPU copy into the Metal texture. No console-layout copy is kept. Live, 600 frames while loading: 24,991 reads, 1,606 MiB decompressed, 1,443 MiB untiled, 18.6 MiB copied GPU to GPU. [C]
- **"Hash table"** candidates: (1) the page table shaders use to find a computed address (one entry per 64 KiB, winmac-formats pagetable.rs), (2) the comparing or hashing of texture memory to see whether it changed (nmt_tex.rs). Neither exists in the game; both exist because the layer cannot see the game's intent.

### 21.1 The file format, decoded and proven [C]
- 57 `.ttpf` files in data/ttdb, 61.9 GB packed, 151.6 GB unpacked, 1,026,890 pieces. `reverse-engineering/regenerate/src/ttpf.js` checks every file: 0 fail.
- Header (16 bytes): `RDS5`, u32 entry count, then a u64 whose low 40 bits are the total unpacked size. Opened by 0x140F435F0.
- Then one u64 per entry. Bits 0-25: file offset / 256. Bits 26-29: compression. Bits 30-51: unpacked offset / 4096. Bits 52-63: padding bytes after the data. Packed size = (next offset - this offset) - padding. The last entry only marks the end. Read by 0x144FFD520.
- Compression: 0 none, 1-7 the BCPack format number, **8 zlib only**, 9-13 other combinations (not used in these files). By unpacked size zlib is 134.8 GB (89%) and BCPack 16.7 GB (11%, nearly all code 1). Largest piece 4 MiB.
- Texture record (8 bytes): u32 key (low 12 bits: class), u8 file number, u16 slot at +6. 354,367 records. File table 0x14929CF20; each file record: +0 records, +8 open file, +24 start pages (3 per u64, 21 bits each, 4 KiB units), +32 count, +36 path hash. Start page: 0x144ED3230. Level address: 0x144ED31E0.
- Class (56 bytes, 0x149C3E1D0): +8 the texture description (width, height, slices, format at +15, levels at +18, layout flags at +20), +24 level offsets, +32 level sizes in pages, +40 slices, +42 pages per slice, +44 total bytes. 808 classes in use.
- By record: BC1 254,103, BC7 77,838, BC3 6,925, BC5 6,904, BC4 4,656, BC6H 1,025.
- **Tiling**: layout flag 0x10 gives SW_64KB_D (36,535 records), otherwise SW_4KB_S (317,832), chosen in 0x144ECC940. Levels lie smallest first, level 0 last.
- **Proof**: `local/code-analysis/untile` read 3,838 textures from disk without the game; the four viewed or exported look right (two viewed). 1,224 more were skipped because the tool has no BCPack decoder.

### 21.2 What costs time (native ARM, one thread, M1 Max, game running at the same time)
| step | result |
|---|---|
| inflate (zlib) | 288 MB/s of output |
| untile | 11,082 MB/s |
So the untile is about 1/38 of the inflate. Skipping it alone saves little when native. WinMac runs both under Rosetta, where neither was measured here.

### 21.3 What to drop in our own layer
- **Duplicate copies.** Buffers already have none: WinMac wraps game memory as Metal buffers in place. A streamed texture today goes packed bytes -> unpacked tiled bytes -> untiled staging -> GPU texture. Our layer can unpack and untile straight into staging, one step less. The last GPU copy stays unless Metal loads the file itself. [L]
- **Own cache on disk.** Untiled data could be stored once in Metal's own file format and loaded straight into textures (MTLIO), skipping unpack, untile and staging on every later load. Unpacked data is 151.6 GB, so only what gets used can be kept. Not tested. [L]
- **When it matters** (one run, windows of 600 frames). Loading: 1,606 MiB unpacked in 600 frames. Walking at night, 45 s: 5,526 reads, 424 MiB (9.4 MiB/s). Standing, 48 s: 2,711 reads, 300 MiB (6.2 MiB/s). At 288 MB/s per thread that is about 3% of one native core while walking. So steady frame rate gains little from skipping the untile; loading and bursts are where it can help. An earlier note of 0 reads standing still was wrong: a full-screen message was up. [C]
- **Address table.** The game converts CPU to GPU addresses itself: 0x144ECC8F0 returns address - A + B when it lies in window A (base 0x149E1DAC0, size 0x149E1DAC8 = 16 GiB live, B 0x149E1DAD0); 41 functions touch these globals. [C] WinMac sets A = B, so shaders hold CPU addresses and must look each one up, per 64 KiB page. If our layer sets B to a real Metal GPU address, streamed data needs no lookup. Needs one GPU range covering the window, and the same for resources outside it, where the address comes from GetGPUVirtualAddress. Not tested. [L]
- **Change detection.** Hashing or comparing texture memory exists only because WinMac cannot see who writes. In our layer every write goes through sga calls. [L]

## 22. The tests for one object in one view: 0x140096F50 [C unless marked]
Views are 0xB50 records at 0x148528500 in use order; +0x718 is the view number, +0x708 a 64-bit flag word. Main camera (29) live: 0xE0869D. Objects are tested four at a time, one bit per view per object.
1. **Distance and detail**: one of 24 variants (0x1423E5B60 to 0x1423F20E0), picked by the view's flags. Bit 18 picks a separate set.
2. **One shape test**, the first flag that is set wins:
| flag bit | test | used live by |
|---|---|---|
| 2 | view frustum, inline at 0x14009F4CF | main camera |
| 45 | box against all planes of a volume, then exact check 0x144F88000 | none live |
| 17 | shadow shape; big objects also through the occupancy grid 0x144F325C0 | none live |
| 33 | local light shape 0x1423E01C0, with per-face bits | all local shadow lights with a non-zero face mask |
| 18 | separate small path | view 40 |
| 42 | list of volumes at +0x28B20 | view 17 |
3. **Occlusion** (bits 9 and 19 both set): the box is tested against stored occluder data (+0x280, +0x288). The main camera has bit 9 only. [L for what the data is]
4. **Per-object flags** hide or force objects by view kind (bits 6, 2, 32, 10, 20). [L]
5. **Occupancy grid** (bit 16 or 21): sphere against the object's grid, 0x144E9A620 and 0x145250700.
6. **Bits 15 and 22** (main camera has both): the box is moved into another view's space (+0x1D8) and tested along a direction (0x144F4AC70, 0x144836120, 0x144835F10). Looks like "does its shadow reach the picture". [L]
7. **Bit 44**: extra pass 0x144F18370, skipped when bit 11 of the global options is set.
- **Occupancy grid**: 1,024 bits per object, 32x32, 16 or 64 cells wide (+0xA2), origin +0x80, inverse cell size +0xA4, height range +0x88 to +0xA8. Built at 0x144EB02BD. It stops a big hollow object from counting as visible when only its empty part is in view.

## 23. A second scene: walking at night
Captures `frames/night-walk.txt` and `frames/night-stand.txt`, same save, later in-game time. Two frames each.
- Same frame structure. Extra passes 21, 68 and 71 were active compared with the first capture.
- Command totals over two frames, first capture against night: dispatch 1,647 / 2,518, mesh draws 1,346 / 2,348, indirect 10,447 / 10,670, plain draws 1,033 / 245, empty indirect 7,714 / 5,861. [C]

## 24. Texture delay when driving fast (user report, in progress)
The user sees higher detail levels arrive late at high speed, also on the M6. Bandwidth averages (21.3) do not answer this; the latency per texture does. To find: every wait between "wanted" and "shown".
- **The game shows finished textures in request order** [C]: 0x140121F20 walks the list at 0x149C3D818 and stops at the first batch whose sequence number (+0x58) is above the completed one (0x1400065C0). One slow read holds back all later batches.
- Before that, 0x144FD22D0 waits until the frame in the batch (+0x88) has passed and the memory is free (0x144FD26E0), also in order. [C]
- **WinMac's unpacking threads** (dstorage.rs dstorage_worker_split): 12 cores or fewer get 2 workers and 2 low-priority helpers; more cores get 4 and 2. All 17 queues the game made have priority 2, so models and textures share them. On the console this is dedicated hardware. [C]
- **Not proven yet** that the worker count causes the late textures. Test running, see 24.1. The M6 was not measured.

### 24.1 Load test (done: four runs, alternating)
- `reverse-engineering/live-game/loadtest.sh <tag> [workers]`: one clean launch, loads the save, waits 100 s, stops. Order: `load-a` default, `load-b` 8 workers, `load-c` default, `load-d` 8 workers. Logs: WinMac-recorder/bench-logs/load-{a,b,c,d}.log, script output run/data/load-*.out.
- The recorder build now prints a line a second, `read waits: textures|other n= mb= run_ms= total_ms p50 p90 p99 max left`. total = from submit to finished. New file winmac-hle/src/modules/dswait.rs plus two calls in dstorage.rs (uncommitted, recorder worktree only).
- Compare p50, p90 and max for textures between a+c and b+d. `WINMAC_DSTORAGE_WORKERS=<n>` is an existing switch, so if it helps it can be tried without a new build.
- Next after that: real driving at speed; then the wait from "wanted" (detail scan) to request, and from finished to shown.

### Passes identified late (from the names of their textures and shaders)
- **43 = mirror reflections**: 0x1456FF7C0 creates deferredmirror, deferredmirroralphaclip, deferredmirrordecal, forwardmirror. [C for the names]
- **44 = trailmap**: tracks pressed into sand and grass. 0x140CCB860 creates trailmapSurface, trailmapDeformData, trailmapPropGrassFlatten, trailmapPropDeepSurfaceFlatten. [C for the names]
- **27** calls the ray tracing scene builder through 0x14326DB40; looks like a refresh for when pass 37 does not do it. [L]
- **77** draws list 29, distant models (section 27). **8** is a short wrapper of 0x14011F8F0. **79** draws hair (section 29). **3** uploads the imposter table (section 29).
- Method: `reverse-engineering/code-analysis/passnames.js <pass fn>` lists the named textures and shaders behind a pass.
- Share of shaders that use the address lookup: not counted. The translated shader cache was not found on disk (inside the Wine prefix, winmac/cache/shaders/7f3e3897c2b6610d; entry format in winmac-gpu shader_cache.rs, flag bit 0 = lookup).
- **load-a (default workers), M1 Max, loading a save** [C]: reads mostly wait in line. In busy seconds textures run about 0.5 to 2 ms each, but p50 from submit to finish is 40 to 510 ms and the worst is 1,054 ms. The last lines of the run have p50 of 8 to 57 ms. This is loading, not driving. (The end picture shows the Rockstar logo, but the first picture of a run can be an old image, and the last frame summary has 66 ms of GPU time, so the run did reach the world.) Compare with `node run/waits.js load-a load-b load-c load-d`.
- Request path: detail scan 0x14062B9E0 -> 0x1421F9B10 / 0x144FCA3C0; batches of new detail levels are added to the list 0x149C3D808 by 0x140122CE0 (write at 0x1401230B8). [C]
- **First pair, load-a (2+2 workers) against load-b (8 workers)** [one run each, not settled]: textures mean of p50 154 -> 88 ms, mean of p90 319 -> 242 ms, worst 1,054 -> 619 ms; other reads mean of p50 73 -> 34 ms. Run time per read rose (textures 0.88 -> 1.07 ms). Valid only if both runs stopped at the same point; check shot-load-*.png. Frame rate cost not measured.
- **Result, first 60 s, same work in all four runs, M1 Max** [C for loading]:

| run | workers | textures: mean of p50 | mean of p90 | worst | other reads: mean of p50 |
|---|---|---|---|---|---|
| load-a | 2 + 2 | 186 ms | 347 ms | 1,054 ms | 76 ms |
| load-c | 2 + 2 | 270 ms | 430 ms | 1,189 ms | 116 ms |
| load-b | 8 | 85 ms | 242 ms | 619 ms | 35 ms |
| load-d | 8 | 57 ms | 202 ms | 790 ms | 30 ms |

- All four runs reached the world: the logo picture of load-a was a stale first capture. "Only 8 workers reached it in time" is not a result.
- **Not shown**: any gain while driving, or on the M6. Frame rate cost is open: the last frame summaries were 14.7 and 8.7 fps with 8 workers against 11.0 with default single samples, too noisy to use.

### 24.2 VISE: scripted camera, time, weather (user suggested, 2026-12-23)
- https://github.com/letilav0/VISE, MIT, v0.9.7. Reviewed copy in ~/Downloads/gta6-ports/vise-review (src, rel). Its game profile matches our exe exactly (time stamp 0x6AF783D4, image size 0xB06D000). Checksum of the release matches; the project publishes no build attestation.
- Network: one update check to api.github.com, off with check_updates=false or enable_overlay=false; an optional control bridge that only listens on 127.0.0.1.
- Use: only xinput1_4.dll + vise_core.dll + vise-luau.asi + profiles + our own script, in the recorder build only. WinMac has its own mod loader (WINMAC_MODS_DIR, apps/winmac/src/mods.rs).
- Plan: a script that flies the camera along one line at a fixed speed with fixed time and weather, so 2+2 and 8 workers can be compared in motion.
- **Also a map for us**: profiles/natives.1.0.2.1.json (6,829 script functions with addresses) and docs/re-deep (ECS components, camera, streaming, weather, time cycle) name game functions we only had as addresses. Their claims are theirs until checked.

### 24.3 Address lookups in shaders: rare [C for this cache]
Counted from WinMac's translated shader cache (`node work/lookups.js <cache folder>`; 52,249 files, every entry parsed to its last byte, 0 bad). Cache of our build: .../WinMac/target/wineprefix-play/drive_c/users/crossover/AppData/Local/winmac/cache/shaders/7f3e3897c2b6610d
| stage | programs | read memory by address | use view addresses |
|---|---|---|---|
| pixel | 24,116 | 0 | 70 |
| mesh | 17,530 | 0 | 0 |
| vertex | 4,384 | 0 | 0 |
| compute | 5,467 | 202 | 129 |
So the two-level page table in shaders is not a cost of every draw, and mapping window B to a Metal address (idea in 21) would help at most those compute programs. How often those 202 run per frame is not counted yet.

### 24.4 The late-detail problem, reproduced (M1 Max, default 2+2 workers) [C]
- `reverse-engineering/live-game/fly.sh <tag> [workers]` launches with VISE, loads the save and runs `reverse-engineering/live-game/fly.luau`: noon, clear, clock stopped, 20 s still, then a straight camera flight of 2,000 m in 40 s (50 m/s, 180 km/h), 15 s still. `node run/window.js <tag>` reports the 40 s of movement only.
- It is a straight line at 8 m height and passes through buildings; it is a repeatable load, not real driving.
- VISE needed its loader renamed (vise/vise_boot.dll): Wine loads its own xinput1_4.dll for the original name.
- fly-a (2+2): textures 71,263 reads, 3,377 MB unpacked, mean of p50 92 ms, of p90 275 ms, worst 906 ms. Other reads (models and the rest) 56,043 reads, 5,443 MB, mean of p50 155 ms, of p90 320 ms, worst 1,457 ms. Up to 1,440 reads waiting. Average frame 88 ms, GPU 63 ms, upload 15 ms.
- Picture run/shot-fly-a-1.png (12 s in): missing buildings and ground, blurred walls. run/shot-fly-a-4.png (after stopping): complete. So models are late as well as textures.
- fly-b = same with 8 workers.
- **fly-b (8 workers), 40 s of movement** [one pair; repeat running as fly-c (2+2) and fly-d (8)]: textures mean of p50 92 -> 13 ms, of p90 275 -> 76 ms, worst 906 -> 584 ms. Other reads mean of p50 155 -> 34 ms, of p90 320 -> 110 ms, worst 1,457 -> 561 ms. It also finished more in the same 40 s: 8.8 -> 11.6 GB. Frame 88.0 -> 86.5 ms, GPU 63.0 -> 66.8 ms.
- fly-c is void: the launch never reached the world. fly.sh now presses Enter until the flight starts, settles 45 s instead of 20, and records sound (WINMAC_AUDIO_DIAG=1; mixer_hz must stay at 187.5). Runs fly-e to fly-j are void too: the camera was created during loading, the game took it back, and only the streaming focus moved (picture shows the player standing). The script now waits 60 s after a player exists. New set: fly-k, fly-n (2+2), fly-l, fly-o (8), fly-m, fly-p (4). Read with `node run/window.js fly-k fly-l fly-m fly-n fly-o fly-p`, and check shot-<tag>-1.png and -4.png before using a run. fly-a and fly-b pass that check.
- The 2+2 limit came with WinMac commit 24c76e8 to protect render and sound; docs/macos.md suggests 4 workers when sound falters. So sound decides, not only waits.

### 24.5 Names from VISE's notes (theirs, not checked by us yet)
- Streaming focus 0x14AB56F20: +0 mode (0 none, 1 entity, 2 position + velocity), +0x10 position, +0x20 velocity. Set by script functions 0x14446B4C0 (position, velocity), 0x14446B500 (entity); cleared at 0x145885500.
- High detail area: set 0x1422033D0 (position, radius), clear 0x142203430.
- Rendered camera position 0x14A02CF70 and field of view 0x14A02CF90. Load scene state byte 0x149DD7D4D.
- Component getters for vehicles (51), peds (77), objects (31): docs/re-deep/ecs-components-1.0.2.1.json.
- **Pictures**: the first screencapture of a run can return an old image (fly-k-1 shows the start-up screen although the flight was running). fly.sh now takes a throwaway picture first.
- **fly-k (2+2)**, valid: textures 63,098 reads, 2,947 MB, mean of p50 102 ms, of p90 232 ms, worst 1,324 ms. Other reads mean of p50 187 ms, of p90 379 ms. Up to 1,669 waiting. Frame 86.2 ms, GPU 66.3 ms, worst frame 1,150 ms. Sound mixer 187.1 Hz mean, 185.2 lowest (needs 187.5). It agrees with fly-a.
- **Where streaming is centred** [C]: 0x1406B0020 (reached from the frame update) writes the streaming position 0x14AB56F80 and velocity 0x14AB56F90 from a source chosen by 0x14AB56F74: 0 and 1 for the normal sources, 2 for the script focus. More streaming volumes are at 0x14AB56FB0, 0x7B0 bytes each, count 0x14AB56FA4.
- **fly-l (8), second valid pair with fly-k** [C on this M1 Max, straight flight]: textures mean of p50 102 -> 17 ms, of p90 232 -> 88 ms, worst 1,324 -> 593 ms. Other reads mean of p50 187 -> 44 ms, of p90 379 -> 126 ms. Unpacked in the same 40 s: 7.9 -> 11.1 GB. Frame 86.2 -> 86.1 ms, GPU 66.3 -> 66.9 ms, sound mixer mean 187.1 in both, lowest 185.2 -> 186.0. Worst frame about 1.1 s in both (cause not known).
- **Conclusion**: with WinMac's default, unpacking threads are the bottleneck for late detail on this Mac. Try now without a build: WINMAC_DSTORAGE_WORKERS=8. Not measured: M6, real driving with traffic, ray tracing quality modes, heat over a long session.
- Open: how much is left after that (one full-speed read takes about 1.2 ms; queue peaks of over 1,000 remain), and the 1.1 s frame.

### 24.6 Shortcuts for texture and model loading: status
| step | shortcut | status |
|---|---|---|
| waiting to be read | 8 unpacking threads instead of 2+2 | proven in two pairs, M1 Max only |
| unpacking | keep an own unpacked, untiled copy on disk (only visited areas; all of it is about 152 GB against 62) | not tested; zlib is 89% of the data at 288 MB/s per thread, untiling is 11,082 MB/s |
| moving | unpack and untile in one step, straight into staging | not tested; expected smaller |
| showing | release finished batches out of order (0x140121F20 stops at the first unfinished one) | not tested; changes game logic |
| asking earlier | use the streaming velocity 0x14AB56F90 to load further ahead | how the game uses it is not read yet |
| address lookup | map window B to a Metal address | dropped: 0 vertex, mesh or pixel programs use it, 202 of 5,467 compute |
- The 1.0 to 1.15 s frames in fly-k and fly-l come at +14 s and +27 s, about when run/shot takes its pictures. Probably caused by the pictures, not the game. To check: one flight without pictures. `node run/hitches.js <tag>` lists long frames.
- **fly-m (4 workers), one run**: textures mean of p50 57 ms, of p90 169 ms, worst 764 ms; other reads 105 and 253 ms; frame 80.1 ms, GPU 64.0 ms, mixer mean 187.3. Between 2+2 and 8. Repeats running: fly-n (2+2), fly-o (8), fly-p (4).
- Next: work/untile gets a mode that compares, per texture and per thread, (a) today's path zlib + untile, (b) an own copy stored untiled as LZ4, (c) stored raw, for speed and size.
- **fly-n (2+2), third valid default run**: textures mean of p50 73 ms, of p90 252 ms, worst 691 ms; other reads 185 and 366 ms; frame 84.1 ms, GPU 65.9 ms, mixer mean 187.2.
- **Correction to 24.6: an unpacked copy on disk already exists in WinMac**: WINMAC_DSTORAGE_STORE=1 (dsstore.rs), off by default. It keeps unpacked BCPack and zlib data, still in AMD layout, in <cache>/dstorage-store (data.bin, index.bin), 4 GiB per kind by default (WINMAC_DSTORAGE_STORE_ZLIB_MB, _BCPACK_MB). WinMac unpacks with zlib-rs inside Rosetta. In-memory caches: WINMAC_DSTORAGE_MEMCACHE (BCPack, on with 1 GiB here), WINMAC_DSTORAGE_MEMCACHE_ZLIB (off).
- Test queued after fly-p: fly-q (8 workers + store, filling it), fly-r (same, reading from it). Then `COPY=1 untile` for own-copy formats on a quiet machine.
- **fly-o (8), third valid pair with fly-n** : textures mean of p50 73 -> 14 ms, of p90 252 -> 69 ms; other reads 185 -> 31 ms and 366 -> 116 ms; unpacked 9.1 -> 12.0 GB; frame 84.1 -> 76.9 ms; mixer mean 187.2 -> 187.3. **Three of three pairs agree** (a/b, k/l, n/o).
- Streaming velocity source [C]: 0x1406B0090 -> 0x140548A60: with a script focus the velocity given by the script, with an entity focus that entity's velocity, otherwise 0x140548B00.
- **Velocity does not make the game load ahead** [C for this global]: 0x14AB56F90 has one reader, 0x143D43BD0 (per character or vehicle update), which compares it with the object's own velocity; above 30 m/s of difference (squared 900) it can pick a cheaper update. No use in streaming found. The "asking earlier" row in 24.6 therefore has no existing hook here.
- **CLOSED by the user (2026-12-23)**: WinMac's ARM64EC backend lowers CPU use by about 30% and the M6 is much faster per core (user's figures), so loading speed is not a concern there. Do not continue 24; the disk store and own-copy tests were not run. Back to mapping the frame (section 20).

## 25. How the detail level of an object is chosen, per view [C]
(An earlier version of this section called the low five bits a list number. That was wrong: they are detail levels.)
0x1425F7910 asks each drawable, once per view, for a 16-bit detail key (method +0x60 of the object at drawable +0x28):

| bits | meaning |
|---|---|
| 0 to 4 | which detail levels to draw, one bit per level (level 0 is the finest) |
| 5 to 12 | fade amount between two levels, 0 to 255 |
| 13 | a fade is running |
| 15 | kept from before; meaning not known |

(Section 15 has the same choice per type; this section adds the key layout and where it is stored.)

Two kinds of object, seen live (15,361 entries, 3 views):
- **Type 6** (method table 0x14646D6D0, key 0x14006DFE0): takes the distance to the **nearest and the farthest point of its box**, finds the level for each (0x1435A4BF0) and asks for **every level in between**. So one big object can be drawn in several levels at once, near parts finer. For some views a per-object mask of allowed levels (+0x2D1 or +0x2D2) is applied. Live values: 0, 1, 2, 3, 4, 6, 7, 8, 12, 14, 15.
- **Type 27** (method table 0x14646D060, key 0x14008FE30): one level from distance (0x1400B0760, adjusted by 0x140A1FE20). During a change it asks for that level **and the next one**, with the fade amount. Live values: 1, 2, 4, 6 (fading, order 7), 8.
- Both can be switched off per object (+0x127, low two bits).
- The chosen levels are stored per view (index = view +0x184, 56 views, header = capacity, count, pointer): 0x148563B88 for type 6 (16 bytes: object, levels, -1) and 0x148563F08 for type 27 (24 bytes: drawable, object, levels, fade).
- Tool: `reverse-engineering/live-game/listkinds.js` (its "list" column is the level mask, "order" the fade).

## 26. Tour of scenes with VISE (running): which passes wake up in other weather, places and times
`reverse-engineering/live-game/tour.sh`, script `reverse-engineering/live-game/tour.luau`, captures every 150 frames in run/frames, scene times in run/data/tour.scenes.

## 27. All draw lists of a view: content, rule, pass
**How to read it.** A view has 35 lists of 0x30 bytes. The main camera filler 0x1425F7910 has the list number written into its code, one append per rule. Rules: `node work/listrules.js 1425f7910` (saved: work/listrules-main.txt) [C]. Drawing passes: `node work/listcalls.js <callers of 0x144FF4760>` [C]. Content: live, main camera (view 29), night in a storm, `node run/listtypes.js 29` [C for that scene].
- Drawable flags used by the rules: pass bits at +0x34 (4 = G-buffer, 8 = transparent work, 0x10, 0x20, 0x40), shape kind +0x30, group +0x96 (low 4 bits).
- Object types: 0 people, 1 vehicles, 2, 7 and 26 single models, 6 static batches, 9 kind 10 (not named), 15 objects, 27 batches, 8 distant models (kind 13).

| List | Seen live (type: count) | Rule in short | Drawn by pass |
|---|---|---|---|
| 0 | single models 2, objects, 7 | pass bit 4, no other rule fits | 67 G-buffer; also shadows 21, 41, mask 60, mirror 43, 44 |
| 1 | type 9 only | object type is 9 | same as 0, and puddles 42 |
| 2 | objects, 7 | shape kind 4 and no batch | same as 0 |
| 3 | batches 6 and 27, people | object type 6, 8 or 27 | same as 0 |
| 4 | vehicles only | draw group 2 (`var_164 & 4`) | same as 0 |
| 5 | empty | drawable +0x20 has flag 0x10 at +0x9B | lighting 1 (0x1425EEA00 -> 0x14329D1A0); 0x142030A40 hands it to 1, 11, 15, 30, 43 |
| 6 | people | low nibble test sets it | 68, mask 60, mirror 43 |
| 7 | static batches (1,082) | group is not 0 or 5, and static | 69, 70 |
| 8 | single models | as 7, but not static (+0x94 low bits 0) | 65, 70 |
| 9 | 3 single models | group bits 4 to 6 are 4, or special | 65, 71 |
| 10 | 2 people | very near the camera (distance below 17) | 65 |
| 11 to 17 | see tool | pass bit 0x20: same split again as 0 to 5 (12 = type 9, 13 = objects, 14, 15 = batches, 16, 17 = vehicles) | 73 cut-out materials; 12 and 13 also sun shadows 48 |
| 18, 19, 20 | mixed, vehicles, people | pass bit 0x10, split by kind and type | 74 |
| 21 | everything transparent-capable | neither of the plain G-buffer cases | 75, 74, transparents 11, 13, 14 |
| 22 | empty | pass bit 8 and flag 0x8000 | lighting 1 (direct call in 0x1415B4AB0) |
| 23 | mixed | pass bit 8 | transparents 11, 13, 14 |
| 24 | 5 single models | pass bit 0x40 | **water surfaces**: read by the water renderer (0x142920E30, 0x142920290, 0x14122F7A0, 0x14291CB20), reached from lighting 1; not through 0x144FF4760 |
| 26, 27, 28 | static batches; batches; distant models | far group (+0x96 bits 4 to 6 are 3); 27 = batches flagged at +0x33C, 28 and 29 = draw group 13 | 76; 26 also 74 |
| 29 | distant models (97) | draw group 13, second kind | 77, 74 |
| 30 | vehicles | pass bits 0x88 and kind 2 | 13 (0x1425CEDB0) |
| 31, 32, 34 | empty | object is in the special set 0x14AB43350 | 67 through 0x140139790 |
| 33 | empty | same set, pass bit 8 | 15, 30 |

So **pass 77 draws distant models of list 29** (an earlier note said lists 0 and 3; that was a misread of its offsets). Lists 25 and above 34 are not filled by the main camera filler.

## 28. Flat ground after the teleport to the Keys (closed: did not repeat, cause not found)
- Seen in scene keys-beach (-2275.58, -5708.98, 4.33) of `reverse-engineering/live-game/tour.sh tour`: ground is one flat beige colour, buildings and people are fine. Picture: run/shot-tour-keys-beach.png.
- Ground is textured in the street scenes (rain-noon, clear-sunset) and under water, all with the same forced camera and streaming point. So forcing those is not enough by itself to cause it. [C]
- Terrain draws use the same program pair in the street and the Keys: MS_VS_TransformTerrainNormalTint + PS_DeferredTexturedStdNC (102 and 170 draws, frames 4506 and 5406). Not a missing program. [C]
- The five mesh programs over Metal's 32 KB output limit are people decals and MS_VS_TransformD, not terrain. [C]
- Second run, same spot, forced camera and streaming point still on: pavement has full detail (run/shot-ground-keys-forced-1.png); the user also sees it fixed. So it is intermittent and not caused by the forcing. If it returns, compare the textures bound to the terrain draws in both runs. [C]
- Cause not known. Test used: `reverse-engineering/live-game/tour.sh ground ground.luau` (same place with the forced camera and streaming point, then without, then back to the street).

## 29. Scene tour: commands per pass in nine scenes, and passes named by it
Commands (draws, dispatches, indirect) per pass, one capture per scene, taken 12 s or more away from a scene change. `node run/tourpasses.js tour run/frames-old`. "-" = pass not seen, 0 = ran without drawing. Command counts are not GPU cost, and one capture per scene is a single sample.

```
pass fn         rain-noon 0028 storm-night 00 fog-dawn 00390 clear-sunset 0 keys-beach 005 bay-water 0075 under-water 00 high-above 009   marsh 009756
   1 1415b4ab0            2068           2461           2108           2417           1715           2365           2635           2674           2507
   7 1408d8220               -              -              -              -              -              4              4              -              -
   8 140986af0               0              0              0              0              0              0              0              0              0
  11 141258ae0             690            653            680            757            502           1489           1586            990           1245
  13 1411544c0             118             79            110            199             36            190            193             89            157
  14 141304de0             247            179            220            362             95            469            500            202            275
  15 1404adb70             212            214            214            222            218            216            230            212            218
  17 140a8dd10               0              0              0              0            194            206            216            642            484
  21 140657290               -            856            404           1547              8            408            574              -              -
  27 1406b6710               0              -              -              0              0              0              0              0              0
  30 140fdaae0               0              4              4              4              4              4             31              8              4
  33 1409ad250               8              8              8              8              8              8              8              8              8
  36 1404413c0             448            751            750            510            448            442            445            440            482
  40 140557aa0              44             44             44              4              4              4              4              4              4
  41 143299fa0             346            574            550            320            130              -              -              -              -
  42 14122d9d0             304            236            244            290            104            266            266            110            224
  44 1432bab40               0              0              0              0             32             18             18              0             26
  58 140c02540             226            285            188            126             74            108            268             76            241
  65 141353d50             780            808            564           1450            208            494            512            994            895
  66 140cef7f0              16             10             10             10             10              6              6              6             16
  67 140fd2d90             620            478            533            830            152            374            366             96            566
  68 140d85530             190             64             20             86              -              -              -              -            119
  69 140dc0130            2204           1018           1520           1416            388            440            426           1912           2358
  70 140dc05d0             640            634            191           1212             52            152            186            970            449
  71 140d8b450              90             84            253            168             52            248            238             18            384
  73 140d606b0             256            154            162            215             30            107            102            290            238
  74 1411ce1a0             395            208            578            514             98            302            304             24            396
  75 140e50c90             198            154            471            462            116            158            156             38            606
  76 140f08d30             524            358            506            667            488            318            326            302            795
  77 140ec9f40             108             68             88            102            178             82             84             18             56
  79 141191c00              84             65             56             38             38             38             38             38             55
  81 140d01b20             110             76             76             86             74             74             74             74            128
  82 140c4ce60              14             14             14             14             14             56             56             56             56
```

Program names per pass: `node run/passprogs.js tour <frame> <passes>`.
- **79 = hair** [C]: strands drawn into a visibility buffer (VS_HairStrandGeometry + PS_HairStrandVBuffer, or in compute by CS_VisHair), tiles sorted (CS_HairTileClassify), then resolved into the G-buffer (CS_ResolveToGBufferTiled_0 to 7).
- **17 = water simulation** [C]: disturbers, flow direction, foam, time step and sweep solver (CS_Sweep), ocean FFT (CS_InverseFFT_X and Y), displacement, height look-ups. Off in the street scenes, on at sunset, beach, water, high above and marsh.
- **44 = trail map** [C]: CS_TrailMap* clear, blur, fade, mips, and a read-back copy. Draws at beach, water and marsh, not in the street.
- **82** also clears the virtual shadow table and irradiance cache activation, builds depth pyramids and, near deep water, the ocean gradients (14 commands becomes 56).
- **7** runs only in the two water scenes: 4 draws with sga_dr_vs_pos_color_tex + default_ps_tex.
- After the jump to the bay, pass 69 (static world) had no draws until about 58 s later (frames 6906 and 7056). A flat picture there before that likely shows an area not loaded yet [L].
- **3** (0x14082F3B0 -> 0x14082F3D0) draws nothing [C]: it copies 0x5000 bytes from 0x14766C550 + slot * 0x5000 into the GPU buffer at 0x147676560, with a barrier before and after. The function that references this phase (0x140CC89C0) sets up the shaders billboard_nobump, imposter and imposternodiscard, so this is most likely the imposter data table [L].
- **7** (0x1408D8220) replays a recorded list of 2D draws through 0x1401E9FD0 -> 0x1450A5A60. **6** (0x140DB6510) and 7 are both set up from 0x141EB9FD0. What fills the list is not known.
- **8** (0x140986AF0) opens two empty-looking steps (0x13, 0x14) and runs 0x141F6AA80. No commands in any of the nine scenes.
- Flat ground (section 28): the second run shows the same Keys spot with parking lines, stains and a car, none of which were in the flat picture. That fits "not loaded yet" better than a drawing fault [L].

## 30. Ray scene, terrain pages and lighting steps
- **Ray structures are built by 0x14093CD10** (jumps to 0x14093CD30), the function of passes 37 and 78 [C]: recorder now logs builds (`node run/rays.js <frame>`). In the first capture: 4 calls of sga_gfx_BuildBvh, 5 structures each, two per frame, all with this chain. Builds are queued and go out when compute state is flushed (0x14248C2A0).
- **Pass 27 (0x1406B6710)** recorded no build, copy, draw or dispatch in any capture. Its code has barriers for ray resources (0x1484DCC18, 0x1484DCC20) and a path to 0x14326DB40, near the `bvh_skinning` shaders. So it is ray scene preparation that has nothing to do in this setup [L].
- **Virtual texture pages are the terrain's** [C for the names]: 0x1432860D0 creates `terrain_virtual_texture`, `terrain_indirection_texture` and a read-back buffer; 0x14328AD30 updates the page table. No other user of this system has been found.
- **Lighting steps have numbers only** (sga_BeginPass 0x3E to 0x53 in 0x1415B4AB0); sga_BeginPass stores the number and nothing else, so no names exist to recover. Name them by their programs.

### Lighting (0x1415B4AB0) step by step [C for programs and order, words are mine]
From the marsh capture (frame 9756, two frames of commands): `node run/lightsteps.js tour run/frames-old/frame-009756.txt`, full program lists in run/data/lightsteps-marsh.txt. The code has 19 direct sga_BeginPass calls; an earlier note counted 28 markers, the rest would be inside called functions.

| Step | Commands | What it does |
|---|---|---|
| 3E, 41, 4F, 53 | 0 | nothing recorded in this capture |
| 3F | 2 | clear screen tile arguments |
| 40 | 151 | water surface: build and cull patches, rasterize them |
| 42 | 38 | water line and under-water tile classification, near plane |
| 43 | 2 | decals on water |
| 44 | 154 | water height from above, wind ripples, then weathering (wet, dirt) per material tile |
| 45 | 256 | particles: emit, update, sort, prepare for drawing |
| 46 | 148 | ray budget: primary ray and screen probe requests, light clusters, shadow tile classification, screen space rays first |
| 47 | 82 | trace: alpha, sky radiance, fog volumes, ray traced shadows, distant shadows, irradiance cache |
| 48 | 220 | sort hits by material (shader bins), then resolve primary hits |
| 49 | 674 | shade: irradiance cache, reflections, screen probes; spatial filters |
| 4A | 10 | final gather: probes to pixels, bent cones, caustics |
| 4B | 12 | denoise: spatial filter, temporal resolve, blur, history |
| 4E | 88 | shadow edges, distant window lights into the G-buffer |
| 50 | 615 | **the actual lighting**: one full-screen tiled draw per material kind (TL_PS_PBR_*), then skin, local lights, vehicle lights at the horizon |
| 52 | 55 | light atlas for particles |

So the lighting pass traces first, then sorts hits by material, shades, denoises, and only then lights the screen by material tile.

### Can the metadata speed up ray tracing? (user question; ideas, nothing measured yet)
- What WinMac already does (bench-logs/drive.log) [C]: Metal structures built from the game's own calls, refits on (19,203 so far, 0 updates forced to a full build), compacted sizes asked. Latest scene top level 2,580 instances, second one 1,015. Rays run through Metal ray queries (tools/macos/play-logged.sh).
- Ideas for our layer: (1) per ray kind choose instances by object type, size and distance, (2) mark geometry opaque when its material has no cut-out, after checking what the game already sets, (3) change the ray budget of step 46, (4) replace the console's hit sorting (steps 46 to 48) with intersector calls where possible.
- This M1 Max has no ray tracing hardware and its rays miss (section 20), so test on the M6. No ray cost per program is available yet: the GPU rows give pipeline addresses, not names.
- Driving attempt 2: six presses of F beside a parked car did not enter it.

### More from the interior run
- **Pass 6 = videos on screens in the world** [C]: goes through up to 58 movie slots (0x149166060, count 0x149187418) and draws each playing one into its texture with VS_Bink + PS_BinkNoAlpha.
- Interior scenes (run/data/drive-passes.txt, frames in run/frames-drive1): scene 2 is a surf shop. It runs the same passes as outdoors; no interior-only pass showed up. The interior number read back as 0 there, and walls were missing, so it may not have been fully loaded.
- Pass 8: walks a double-buffered queue of draw objects (0x1474F76C0, count 0x1474F76D8) through 0x144FC67A0; writers include 0x14542F160 and 0x14542F3D0. The queue was empty in every capture.
- **Pass 7 = screens attached to objects** [C for the source, from script call names]: its list is built each frame by 0x1401CDA20 -> 0x145087A20 (24-byte entries, count by 0x1401CDA80) from the tables at 0x147661188 to 0x14766120C. Script calls that reach those tables: ENTITY::_SET_ENTITY_RENDER_TARGETS, _REGISTER_ENTITY_VISUAL_STATE_MODEL, _UPDATE_VISUAL_STATE_ON_ENTITY, GRAPHICS::_REMOVE_PER_ENTITY_RENDER_TARGET, HUD::_GET_ENTITY_RENDER_TARGET_ID.
- **Pass 8**: the queue is not empty after all: 12 entries in each of its 3 slots, read live, yet the pass records no commands. A filter (0x1422D3C50) keeps only entries with the byte at +0x11 set. The function that fills it (0x140963510 -> 0x140963640) handles `Swatch_e`, so UI movies drawn to textures is likely [L].
- Driving capture: still missing. VISE's menu accepts commands but does not open in the recorder build.

## 31. Passes that had no description (11 of the 48 in code)
Tags: [C] seen in code or a capture, [L] likely, [?] open. Checked against two captures (drive1 frame 8106, tour frame 3306).
- **68** skinned models into the G-buffer: 6 draws of MSNC_VS_TransformSkinD+PS_DeferredTextured in one capture, none in the other [C].
- **71** G-buffer models by mesh shader, with its own GPU culling (CS_BatchCullInitArgs, CS_BatchCullMeshlets, CS_BatchCullPreSkinnedMeshlets) [C].
- **16** (0x1408E8EC0) runs 0x142618030 and 0x1426183F0. Texture names found nearby: exposure compensation, tone map curve, FastMip outputs. So exposure / tone mapping [L]. No draws in either capture.
- **72** (0x14096A620) runs only if the byte 0x1484DB788 is set (read 1 live); calls 0x140E4B760, which reaches terrain_geometry [L: terrain]. No draws in either capture.
- **18** (0x1432B1100) sky scattering read back to the CPU [L]: job 0x143273D60 copies through 0x14849AD08 only if 0x14848DFF0 == 1; that flag is written by 0x1415E3F90, which names scattering_transmittance_system and CpuReadBackShaderResourceBuffer. Flag read 0 live, so off at that moment.
- **46, 47** (0x14048D690, 0x14048D6C0) begin and end a phase with nothing between in this code [C].
- **20** (0x140004380) is an empty function in this build [C].
- **48** (0x14132B9B0) cascaded shadow drawing: draws the same two model lists once per cascade view, view records 0x450 apart, pass step 0x36 [C for the loop, L for the name]. No draws in either capture.
- **19** (0x140652960 / 0x14550C7C0, view 40): on the CPU, sorts a list of up to 2,048 items (92 bytes each: position, radius) into a world grid around the camera and uploads both buffers, 0x148527C28 (items) and 0x148527C30 (13,500 x 20 bytes, which fits 30 x 30 x 15 cells) [C for buffers and the snap of the camera position to 16 units, L for the grid shape]. Phase object at 0x148527DD0, count at +0x1204, list at +0x1208. Filled by 0x1450ECFD0 from the manager at 0x148527DC8, set up by 0x140CBF8A0 with cube-face matrices; its update 0x1402299B0 reaches the code that creates shadowZCM. So local light shadows [L]. Live test at the Keys shops: 0 items by day, 65 after setting the clock to 23:30, same spot, nothing else changed [C]. The pass itself still records no draws, only uploads.
- **45** (0x140F23EB0, view 42): run-time decals [C for the feed, L for what is drawn]. Script calls GRAPHICS::ADD_DECAL and _ADD_DECAL_WITH_PARAMS reach 0x14095B900 -> 0x14095BA80, which takes one of up to 0x2304 (8,964) slots; the trail code (ADD_PETROL_TRAIL_DECAL_INFO, vfx_trail, 0x1410607A0) feeds it too. The pass (object 0x148527C20 = 0x14856F160) goes through its new items one by one (0x14200E2E0, 0x14122E200) and owns two texture sets: 0x148527C08 (35 slots) and 0x148527C10 (512 slots). So new decals are prepared into shared textures here and projected later in pass 81. No draws in the two captures checked: nothing new was added.
- **80** (0x1407E5BF0) runs only if the 64-bit masks 0x147C177B8 and 0x1498E6410 overlap; read live as 0 and 0x20000000, so off. Draws lists 0 and 3 through 0x143297080 [C]. The table behind it (0x147C17738, 240-byte records, 10 live) is used by the code creating smh_modify, smh_accessory and hair_resolve, so a second hair path [L]. Pass 79 is the hair pass seen before (section 27).

- Still open here: why 72 records nothing while its switch is on, and what pass 8 shows when its objects are on.

- **8**, closed: its queue held 12 objects live, all of class table 0x1461B4FA0 (copies 0x1461B4F60); the 8 copies read all had the byte at +0x11 clear, so the filter 0x1422D3C50 drops them and nothing is drawn [C]. What the objects show is [?].
- **27** (0x1406B6710): begins pass step 0x36, calls 0x1406B6CD0, which reaches the code that creates bvh_skinning, bvh_skinning_smh and instance_rotation_fixup. So GPU skinning of animated models for the ray scene [L]. No commands in any capture.
- Live test for 45: ADD_DECAL called about 250 times with guessed types 1010, 1110, 3020, 4010, 4020, 9000 returned 0 every time and the pass stayed empty. Those types are not valid here. Its vectors are packed two cells each (x|y, then z), not three as the VISE header says (run/decal.luau).
- Night, pass 79 adds 68 CS_VisHair dispatches that the day capture did not have; pass 81 adds VS_Decal_Dynamic.

## 32. GPU cost per pass with rays on (M1 Max, 1280x720 output, scene at 736x416, Keys shops)
- **Method trap** [C]: WINMAC_METAL_GPU_TIMES=2 (a timer per program) splits a frame into 1,172 compute encoders and each costs about 49 us even when nearly empty. The frame then shows 99 ms of compute and 5.6 fps; at normal timing the same spot by day shows 18.9 ms compute and 25.1 ms render at 17.4 fps. Do not use shares from runs cost1 and cost2.
- CS_RaytracingResolve is not one program: 209 programs of that name ran, in 566 dispatches a frame, by day. That is ray hits shaded per material bin.
- Pass 72: its per-frame list (count at 0x14999E494, two copies) was 0 in both copies, read live at the Keys shops. That is why it draws nothing while its switch is on [C]. The switch is set by terrain set-up code (0x143285EE0). It recorded nothing in the 22 older captures sampled either.
- Commands with no known pass in the captures are mostly draws recorded by worker jobs, where the call chain ends before the pass function; they are not extra passes [L].

- **WARNING: poor scene.** The player stands in front of a closed shop, facing a wall, so little of the world is visible. Use section 33 for real play costs. The table below is only good for day against night at that one spot.
- **Result, normal timing (run cost5)** [C for totals, L for the split]. Rays on, 16.7 fps by day and 15.2 at night. Milliseconds a frame: total (compute + render). GPU total a frame: day 43.4, night 46.8.

| Pass | Day | Night |
|---|---|---|
| 1 | 9.3 (6.5 + 2.8) | 9.4 (6.0 + 3.3) |
| no known pass | 8.3 (3.3 + 5.0) | 1.9 (1.8 + 0.2) |
| 21 | 1.3 (0.2 + 1.1) | 8.1 (0.6 + 7.6) |
| 15 | 2.8 (1.7 + 1.1) | 2.6 (1.5 + 1.1) |
| 11 | 2.1 (1.8 + 0.3) | 2.7 (2.3 + 0.4) |
| 36 | 0.3 (0.2 + 0.1) | 2.0 (1.9 + 0.1) |
| 76 | 1.6 (0.1 + 1.5) | 1.5 (0.1 + 1.4) |
| 67 | 1.1 (0.1 + 1.0) | 1.2 (0.1 + 1.1) |
| 70 | 1.1 (0.1 + 1.0) | 1.2 (0.1 + 1.1) |
| 71 | 1.1 (0.1 + 1.0) | 1.2 (0.1 + 1.1) |
| 69 | 1.2 (0.0 + 1.2) | 1.1 (0.0 + 1.1) |
| 42 | 1.0 (0.1 + 0.9) | 1.0 (0.1 + 0.9) |
| 74 | 0.9 (0.0 + 0.9) | 1.0 (0.0 + 1.0) |
| 65 | 0.9 (0.2 + 0.6) | 0.9 (0.3 + 0.6) |
| 81 | 0.8 (0.6 + 0.2) | 0.8 (0.6 + 0.2) |
| 79 | 0.8 (0.1 + 0.7) | 0.8 (0.1 + 0.7) |
| 14 | 0.6 (0.2 + 0.4) | 0.7 (0.2 + 0.5) |
| 75 | 0.6 (0.1 + 0.6) | 0.6 (0.1 + 0.5) |
| 77 | 0.6 (0.0 + 0.6) | 0.6 (0.0 + 0.6) |
| 73 | 0.6 (0.1 + 0.5) | 0.6 (0.1 + 0.5) |
| 13 | 0.5 (0.0 + 0.4) | 0.6 (0.1 + 0.5) |
| 58 | 0.4 (0.4 + 0.0) | 0.2 (0.2 + 0.0) |
| 82 | 0.2 (0.2 + 0.0) | 0.3 (0.3 + 0.0) |
| 40 | 0.0 (0.0 + 0.0) | 0.0 (0.0 + 0.0) |

- How to read it: a GPU batch counts for the pass of its first program. Programs used by several passes are split by how often each pass uses them, so equal numbers for 67, 70 and 71 are an artefact. "No known pass" by day is mostly sun shadow cascades (MS_VS_CascadeShadows_draw, about 4.8 ms a frame), which belong to pass 48, plus culling jobs.
- Day to night: local light shadows (21) grow most; sun cascades nearly vanish. This matches the live count of pass 19: 0 items by day, 65 at night.
- Not placed: 0x4f7200 (MetalFX frame generation) and 0x4f7000 (MetalFX upscaling), once a frame each, about 2.4 ms together and pipeline 0x7f9acf692000 (about 1.4 ms).
- Rays miss on this M1, so ray costs here say nothing about the M6. Run the same script there.
- Tools: run/passcost.js, run/passcost-uses.js, run/daynight.luau, run/costcheck.js, run/quiet.js. Needs the recorder build's own bridge (tools/macos/metal-bridge.sh and tools/metal/bridge/mtl4-cmd-submit.h changes): the game draws through the Metal 4 path.

## 33. On the M6 (2026-12-23)
- **Rays hit** [C]. Same shop spot, 736x416, three captures: CS_RaytracingResolve had about 200 dispatches with work out of about 1,100 a capture (each capture holds two frames of commands), 5,900 thread groups. On the M1 all were empty. The miss shader ran 854 groups against 1,881 groups of screen probe tracing, so about 45% of the probe groups end in a miss; on the M1 about 99%. Tool: `node run/rayhits.js <log> <frames>`.
- The missing hardware as the cause on the M1 is likely, not proven: both ran the same build under Rosetta with the same settings, but they are also different GPUs and drivers.
- Wine's controller code crashed the first start (xinput1_4 to setupapi, null read). Capture runs now use WINMAC_HOST_PADS=0.
- `reverse-engineering/live-game/street.luau` stands at the downtown junction the user saved as spot2 (day and night), then ocean-drive. `reverse-engineering/live-game/launch.sh` uses the user's own setup: Series X, 2304x1440 output, 1344x840 render, rays on.

### Cost per pass in real streets (run street-x3) [C for totals and scenes, L for the split]
M6, Series X profile, 2304x1440 output, 1344x840 render, rays on, normal timing. Camera checked against the wanted place every 10 s (0.00 m off), 0 of 92,000 GPU batches untimed. downtown-day: 21.5 fps, 45.9 ms GPU a frame (timed 30.7 compute + 13.1 render). downtown-night: 19.6 fps, 50.4 ms GPU a frame (timed 32.9 compute + 14.7 render). ocean-drive-day: 19.8 fps, 49.8 ms GPU a frame (timed 31.9 compute + 14.7 render). Rates are before frame generation. Milliseconds a frame:

| Pass | Downtown day | Downtown night | Ocean Drive day |
|---|---|---|---|
| 1 | 13.0 | 11.2 | 12.7 |
| no known pass | 7.3 | 6.6 | 4.2 |
| 11 | 4.7 | 7.2 | 6.4 |
| 15 | 3.5 | 3.4 | 3.7 |
| 17 | 0.0 | 0.0 | 3.0 |
| 21 | 0.0 | 2.5 | 0.0 |
| 67 | 0.9 | 1.1 | 1.2 |
| 36 | 0.1 | 0.1 | 1.1 |
| 65 | 1.0 | 0.9 | 1.0 |
| 69 | 0.8 | 1.0 | 0.1 |
| 76 | 0.2 | 0.2 | 0.9 |
| 71 | 0.9 | 0.8 | 0.8 |
| 14 | 0.8 | 0.8 | 0.8 |
| 70 | 0.8 | 0.8 | 0.4 |
| 82 | 0.3 | 0.7 | 0.8 |
| 79 | 0.7 | 0.6 | 0.7 |
| 81 | 0.6 | 0.6 | 0.6 |
| 77 | 0.0 | 0.0 | 0.5 |
| 75 | 0.3 | 0.5 | 0.5 |
| 30 | 0.5 | 0.5 | 0.5 |
| 74 | 0.4 | 0.4 | 0.4 |
| 13 | 0.3 | 0.4 | 0.2 |
| 42 | 0.3 | 0.3 | 0.2 |
| 73 | 0.3 | 0.3 | 0.2 |
| 58 | 0.2 | 0.3 | 0.0 |
| 68 | 0.2 | 0.2 | 0.0 |

- The split has the same limits as section 32: batches count for their first program, and programs shared by passes are split by count. Pass 1 and pass 11 share the ray programs, so their division is an estimate.
- "No known pass" is mostly blend shape skinning (about 2 ms), meshlet culling jobs (1.8 to 2.6) and, by day, sun cascades (1.3).
- Night adds local light shadows (21) and light shafts from local lights in pass 11 (CS_GatherRaymarchedLocalLightsClassified31, 2.9 ms). Ocean Drive adds water (17).
- 0x4F7000 is MetalFX temporal upscaling and 0x4F7200 MetalFX frame generation (tools/metal/bridge/mtl4-fx.h:17 and :19) [C]. About 1.9 ms and 1.1 to 2.1 ms a frame: the price of upscaling and generated frames, not game passes.
- Rays: 27% (day) to 32% (Ocean Drive) of probe trace groups do not end in the miss shader, and about 320 hit shading dispatches a capture have work (24,900 to 28,600 groups).
- Two traps: with no input the game's idle camera takes over, so a scene needs a script camera that is really on (RENDER_SCRIPT_CAMS with false, false, 0 at the end). And the bridge had only 20 timers in flight, which hid about half the GPU time at night; now 160, with a line in the log for untimed batches. Section 32 was measured with the 20.

## 34. Passes 8, 45 and 80 seen at work (run street-x3, 48 captures)
Each command below has its pass function in a clean call chain (`node run/showpass.js <log> <frame> <pass>`), so these replace the guesses in sections 30 to 32.
- **8 = UI movies drawn into textures** [C]. Frame 1656, just after the save loaded: 96 draws into one 512x1024 target, vector shapes, gradients and text (VBatchVertexCxformEAlpha, VTexTGCxformDither, VBatchText, VText), through 0x144FC67A0 and the vector UI code at 0x14538xxxx. The player stood with the phone in hand, and the target is an upright screen, so the phone is likely [L]. In the other 47 captures it drew nothing.
- **45 = average colour of new surface items** [C for the steps, L for the purpose]. The run-time decal guess was only half right. Frame 1506:
  1. Clear a 560x16 colour and depth target: 35 tiles of 16x16. The code caps the list at 0x23 = 35 items a frame (count at +0x39B8).
  2. Draw each new item into its own tile with the normal G-buffer material shader (after normal meshlet culling).
  3. CS_Reduction averages every tile into a table at 0x148D7AA80: 35,856 bytes = 8,964 entries of 4 bytes. 8,964 (0x2304) is the slot count of the run-time decals (0x14095BA80), so one colour per decal slot.
  4. An item that cannot be drawn gets a fallback colour from the CPU instead (up to 512 a frame, list at +0x39BC, function 0x14200E2E0).
  - It ran in 1 of 48 captures: only when there are new items.
  - Who uses the colours is open. 0x1435BFAD0 (called by pass 44's draw code 0x1432BAB40 through 0x1415D6110) only sets draw state when the table exists. A single colour per decal is what ray hits would need [?].
- **80 = extra opaque meshes in the G-buffer** [C]. Not a second hair pass. It draws lists 0 and 3 (plain and alpha clip) of its own mask with PS_DeferredTextured into the full 1344x840 G-buffer. Seen in 4 of 48 captures, 2 to 3 draws of 3 to 14 meshlets. It runs when the current view's bit (0x1498E6410) is in the mask 0x147C177B8, which 0x1454B60F0 collects from the active records of the table at 0x147C17738. That table is also used where smh_accessory is created, so small accessories in strand hair are likely, for example the player's hair tie [L].
- Still never seen with commands: 7, 16, 18, 19, 20, 46, 47, 48, 72. For 48 and 19 the work runs in jobs whose chain ends before the pass function (section 32).
- **VISE's own menu cannot show in WinMac**: it draws through DirectX 12, the picture goes out through Metal. The user's working spawner is their own Metal port. Scripts use VISE's Lua hooks instead (`reverse-engineering/live-game/taxi.luau`).

## 35. Moving at car speed (run move1, M6, same settings as section 33)
Player and camera moved along a road the user drove (25 m/s, `reverse-engineering/live-game/route.luau`). Clean windows only: move-day-2 and move-night. The idle camera took over for part of move-day-1, and in still-day the player was 522 m from the camera, so those two are not used for conclusions.

| | Moving, day | Moving, night |
|---|---|---|
| fps | 17.3 | 11.2 |
| GPU ms a frame (compute + render) | 54 (39 + 15) | 73 (50 + 23) |
| pass 1 | 12.5 | 14.8 |
| pass 11 | 7.7 | 10.4 |
| no known pass | 5.7 | 2.9 |
| pass 21, local shadows | 0 | 5.9 |
| pass 15 | 4.1 | 4.9 |
| pass 17, water | 4.0 | 3.5 |
| pass 36 | 1.3 | 1.8 |

- fps and totals [C]; the split has the limits of section 32 [L]. Other places than section 33, so do not read the difference as "the cost of moving".
- Pass 17 costs about 4 ms with little or no water in view: nearly all of it is CS_Sweep, the water simulation [L: seen in two pictures only].
- Moving showed no pass that was unseen before: 7, 16, 18, 19, 20, 46, 47, 48 and 72 still never appear (`reverse-engineering/live-game/passlist.js`, 8 captures) [C].

## 36. Pass 27 and its neighbours (owner 0x14200DDE0, render phase 33)
`reverse-engineering/live-game/whoran.js <functions> <frames>` counts commands by function over all captures (145). It finds passes that passlist.js misses, because that tool counts only draws, dispatches, copies and clears.
- **The owner picks one of two versions** by bit 0 of the byte 0x1484DDA00 [C]:
  - set: passes 23 and up, one per cascade (count at +0x49E8 of the owner, function 0x14111C550), then 48 (0x14132B9B0), then 27 (0x1406B6710)
  - clear: only pass 28 (0x140D29A00)
- **0x14111C550 = sun shadow cascades** [C for the target]: draws into one depth texture of 2048 x 8192. Ran in 91 captures, two depth clears a capture.
- **0x140D29A00 (28)**: only clears a depth target. Ran in 13 captures: the version for "no sun shadows to draw" [L].
- **27 does run**: in the same 91 captures, one list opened each, no draw or dispatch. It calls 0x14326DB40 (ray scene builder) only when the ray structure is not ready, moves about seven textures to their reading state, and closes the sun shadow phase. So "never seen" was wrong: it is a **hand-over pass**, transitions only, unless the ray scene is missing [C for the calls, L for the purpose].
- **48** still never ran: no command from 0x14132B9B0 in 145 captures.
- The other 41 captures ran neither version [?].

### The other "never seen" passes, from their code (`reverse-engineering/code-analysis/calls.js <function>` lists what a function calls)
| Pass | Function | Result |
|---|---|---|
| 46, 47 | 0x14048D690, 0x14048D6C0 | **empty in this build** [C]: begin the phase (number 0x2E for 46), end it, nothing between. They can never record a command |
| 20 | 0x140004380 | **a bare return** [C] |
| 7 | 0x1408D8220 | **does run** [C]: 4 captures (run "tour", frames 7356 to 8256). Two full-screen draws a frame from 0x1429E3CB2's function, same program, texture A (1024 x 1024, format 28) then A read into B: a two-step screen-space effect or blur. Skipped when its object at the owner is missing or bit 0 of +0x8A0 is clear. Effect not named [?] |
| 18 | 0x1432B1100 | one call, 0x143274D50 -> 0x144E39D60. Never ran |
| 19 | 0x140652960, 0x14550C7C0 | first is only bookkeeping; the second transitions two resources and starts jobs. Commands would show under the jobs, not here |
| 16 | 0x1408E8EC0 | exposure and tone mapping (0x142618030, 0x1426183F0). Never ran here |
| 48 | 0x14132B9B0 | cascade drawing of two model lists. Never ran |
| 72 | 0x14096A620 | needs 0x140229BC0 to say yes. Never ran |

So truly unexplained when-does-it-run cases left: 16, 18, 48, 72.

### Follow-up with async compute on (run async1)
- **27 is the wait for the async queues** [C]: in these captures it records two GPU waits (0x142484AD0) a capture. Async job 4 (skinning and ray structure builds, docs/graphics-interface/layer-spec.md section 18) must be done before rays use them. With async off nothing is left to wait for, so only an empty list shows.
- **18 does run** [C], under 0x14107CBC0: its owner 0x140798ED0 picks 0x14107CBB0 (jump to it) or, when the feature is off, 0x1432B10F0, which only resets. In 14 of 16 captures.
- **72** needs draw list 26 (static batches, far group) not empty and the byte 0x1484DB788. Its owner 0x140137470 queues the scene passes 66 to 82 each by its list count (view +0x210, list record 0x30 bytes, count at +0x24): 67 always when list 0 has entries, 68 by list 6, 76 and 72 by list 26, then list 29 [C for those read].
- Left without an answer: 16 and 48 (never a command), 72 (never a draw).
- **18 = sky and ambient light** [C, `reverse-engineering/live-game/fnprogs.js`]: sky atmosphere tables, sky radiance cache, cloud scattering cache (a slice per frame), a 128 x 128 sky reflection with its mips, ambient cube, ambient map in classified tiles, light map with propagation, scene light mix. 14 compute programs and one full-screen draw a frame.
- **7 = a picture into a 1024 x 1024 texture** [C]: simple textured quads (sga_dr_vs_pos_color_tex + default_ps_tex), twice, second texture from the first. Fits an in-game screen or a phone picture [L].
