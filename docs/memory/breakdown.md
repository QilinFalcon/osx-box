# Memory: where it goes and how each part can shrink

Written 31 Dec 2026. Numbers are from our own tally (`GRAPHICS_LAYER` memory tally, `footprint`), build `host-main-memory-25`, Series X, standing on the street 110 s after load: footprint 16,034 MiB, Metal device 15,206 MiB. Series S numbers are from build memory-18 (12.8 GB then, about 12.4 GB now).

Nothing in the "idea" columns is built or measured unless the row says so. Gains marked "?" need one measurement first.

## Measured on 31 Dec (after this file's first version)

- **The right meter is wired memory of the Mac** (`vm_stat`, `local/tools/work/memory/who.sh`), beside the game's start with no game running (about 3.1 GB here). The footprint and the device's count take a buffer by its size, used or not.
- **Buffers over the game's commits in 32 MiB steps** (row 2): wired 15,881 MiB whole against 13,718 in steps in the same flight, 2.16 GB less, same FPS. Taken. The game alone: about 10.6 GB wired as the Series X with the S sizes.
- **Series X with the Series S sizes** (`small_memory = true`): the engine's pager handed out 3.1 to 3.4 GiB of 3,977 MiB, 3,654 at most, and refused nothing in two flights. Taken as a setting.
- **Command allocators** (row 5): letting oversized ones go gains nothing; each grows back to 50 to 60 MiB. The 630 MiB are what our lists of a frame need. Taken since: up to four lists share one command buffer (a block is charged per buffer, not per pass), 610 -> 350 MiB in Series S (flight s34-1).
- **Tile heaps** (row 7): already give empty heaps back. Nothing to do.
- **Render targets** (row 3): already follow the game's own lifetimes (622 made, 581 held). An eviction rule as WinMac's has nothing to do here.
- **Ray structures** (row 6): 512 MiB of the "shared buffers" row is the pool of triangles, one buffer, wired whole; the game reached 143 MiB of it in a short run and up to 360 by earlier notes. Taken since: the pool is one range of addresses whose memory comes in 32 MiB steps as the game reaches them (128 MiB behind 118 reached in Series S, flight s34-1). Bottom levels the game never refits are compacted by the layer: 158 -> 87 MiB standing (flight s35-1).
- **Series S after all of the above** (flights s34-1 and s35-1): wired 12,330 to 12,360 MiB with the game, about 3.2 GB without: the game takes about 9.2 GB. 27.3 to 27.7 FPS, no fault.
- **Outside Metal** (row 10), Series S at 420 s of flight s35-1: footprint 12,441 MiB, of it the device 10,360, so about 2,080 MiB are not Metal's (FEX, wine, the game's CPU-only data). The Mac's wired memory rose by about 9.15 GB with the game, less than the device's count: nothing outside Metal is wired, and that part can be compressed. How it grows over an hour of play is not measured.
- **Series X with the S sizes** (`small_memory = true`) on the committed tree, flight xsm37-1: wired 12,765 MiB with the game, 3,424 without: about 9.3 GB for the game (10.6 before the lists shared buffers and the ray pool came in steps). 26.78 FPS, no fault. This is the mode for a 16 GB Mac: the Series S console mode faults in flight (14 of 42 runs), this one did not in 9.
- **Not done:** a run on a real 16 GB Mac.

## The limit on a 16 GB Mac

