# rage::sga map, draft 9 (2026-12-23)

Build: game_scarlett_master.exe, sha256 e95020b2..., linked 2026-11-14, base 0x140000000.
Source: Binary Ninja Free 6.0 over MCP, plus raw byte scans of the exe. Taken before analysis finished.
Function names are ours. Slot names come from mandy docs/d3d12_xs_console_abi.md and macbox-gdk crates/gdk-gpu/src/list.rs (facts only).
[C] confirmed by GUID, argument shape or slot table. [L] likely. [?] open. Pass tables are in docs/graphics-interface/passes.md.

## Verdict
A cut at sga looks feasible, and the function set is small [L].
- There are two contexts: graphics and async compute. The list-allocation helpers 0x142474BE0 and 0x142474C50 are called only by the two
  openers, 0x140188430 and 0x142474A90. No separate copy context was found.
- Lists open lazily, so code that uses one normally calls an opener. Graphics: 45 functions (35 that reference +0x127C8 plus 10 more openers).
  Async: 11 functions. 56 in total (fns listed in listfns.txt, extra.txt, async.txt).
- Local-variable check on those 56: the only hand-off of a list to other code is to XboxBvhBuilder.dll (6 functions).
- 484 further functions write dirty flags inline. Decompiled and searched: none names the list, opener, device or known packet words.
- RUNTIME CHECK (13,412 presented frames including gameplay, about 337 million list calls, none dropped): 27 of the 56 functions were seen recording.
  Every other game caller was traced back to a mapped function that jumps to the list method, except these, which the static search missed:
  0x140007270 close list, 0x142474CC0 reset list, 0x144E4CA80 bind descriptor heaps, 0x1417F6CF0 create and close a list; plus startup code in 0x142478440.
  They reach the list through the sub-object at +0x12780 or as an argument, so a search for +0x127C8 cannot see them. With the two async helpers below, the set is now 62 plus startup.
- The only other module that records is XboxBvhBuilder.dll (13,227,629 calls).
- That run had async compute off: WinMac disables it when it adds recording threads (WINMAC_SUBRENDER_WORKERS=8, its Mac default).
- SECOND RUN, async compute on (WINMAC_SUBRENDER_WORKERS=5; 4,433 presented frames, about 145 million list calls, none dropped): 9 of the 11 async functions recorded.
  Not seen: 0x14248FFD0 (write 32), 0x140BD96A0 (BVH copy). Two async helpers the static search missed: 0x14010E0B0 close list, 0x144E89D80 bind descriptor heaps.
  Same two submitters. 3 GPU errors at one point in this run, none in the first.
- Over both runs 37 of the original 56 were seen recording. Some of the other 19 only open, close or prepare lists through helpers, so they would not show up as callers.
- Raw data: runtime-callers-gameplay.txt, runtime-callers-async.txt and the matching runtime-compare files.
- Consequence: keep both context layouts byte for byte and replace these functions, plus device, queue and resource creation.

## 1. Command context
| Offset | Meaning |
|---|---|
| +0x08 | current pass id, set by 0x140369A50 [C] |
| +0x20 | pending dirty bits [L] |
| +0x12190 / +0x12194 | used as an index and a stamp in state tracking [?] |
| +0x12328, +0x12330 | bound shader program / pass [L] |
| +0x12520, +0x12528 | dirty flags, sticky dirty flags [C] |
| +0x12640[], count +0x1268C | bound colour targets [L] |
| +0x12680 | bound depth target [L] |
| +0x12780 | list sub-object |
| +0x127C8 | live command list [C] |
| +0x12820 | pending barrier groups; count at +0x2D920 [C] |

Texture view: +0x08 texture, +0x12 packed mip bits. Texture: +0x38 width, +0x3A height, +0x12 state-tracking index [L].

## 2. Command recording
| Function | Job | Evidence |
|---|---|---|
| 0x140188430 | open list if none | [C] |
| 0x140007270 | flush barriers, Close list | [C] slot 9 |
| 0x140057300 | finish list and queue it for submission | [L] |
| 0x1450403A0 | close and reopen the list when the pass id changes | [L] |
| 0x140056CB0 | split / kick the list, 715 call sites | [L] |
| 0x140056A20 | Dispatch, 352 sites | [C] slot 14 |
| 0x1400BFA70 | DrawInstanced (wrapper 0x14517ACC0) | [C] slot 12 |
| 0x140274750, 0x14248CE00 | DrawIndexedInstanced | [C] slot 13 |
| 0x14248D000, 0x14248D1B0 | ExecuteIndirect: DRAW, 16-byte args | [C] |
| 0x14248D350, 0x14248D500 | ExecuteIndirect: DRAW_INDEXED, 20-byte args | [C] |
| 0x14248CA90, 0x14248CBE0 | ExecuteIndirect: DISPATCH, 12-byte args | [C] |
| 0x144E33E10, 0x14555E800 | ExecuteIndirect: DISPATCH_MESH, 12-byte args | [C] |
| 0x140032520 | full graphics state flush, includes target binding | [C] |
| 0x140032130 | light graphics flush, root arguments only | [C] |
| 0x14248C2A0 | compute state flush | [C] |
| 0x1450A5EB0 | clear colour / depth | [C] slots 51, 52 |
| 0x1400320E0 | submit barrier batch (enhanced Barrier) | [C] slot 146 |
| 0x144DBCE00 | resource transition request, 3044 sites | [L] |
| 0x144DBD700 | adds a barrier to the batch | [L] |
| 0x142482AE0 | GPU timestamp / end query | [C] slots 29, 72 |
| 0x142484330 | resolve queries | [C] slot 30 |
| 0x140979650 | GPU memory copy | [L] slot 62 |
| 0x1404F4210 | all buffer and texture copies (CopyBufferRegion, CopyTextureRegionX, CopyResourceX); entry 0x1452DD400, 77 sites | [C] |
| 0x1406C6630, 0x142484AD0 | 64-bit GPU write, GPU wait on memory | [L] slots 72, 74 |
| 0x144ED4670 | pass-hash GPU write | [C] slot 71 |
| 0x1400575F0, 0x14248C1B0 | shading rate image, shading rate | [L] |

Constants: 0x144D9F400 allocates upload memory, 0x144DA8E70 writes the CBV. No sga use of AllocateUploadMemory (slot 148) found.

## 3. Raw packets
Inline code writes packets at list+0x18 and falls back to the vtable when the buffer is full.
There are TWO limits: +0x28 (draw / dispatch) and +0x30 (state and root arguments). Keep the cursor and both limits at zero and every
command arrives as a call; macbox-gdk does this. This matters only if we replace the list object rather than the sga functions.
0x14013E340 also writes dispatch packets: it is the async context Dispatch.

## 4. Passes
- 0x140369A50(ctx, id): numeric pass id, 126 sites. 0x140369A80: phase begin, 36 sites. 114 distinct ids read between them.
- 0x14249D0F0(level, ctx, nameHash): 88 sites, 71 distinct hashes. Records a GPU write of the hash to memory (list slot 71), so it looks like
  a crash breadcrumb. Gated by a level check, so not every site necessarily fires.
- Hash is joaat, lowercase. TemporalAA matched a string in the exe. Others were found by dictionary and kept only where the function fits.
- Colour/depth target stack: push 0x1453FA0A0, pop 0x1453F9FA0, 39 sites each. Bind colour 0x144FC6A50, depth 0x144FC69B0.
- LoadEffect(name) 0x141ADCC20: 195 sites. The handle goes to a global; tracing its readers names the rendering functions.
- Main lighting: 0x1415B4AB0. Post-processing: 0x1417BD7F0. HUD: 0x140FDAAE0. Main scatter/GI cluster: 0x14357xxxx-0x14359xxxx.

## 5. Device
Global 0x148759D00, 11 aliases 0x1475DEFF8..0x1475DF048, set in 0x142478440. 60 functions touch it.
| Job | Function |
|---|---|
| SRV / UAV | 0x140164EE0 / 0x1416475F0 |
| RTV / DSV | 0x140CC2960 / 0x1414A6940 |
| Buffer create (placed) | 0x14006DC20 |
| Texture create (placed) | 0x14193DE10 [L] |
| Allocation size | 0x140343E80, 0x141A0DC40 |
| Allocators and lists | 0x1417F6BA0, 0x141F75D10 |
| Root signature | 0x140FA09F0 |
| Pipelines | 0x142479760, 0x142479F40, 0x14247FD30, 0x142480050 |
| State object | 0x1424801B0 |
| Page pool / mapping | 0x141E6C110, 0x141E86440 |