- macOS recommends at most about 11.8 GiB of GPU memory on a 16 GB Mac (`recommendedMaxWorkingSetSize`, figure from WinMac's notes).
- GPU memory is wired: macOS cannot compress or swap it. Everything else (FEX, wine, the game's CPU-only data) can be compressed.
- So the number to get down is the Metal device total, not only the footprint.
- Series S today: device about 10.4 GiB. Under the limit, with little room.
- Series X today: device about 15.2 GiB. 3.4 GiB over.

## Breakdown

| # | Part | Series X (MiB) | Series S (about) | Who owns it |
|---|------|---------------:|-----------------:|-------------|
| 1 | Game's page pool (textures, models: "sections") | 7,131 | 4,700 | engine decides the size, Metal wires it whole |
| 2 | Game's own commits, wrapped as Metal buffers | 4,682 | 3,100 | engine (its CPU and GPU data) |
| 3 | Render targets (799) plus heaps of targets that take turns (384) | 1,183 | 1,000 | our layer |
| 4 | Shared buffers (160 alive, 76,664 made) | 685 | 400 | our layer |
| 5 | Command allocators (13, largest 78) | 669 | 600 | Metal, sized by how we use it |
| 6 | Ray structures (1,652 alive) | 327 | 200 | our layer, from the engine's geometry |
| 7 | Tile heaps for streamed textures (5 heaps of 64) | 320 | 300 | our layer |
| 8 | Generated frames (81) and screen (94) | 175 | 200 | our layer |
| 9 | Staging, upload blocks, scratch | 43 | small | our layer |
| 10 | Outside Metal: FEX, wine, malloc, page tables | about 830 | about 800 | host |

Rows 1 and 2 are the game itself: 11.8 GiB of 15.2 in Series X. A Series X console gives the game about 13.5 GB, so the game is not wasting; it is using what the console has.

## Per part: what the books say and what it means for us

### 1. Page pool (7,131 / 4,700 MiB)

- Finding: a Metal heap or no-copy buffer is wired whole the first time the GPU touches any of it. A public report measured the same: one no-copy buffer over 8 GiB wired 8 to 10 GiB for 2 GiB touched; the same data in 2 MiB buffers wired under 0.8 GiB.
- Practice (Unreal's streaming pool): a streaming pool is a cache. Mips nobody needs stay in it until the room is wanted, so "pool full" does not mean "pool needed".
- Idea A, pool in steps: replace the engine's pager entry points (`0x141E6C110` and the map alloc/free) with our allocator over an arena cut in 32 MiB steps; only steps in use are wired, empty ones go back. WinMac does this. Gain = pool size minus what the engine holds live: ?. Measure first with the engine's counters (`0x1498D26D8` used, `0x1475DDB98` peak).
- Read in the engine (31 Dec): the pager's init `0x141E6C110` takes the whole pool at once (`XMemAllocatePhysicalPages`, pool size / 64 KiB pages) and keeps free pages in a packed list. The map allocator `0x14014C640` refuses a request when `used (0x1498D26D8) + estimate > budget (0x149C3E060)` and sets the starved flag `0x1498D26D0`. So the counters are real and the budget is the engine's own brake.
- Against idea A, from numbers we already have: our `pool_use` meter saw 3,939 of 3,977 MiB (S) and 6,146 of 6,236 (X) mapped at the same moment. The engine fills its pool. WinMac's own notes say its elastic pool gave back 77 MiB in 42 minutes. Expected gain of A: under 100 MiB. Not worth 2,600 lines unless the used counter says otherwise.
- So the lever for this row is the budget (idea B), not the allocator.
- Idea B, smaller budget: already written (`HOST_BUDGETS=s`): X pool 6,236 to 3,977. Measured 12.6 to 12.9 GB footprint. The engine evicts cached mips by its own rules. Open: prove the picture is the same on a long drive (frame book compare), since a too-small pool shows as late textures.
- Idea C, lowest fit: hand out the lowest free address (buddy allocator) so live data packs into few steps and the rest can go back. Part of A.
- Risk: A is large (WinMac's is about 2,600 lines) and a wrong hand-out corrupts memory silently. Needs checks on every release.

### 2. Game's commits (4,682 / 3,100 MiB)

- These pages are written by the game, so they count in the footprint whatever we do (measured: 32 MiB steps saved 745 MiB resident, footprint unchanged, reverted).
- What we can change: wrapping them for the GPU wires them, and wired pages cannot be compressed. Practice: wrap only what the GPU binds, in small buffers, and late.
- Idea: count which commit buffers a draw or dispatch ever binds. Leave the rest unwrapped so macOS can compress them under pressure. Gain in footprint: none. Gain in wired memory on a 16 GB Mac: ?, possibly over 1 GiB.
- Risk: low; a buffer wrapped late costs one creation on first use (must not land in a frame's hot path).

### 3. Render targets (1,183 / 1,000 MiB)

- Practice (Frostbite frame graph, Unreal RDG): targets whose lifetimes do not overlap in a frame share memory. Done: our targets take turns by the engine's stage spans.
- Practice (Apple): `memoryless` for attachments that are never stored or sampled later (depth or multisample buffers used inside one pass only). Idea: list targets with store "don't care" that no later pass reads. Gain: ?, likely 50 to 200.
- Practice (WinMac): release a target the engine gave up once nothing has looked at it for 300 frames. We made 593 and hold 581, so almost nothing is ever released. Idea: same rule. Gain: grows with play time (cutscenes, resets); stops slow growth rather than cutting the standing number.
- Risk: memoryless only where proven unread, else black targets.

### 4. Shared buffers (685 / 400 MiB)

- 76,664 made for 160 alive: heavy churn, so the standing 685 is probably pool slack.
- Practice: size classes, a ring per frame sized to the worst frame seen, trim what stood idle for some seconds.
- Idea: tally by size and age first, then trim. Gain: ?, a few hundred at best.
- Risk: none for the picture; a trim that is too eager costs allocations per frame, so trim only on idle.

### 5. Command allocators (669 / 600 MiB)

- Apple: an allocator's memory grows while encoding and is kept for reuse after `reset`; it never shrinks by itself.
- So one heavy frame (loading) sets the size for the whole session. 13 allocators at up to 78 MiB each.
- Our code (read, `metal4_queue.m:165`): allocators are shared; a full one is reset once the GPU has finished its lists, and a new one is made whenever none has room. None is ever released, so the count and sizes only go up.
- Idea: fewer allocators (two per encoding thread), and replace an allocator that has stood far above its recent need for some seconds. Gain: 300 to 450.
- Risk: none for the picture. Allocator swap must happen only after its command buffers have completed.

### 6. Ray structures (327 / 200 MiB)

- Apple: `writeCompactedSize` then copy into a structure of that size. On other APIs compaction is commonly reported to save a third to a half for static geometry (not an Apple figure).
- Also: refit instead of rebuild for moving things (no second copy during the build), and a usage flag that prefers small size.
- Our code (read, `rays/copies.rs`): we compact only where the game itself asks for a compacting copy. Structures the game never compacts stay at build size. How many of the 1,652 that is: not counted yet (the `compactions` counter exists).
- Idea: compact static structures some frames after they are built, also where the game did not ask. Gain: 80 to 150 if most are uncompacted, near nothing if the game already compacts its static ones.
- Risk: the copy costs GPU time once per structure; spread it over frames.

### 7. Tile heaps (320 / 300 MiB)

- 5 heaps of 64 MiB; a heap is wired whole on first use, so a nearly empty heap costs 64.
- Apple: sparse heaps in multiples of the tile size; one heap is fine, but then nothing can ever go back.
- Idea: 16 MiB heaps, fill the lowest first, release empty ones. Gain: up to 150.
- Risk: none for the picture. More heaps means more residency entries; small.

### 8. Generated frames and screen (175 MiB)

- Needed while frame generation is on. Idea: free the interpolator's history when it is switched off with F10. Gain: 81 in that mode only.

### 9. Staging, upload, scratch (43 MiB)

- Already small. Leave.

### 10. Outside Metal (about 830 MiB)

- FEX's developers say its lookup tables alone can reach about 1 GB in heavy games and grow with play time.
- This memory is not wired, so macOS can compress it. Lowest priority.
- Idea: measure FEX's share after an hour of play before touching anything.

## Across all parts

- Governor (WinMac has one, we do not): watch the device total against the recommended limit; past it, release empty heaps, idle allocators and idle buffers. Never touches quality.
- Purgeable state (Apple): mark idle caches volatile so macOS may take them; make them non-volatile before use and rebuild if emptied. Fits caches only, not per-frame resources.
- Residency sets (Apple): ask for residency for what a frame needs; WinMac had to ask again every 250 ms or macOS dropped 3 GiB for seconds (black picture). Any scheme that gives memory back must keep that in mind.

## What WinMac upstream really does on 16 GB (cloned 31 Dec, `local/winmac-upstream`, reference only)

- Their own figure: 11.2 GiB on the device on a 16 GB M5 Air in Series S, of which 3.1 GiB is game memory no pass can free, "so the use stays past the target". Target 11.10 of 11.84 GiB. Ours in Series S: about 10.4 GiB. We are below them already; there is no hidden trick that gets them to 10 GB.
- Their measured rule (`docs/metal/RESIDENCY_16GB.md`, M4 16 GB): no-copy buffers over game memory are wired on first GPU use (+7.0 GB for 6.99 GB), but the kernel can unwire them under pressure and wire them again on the next use (100 to 140 ms for 7 GB, a hitch). Placement heaps stay wired for good. A residency set stops the unwiring (no hitch) and keeps the memory wired.
- Lesson for us: our pool sits in placement heaps, the kind that can never be given back. On a 16 GB Mac the choice is per part: in a residency set (no hitch, always wired) or left to the kernel (can shrink under pressure, may hitch).
- Their governor: once a frame, device use against 15/16 of the recommended limit; past it, textures nobody shows go after 30 frames, empty heaps go back at once, idle staging pools are trimmed to a floor, and a settings change that would rebuild the frame is refused with under 1.5 GiB of room.
- Their pager arena and "mips on card" exist because their path had a second copy of streamed textures. Ours has one copy (the GPU reads the game's pages), so those two do not carry over.

## What adds up

| Step | Series X device (MiB) | Notes |
|------|----------------------:|-------|
| Today | 15,200 | |
| Allocators, tile heaps, ray compaction, buffer trim (rows 4 to 7) | about 14,400 | safe, no picture risk, each small and independent |
| Pool with Series S budget (idea 1B, written) | about 12,100 | needs the long-drive picture proof |
| Pool in steps (idea 1A) | under 100 lower | the engine keeps its pool full; likely not worth building |

- Series X with its full pool cannot reach 11.8 GiB: the game's two rows alone are 11.8.
- The realistic 16 GB mode: Series X picture and code, Series S memory sizes, plus the small rows. On paper about 11.5 to 12 GiB device.
- Series S mode: about 10.4 today, about 9.6 after the small rows.

## Order I would do it in

1. Fault hunt first (a stable base), as in the plan.
2. One measuring run: engine pool counters, buffer ages, allocator sizes over time, which commits the GPU binds.
3. Rows 5, 7, 6, 4 (small, safe, about 800 together).
4. Proof run for idea 1B (picture compare on a long drive).
5. Idea 1A only if step 2 shows more than 500 MiB of room.
6. Governor.

## Sources

- Apple: `MTL4CommandAllocator.reset()`, "Understanding the Metal 4 core API", WWDC25 session 254
- Apple: `MTLResidencySet`, "Simplifying GPU resource management with residency sets"
- Apple: `MTLPurgeableState`, `MTLHeap.setPurgeableState`
- Apple: `MTLStorageMode.memoryless`, WWDC19 session 606 (memory footprint)
- Apple: `MTLHeapType.placement` / `.automatic`, "Memory heaps"
- Apple: "Creating sparse heaps and sparse textures", "Managing sparse texture memory", `MTL4CommandQueue.updateMappings`
- Apple: acceleration structure `writeCompactedSize`, `refit`; WWDC23 session 10128
- Apple: `recommendedMaxWorkingSetSize`
- github.com/antirez/ds4 issue 638 (no-copy buffers wired whole on first GPU use)
- Frostbite "FrameGraph" (GDC 2017); Unreal "Render Dependency Graph"; Unreal "Texture Streaming Overview"
- Eclectic Light: "Getting more from Activity Monitor: Memory" (wired GPU memory is not compressed)
- FEX release notes 2511, 2609, 2610 (lookup table and cache sizes)
- WinMac upstream, `tools/macos/play-main-mac.sh`, `crates/winmac-gpu/src/pager.rs`, `docs/metal/RESIDENCY_16GB.md` (reference only)