## 6. Queues, submission, present
### Path from a list to the GPU
1. 0x140056F60 ends a graphics context: releases transient objects, calls 0x140057300, which closes the list.
2. 0x1402A42D0 turns the closed lists into 0x50-byte packets in the main queue's ring. [C]
3. 0x1450BB280(ring, outFence) publishes the ring's new packets. All five queues use it. [C]
4. 0x1401F6330(queue, flag, packets, capacity, first, count, semaphore, ...) adds a work item. **The only entrance to the submission thread.** [C]
5. 0x142481E90, the submission thread, batches and submits. Created by 0x145CABA60, above normal priority. [C]

**The game submits GPU work in two places, both with queue method +0x118 (count, lists, frame token, flags):**
- 0x142481E90: up to 256 lists a batch, flags 3 [C]
- 0x142482660: one list from the table 0x1475E7300, flags 0; called after a new frame token and for packets with +0x28 set [C]

Runtime: these were the only two submitters, and plain ExecuteCommandLists (+0x50) was never called. [C for that run]

### Work item: 0x48 bytes, ring of 96 at 0x1475DF2A8
+0 queue, +8 flag, +0x10 packets, +0x18 capacity, +0x1C first, +0x20 count, +0x28 semaphore to release, +0x30 fence, +0x38 where to write the value, +0x40 fence value.
Order: submit, release the semaphore, Signal(fence, value), write the value.

### Packet: 0x50 bytes, first byte is the type
| Type | Meaning | Fields |
|---|---|---|
| 0 | command list | +8 list, +0x10 argument, +0x18 object called back after submit, +0x28 single-list submit first |
| 1 | callback only | +8 enabled, +0x10 argument, +0x18 object |
| 2 | present | +8 planes (0x18 each), +0x38 plane count, +0x3C frame interval, +0x3E flag, +0x44 release the present semaphore, +0x48 frame id |
| 3 | new frame token | +8 token, or 0 to call WaitFrameEventX; +0x10 frame id |

### Queues (created in 0x142478440)
| Queue | Ring object | Kind |
|---|---|---|
| 0x148759FF8 | 0x1475E0E98 (static) | graphics |
| 0x1475E7038, E7040, E7048, E7050 | pointers at 0x1468929D8, E0, E8, F0 | async compute 1-4, descriptor's third field 1, 2, 3, 0 [meaning open] |

Ring object: +0 queue, +8 index, +0x20 current fence value, +0x28 fence, +0x38 256 packets, +0x5038 published, +0x503C written, +0x5040 semaphore.
Fence handle: low 56 bits value, top 8 bits queue index.

### Who submits
- Graphics: 0x140057300, 0x1402A42D0, 0x1409796D0 (submit, then may wait), 0x141A85220, 0x1424846D0 (end of frame)
- Async: 0x140133150 picks 0x145335CC0 or 0x1450BB250; packers 0x140607530 and 0x1401F6130
- Straight to the thread: 0x140CD7320 present, 0x1424844D0 frame token, 0x142472FF0 null queue = stop the thread
- 0x145EB2A00: submits all five rings and waits for each, a full GPU flush [C]. 0x14127F110 shows up in the xrefs but does not submit.

### Frame and present
- Current frame token 0x1475E0E88. Present clears it, so each frame needs a new type 3 packet before its lists.
- 0x142481E90 also calls PresentX (+0x100), Signal (+0x80), WaitFrameEventX (device +0x280) [C]
- 0x142483F40: end of frame [L]. 0x142484180: reads the GPU timestamp frequency (+0x90), then queues the frame token.
- 0x1424845B0: WaitFrameEventX. 0x14247AB10: SetFrameIntervalX + ScheduleFrameEventX.
- 0x142490080: queue slots 23 and 24 then reschedule, looks like suspend / resume [L]
- 0x14248D810: PresentX(0,0,0) then frees the swap chain: teardown or resize.
- 0x1424826A0 is GetFrameStatisticsX, not present.

## 7. Ray tracing
All acceleration structure work goes through XboxBvhBuilder.dll, object at 0x1475DF0A8.
| Function | Job |
|---|---|
| 0x142490110 graphics, 0x140FE4E50 async | build, batched |
| 0x1424908F0 graphics, 0x140BD96A0 async | copy |
| 0x142490A20 graphics, 0x140EA6C60 async | rehydrate, batched |

The exe contains code to build real ray tracing pipelines:
- 0x1424801B0 creates a state object of type 3 (ray tracing pipeline) through device +0x328, max recursion 1. [C]
- Its subobjects include a global root signature, shader config, pipeline config and hit groups. [C]
- 0x142480100 runs it as a job (body 0x142480180), or directly if no job is available. [C]
- On the program object: +0x118 root signature, +0x138 the state object's properties interface. +0x120 holds the state object here and the normal compute pipeline on other programs. [L]
- The graphics compute flush 0x14248C2A0 does not bind +0x120 when bits 56-57 of program+0x50 equal 2, likely the ray pipeline type. The async flush 0x14248C6B0 has no such exception. [C for the test, L for the meaning]
- The flush's three callers are Dispatch 0x140056A20 and ExecuteIndirect 0x14248CA90, 0x14248CBE0. None launches rays, and no DispatchRays has been identified among the 56 list functions.
- Conclusion: the game most likely traces rays inside ordinary compute shaders, and the ray pipeline code is unused or not yet found in use. WinMac's log fits: the ray passes it names are compute programs (CS_RaytraceShadows_Mixed, CS_TraceShadowRays, CS_ScreenProbes_ActivateRays). [L]

## 8. Async compute context
List sub-object at +0x12300, live list at +0x12348. Note the graphics context uses +0x12348 for viewport data, so offsets do not carry over.
| Function | Job |
|---|---|
| 0x142474A90 | open list |
| 0x14013E340 | Dispatch |
| 0x140094360, 0x14248CD20 | ExecuteIndirect, console type 0x69 |
| 0x14248C6B0 | compute state flush |
| 0x144DA61B0 | barrier batch |
| 0x1407D2150, 0x14248FF40, 0x14248FFD0 | GPU write 64, wait, write 32 |
| 0x140FE4E50, 0x140BD96A0, 0x140EA6C60 | BVH build, copy, rehydrate |

## 9. Context interface
Two 95-slot tables with matching order: graphics 0x1461ED2C0, async 0x1461ECFC0. Full dump in docs/graphics-interface/interface.md.
Read so far: 2-3 upload allocation, 9 toggles transition tracking, 12 bind compute program [L], 13-17 root constants [L], 18-41 buffer,
texture and sampler binding [L], 44 Dispatch, 45 indirect dispatch, 46-70 transitions and copies [L], 91 pass marker, 92-94 BVH build, copy, rehydrate.
Game code also calls the concrete functions directly, so hooking only the table is not enough.

## 10. Texture data
### Written by the CPU
- 0x1404F4210 copies rows into linear memory, each row aligned to 256 bytes, then records CopyTextureRegionX (+0x2A8). The GPU copy does the tiling. [C]
- Small data uses the context's upload memory (0x144D9F3E0); at or above the size in 0x1475DF1CC it makes a temporary buffer instead. [C]
- 0x145121690 maps a resource for the CPU: calls the resource's Map (+0x40) and returns address, row pitch and slice size. 24 call sites. It is not only a layout lookup, as earlier drafts said. [C]
- For one resource kind (flags & 0x1F80 == 0x980) it maps at the subresource's offset from 0x145121980, which caches XGCreateTextureComputer results. Whether any caller writes tiled texels that way is open. [?]

### Streamed from disk
- DirectStorage factory: 0x1478F5E78, created in 0x141D8E4D0, staging buffer 0x2000000 (32 MiB). Used by 0x1428C8BE0, 0x1428C9460, 0x1428C9CD0, 0x1428CB1E0. [C]
- Wrapper object 0x1478F5E80, vtable 0x1462FC550. [C]
- Open file 0x1428C8BE0, open many 0x1428C9CD0, create a queue with its status array 0x1428C9460. [C]
- Streamed mip levels arrive already tiled for the console. WinMac, which runs this build, reads them as tiled bytes and untiles them before giving them to Metal (winmac-gpu mips.rs, "detiled into staging memory"). [C from WinMac, not traced in the exe]
- 0x144ECC940 fills the resource description, tiling mode included, using XGSuggestSwizzleMode; texture creation 0x14193DE10 calls it. The layout field is 0x100 plus the mode, 1 for linear, 0 for automatic (WinMac resource.rs). [C]
- Consequence for our layer: untile streamed mips, once per load, with the same mode the description asks for.

## 11. Open
- The 19 mapped functions not seen recording: 17 graphics, 2 async
- Streamed textures: the job code between the mip request and the DirectStorage queue
- Ray tracing: answered, tracing runs in compute shaders and no separate ray dispatch was called (docs/engine/frame-graph.md)
- Material resolve: how many of the 633 indirect dispatches a frame are empty
- Names for the remaining interface slots. Pass hashes: docs/engine/frame-graph.md lists the shaders behind the ones seen in gameplay
