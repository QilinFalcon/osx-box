# Texture loading

Draft of 24 Dec 2026, written outside git (see the note at the end). Part 1 is the design report as accepted; part 2 narrows it to the scope set afterwards and closes what part 1 left open. Marks: [image] read in the one game build that exists, [WinMac] a fact from WinMac source as it stands, [run] compared in the running game, [header] macOS 27.3 SDK Metal headers. Nothing here was measured or run by the author.

# Part 1: the report as accepted

Streamed textures without a wait of ours: reading only, nothing written. WinMac's reader today is unchanged from the one you measured.

Sources: RENDER-PIPELINE sections 19, 21 and 24; the game's import table; WinMac's `winmac-hle/src/modules/dstorage.rs`, `winmac-gpu/src/metal/texture.rs` and `metal/queue.rs` as they stand today; the Metal headers of the macOS 27.3 SDK. No measurement is mine.

## 1. The chain

| # | Step | Whose | Thread | Waits for |
|---|---|---|---|---|
| 1 | Detail scan decides a level is wanted; needs merged per asset | game | frame update and its jobs | nothing; it does not look ahead by speed (read in section 24: the streaming velocity has no reader in streaming) |
| 2 | Batch of new levels put in the game's list, reads enqueued, a status entry enqueued behind them | game | streaming side; which thread is not read | memory for the level being free |
| 3 | `DStorageGetFactory` (XCRDAPI.dll): queues, requests, status arrays | platform; today WinMac's answer | caller | — |
| 4 | A request waits for a worker | **WinMac** | one pool for all 17 queues, 2 workers + 2 low-priority helpers up to 12 cores | every request ahead of it, models and textures alike; at most 32 MiB of packed source in flight |
| 5 | Read the file piece | disk | worker | — |
| 6 | Inflate zlib (89% of the data) or unpack BCPack | platform's job; WinMac's code | worker | — |
| 7 | Write the destination: an address or physical pages of the game, still in console tiled order | platform | worker | — |
| 8 | Status entry set once every request before it on its queue has finished | platform's rule | worker | the slowest earlier request of that queue |
| 9 | Game polls the status, shows finished batches **in request order**, after the batch's frame number has passed | game | its own | the first unfinished batch holds all later ones |
| 10 | Game swaps the level in and moves the view's first level | game | its own | — |
| 11 | Host notices the memory changed (write watch, else checksum) | **WinMac** | fault handler and frame scan | — |
| 12 | Untile into staging, blit into the Metal texture: once a frame, before the frame's first submission (`upload_viewed`, `metal/queue.rs:842`), on up to 8 helper threads | **WinMac** | the submitting path | the next frame start; then the frame waits for it |
| 13 | First draw that samples the level | game | recording | step 12 of that frame |

## 2. What is whose delay

- **The host's, and it can go:**
  - **Step 4, the line in front of the reads.** Measured on an M1 Max, 23 Dec, straight flight at 50 m/s, three pairs: texture p50 73–102 ms with 2+2 workers against 13–17 ms with 8, while a read itself runs about 1 ms. `dstorage_worker_split` is the same code today.
  - **Step 11.** Watching pages and hashing exists only because the host does not know the write happened; the platform call that wrote the bytes knows.
  - **Step 12 on the frame's path.** Bytes that arrived early in a frame are uploaded at the start of the next one, and the frame pays for it (15 ms "upload" a frame in run fly-a).
- **The disk and the unpacking, which stay:** about 1 ms per texture read at full speed; inflate 288 MB/s per thread and untile 11,082 MB/s (native ARM tool, M1 Max, game running beside it). The untile itself is small.
- **The platform's rule, which stays:** a status entry completes in queue order.
- **The game's own, which stays:**
  - when it asks (no look-ahead);
  - that it shows in request order;
  - that it waits for a frame number;
  - that all its queues have one priority, so it marks nothing as urgent.

  Releasing batches out of order would change game logic; I do not propose it.
- **Not measured anywhere:** the M6, real driving, and how long steps 9–13 take after the read is finished.

## 3. Design from first principles

**Border:** the one import `DStorageGetFactory` and the interfaces behind it (file, queue, status array), plus `xmem.dll` for physical pages. No address of the game is needed for loading itself.

**The way of the bytes, fewest copies:**
1. A reader takes the request at once and reads the packed piece into its own scratch.
2. It unpacks into the destination the game named. The call promises those bytes, and whether the game ever reads a texture's bytes afterwards is not read.
3. If the destination is a texture's memory, the same reader untiles from there into rows in a Metal buffer of shared storage.
4. One blit, in a command buffer of the loader's own, puts the rows into the private texture, committed before the status entry is set.

That is one CPU pass more than the platform itself needs, and one GPU copy. Nothing is watched, nothing waits for a frame.

**The alternatives, against facts:**

| Choice | Fact | Verdict |
|---|---|---|
| Untile in a compute pass of ours | CPU untile is 11 GB/s on one thread; the measured need was 9.4 MiB/s walking and about 84 MB/s in the flight. Block formats cannot be written by a shader, so compute would still write a buffer and blit | no gain; not worth a test |
| Metal's file loading (`MTLIOCommandQueue`, `loadTexture`, `loadBuffer`, `loadBytes`) | Reads raw bytes or files written by Metal's own compression (zlib, LZ4, LZFSE, LZMA, LZBitmap in its chunk format) as plain rows. No BCPack, no console tiling. There is no Metal 4 form of it; it is a device interface with shared events | **cannot read the game's packs. It removes steps 5–7 and the untile only with packs converted ahead of time.** That is the fact for the user |
| No staging on unified memory | A buffer over existing memory exists (`newBufferWithBytesNoCopy`), so staging can be the reader's own pages. Whether a block-compressed texture can live in shared storage and be written in place without a copy I did not verify in the headers | measure |
| Skip the write into the game's memory for textures | Saves one pass of the bytes. Needs the proof that the game never reads them | read the game first |

**To measure before choosing**, outside the game, by extending the existing `local/code-analysis/untile` tool on disk data, CPU plus one bounded GPU step:
- inflate speed per thread and by thread count on the M6, for the present zlib code and for Apple's Compression library;
- BCPack speed;
- staging buffer plus blit against `replaceRegion` on a shared texture, per level size;
- the whole way for the textures of one recorded flight, as middle, worst of ten and worst.

## 4. Off the frame's thread, urgency, readers, bursts

- **Thread:** steps 4–8 and the upload run on readers and one loader command buffer. The frame's thread only meets a texture that is already on the GPU. The blit is ordered on the queue before any list that names the view.
- **Urgent first:** the game gives no urgency through the platform. Since it shows in request order, oldest first is the right order, and it is the platform's order. The game's own priority bits on asset handles (section 19) could matter; whether they order its requests is not read.
- **How many readers:** enough that no request waits. 8 removed most of the line on a 10-core M1 Max; the right count on an M6 is a measurement. Ours should set quality-of-service below render and sound and let the system place them, not copy a split by core count.
- **Bursts:** sound was not hurt by 8 workers in three pairs (mixer mean 187.1–187.3 of 187.5 Hz). Models share the queues with textures; per-queue round robin as the platform does it keeps one from starving the other. The cap on packed bytes in flight is the platform's staging size and stays.

## 5. Meeting point with C's textures

- **Who makes the texture:** C's layer does, from the sga object — at `texture_create` where it has an object at once, at the first view for address-only textures. The loader makes none.
- **The link:** the loader knows a destination address and a size; the texture knows its memory address and layout (class, level offsets, tiled mode from the description function). One question between the two: "whose memory is this address, which level". If the texture does not exist yet when the bytes arrive, the loader keeps the untiled rows by address and hands them over when it is made.
- **When it may be used:** when the loader's blit is committed. The game cannot use the level earlier, because it sees the status only after that.
- **What C needs from me:** the two tiled modes and level order (section 21, proven on disk for 3,838 textures). **What I need from C:** the texture for an address, and the moment a texture is given back, so that staged rows die with it.

## Unproven or not read
- Which thread the game enqueues and polls on.
- Whether the game reads a texture's destination bytes on the CPU.
- Whether the texture object exists before its first read.
- The time from finished read to first draw (steps 9–13) was never measured, so the share of step 12 in what the user sees is unknown.
- Every number is from an M1 Max under the x86 translation of that day; none from the M6 or the ARM64 build.
- I did not read `~/macbox-local/pipeline`, nor the bodies of WinMac's `mips.rs`, `pager.rs` and `streamed.rs` beyond their heads.

# Part 2: narrowed scope and the open points

Scope since part 1: only the reads whose destination is a texture are to be ours. Controls, saves, sound, the loader and the other system calls stay on WinMac, so its DirectStorage answer stays and part 1 section 3 ("the platform's import as the border") is not built as written.

## 2.1 What the game does around a read

| Fact | Proof |
|---|---|
| One function is the whole mip tick: 0x144FD22D0. It calls the residency update 0x140122CE0 (site 0x144FD23E8), the show-in-order walk 0x140121F20 (0x144FD240A), the release test 0x144FD2620 (0x144FD24E3) and the release of levels 0x140121C70 (0x144FD254A). Swap-in 0x1443C4BF0 and the slot's free 0x14516B5D0 are called only from the walk (0x140122091, 0x140122074). | [image] direct call sites |
| The tick is entered two ways: through 0x14011FD60 with argument 0 (from 0x144FD1B20, which SGA-PASSES lists under marker 187, and from 0x142240CF9, 0x142246A53, 0x142257CDE, 0x142258A95), and with argument 1 from 0x14227B6C0 (next to the streaming system's update 0x14227B700) and 0x1401B2B30. | [image] |
| Reads are issued inside the tick: the game's read function 0x1401941B0 (file, file offset, destination, destination offset, size) is called from the residency update (0x140122F1B) and from the level commit 0x1443C4850 (0x1443C4B41, 0x1443C4BD8), which only the residency update calls. | [image] |
| The same read function has four other callers (0x1403141F1, 0x1411A8B1E, 0x1428CDD93, 0x1450497F6). It fetches one reader object (0x144F8ECA0) and calls its method at +0x228, and counts requests against a limit (0x149C3DF00 against 0x149C3DF08), flushing when over. So mip reads and other reads go through one reader and its batches. | [image] |
| Poll: the walk compares a batch's sequence (+0x58, stamped from 0x1401940C0 at the end of the residency update) with the completed one (0x1400065C0). Enqueue and poll are therefore both the tick. | [image] |
| The game's mip functions run under one lock of the game's. | [WinMac] apps/winmac/src/mips.rs header; the tick's first call (0x140004B40) fits, not traced |
| A texture's levels live in one of two shapes. Whole: level counts up to the class's whole count are read as one set into a fresh range from the stream pool; every change of such a set is a new range, the old one given back after swap-in once no read still pins it. In place: one address range reserved from the first in-place residency to the release; pages are mapped under new levels and unmapped under dropped ones, per slice. | [WinMac] apps/winmac/src/mips.rs (its transcription of the residency update, commit, drop, swap-in), crates/winmac-gpu/src/pager.rs header |
| The pager hands out 64 KiB blocks (power of two, buddy) for chunks over 61,441 bytes and 4 KiB slots in shared 64 KiB pages below; a block released while a read still writes it is not handed out again until the read is done. No function that moves a live texture's bytes (defragmentation) is among those WinMac replaces or names. | [WinMac] pager.rs header |
| First residency: the texture object is made in the residency update before the commit issues its reads. Later changes: the slot's texture exists; for a whole set its memory field (+0x18) is pointed at the new range only at swap-in, and the view is rewritten then (0x144ECC510). | [WinMac] mips.rs, order of its residency update |
| CPU readers: one mip texture, found by a name hash, is read once through a readback item (a copy on the card, read three frames later; 0x140123730, called from 0x144FD1B88). Loaded textures (a resource's, constructor 0x140325090) have more: eight CPU sampler fills, two wind readbacks (0x1456E1990, 0x1409782F0), the colour ramp sampler, and one reader of a texture's memory itself (0x14404D770). | [WinMac] crates/winmac-game/src/mips.rs, apps/winmac/src/mips.rs; only 0x140123730 and its caller checked in the image |

Answers. (a) A streamed mip texture's memory is not read by the game's CPU, save one texture once and that through the card; so with a reader of ours the write into the game's memory could be left out for mips, not for loaded textures. Consistent with WinMac's source only: its mode that puts handles in the memory field is off in every run we have (WINMAC_MIPS_ON_CARD unset in run/*.sh). (b) Yes, the object and its description exist before the first read; but for a whole set that replaces another, the new range is tied to the texture only at swap-in, so at the read nothing below the game's streaming code says which texture a destination range belongs to. (c) Enqueue and poll are the tick's thread; which thread that is, is not settled by reading (two entry paths); one thread-id count at the tick settles it. (d) No move of live bytes seen. Reuse, yes: whole sets get a fresh range at every change and the old range returns to the pool; in place, pages come and go under a fixed range. The calls are the pager's map and unmap and the stream pool's release; the layer hears of it at swap-in (memory field and view rewritten) and at the texture's release.

## 2.2 The smallest border

The rule to keep: a status entry is written once every request enqueued before it on its queue has finished [WinMac dstorage.rs header]. The game made 17 queues, all named fiDeviceDirectStorage, capacity 4159, priority 2 [run, bench-logs/async1.log]. Whether texture reads share a queue, or even one status entry, with other reads is not counted; the game's single reader object (2.1) makes sharing likely.

Three borders, smallest first.

A. No reader of ours. WinMac reads, unpacks and writes the game's memory as today. The layer, owning the texture (C's work), untiles and uploads when the game rewrites the view at swap-in: the bytes are complete then by the game's own rule, the description is known, and no page watching or checksum is needed. WinMac's side: its existing switch for the number of workers. Order of status entries untouched. Cost: the untile and upload run on the tick's thread at swap-in; a 4 MiB level at the measured 11 GB/s untile is under a millisecond, a burst of many is not bounded.

B. Claimed requests. In WinMac's enqueue a request whose source is a texture pack stays in its queue's order but is run by us: WinMac's workers skip it, we call WinMac's own completion for it. One completion record per queue with two executors keeps the rule true by construction. WinMac's side: two calls across the border (offer a request with a token; finished(token, result)) and the skip, tens of lines, and it needs ABI words. This is the only clean split of a shared queue.

C. Wrapping the import ourselves (factory, queue and status objects of ours in front of WinMac's). The order then needs a private status entry on WinMac's side and a waiter of ours for each of the game's entries: a second copy of the queue's surface and a hop on every completion. Not clean; not proposed.

What each brings (M1 Max, 23 Dec, flight at 50 m/s, under x86 translation; nothing on the M6): 8 workers took a texture's request-to-finished from 73-102 ms to 13-17 ms at the middle; that is all of the measured queue wait and is in A and B alike. B adds: the upload leaves the tick's thread, and unpack goes straight to untiled staging (one copy less). A is a day's work on top of C's textures; B is a WinMac patch plus a reader.

Proposal: A first, with the count of 2.4; B only if that count or the tick's thread shows the upload at swap-in is felt.

## 2.3 The draw after the upload, without a wait

Commands on one Metal 4 queue run in the order committed. A blit committed before the view is written comes before every list committed afterwards. That is not enough alone: a list committed earlier and still waiting on the GPU reads the view table when it runs, and would find the new view before the blit that follows it in the queue. Two ways to be certain:
1. Write the bytes from the CPU into a texture with shared storage before the view is written. Nothing is ordered on the GPU; the bytes are there before any list can name the texture. [header] MTLStorageModeShared: "CPU and device will nominally both use the same underlying memory when accessing the contents of the texture resource. However, coherency is only guaranteed at command buffer boundaries". replaceRegion: "Copy a block of pixel data from the caller's pointer into a texture slice": a copy, not a write in place.
2. Keep the blit and let the view's table entry change in the same queue order (a copy on the GPU after the blit), never by a CPU write that older lists can see.
In place: the headers give a texture no pointer to its memory; the one way is a texture made from a buffer ("Create a 2D texture or texture buffer that shares storage with this buffer", MTLBuffer.h). The headers neither allow nor forbid a block-compressed format there or with shared storage; the measurement tool must try both and report what the device answers.

## 2.4 The count nobody has

From a finished read to the level being usable. The layer sees the view rewritten at swap-in, not which draw samples it (the tables are indexed by the shader), so the honest end point is "view written", the first moment a draw may sample. The start is WinMac's: the recorder's dswait already stamps each finished texture-pack request; it would keep (destination range, time) in a small ring, about 15 lines there. The layer looks the view's address up in the ring and adds the difference to a histogram printed with its other counts: about 30 lines in a check module of its own. Both are deleted with the check; nothing else refers to them.

## 2.5 The measurement outside the game

Not built (see below). work/untile is ours but not clean: one unformatted file, a path dependency on the old Mac's WinMac checkout, a list with the old Mac's paths, and no BCPack. A new small tool is right. With scope A it measures: inflate by thread count (today's code and Apple's Compression), BCPack, untile, then staging with blit against replaceRegion into a shared texture against a buffer-made texture, and the textures of one flight end to end.

## Unproven

The tick's thread. Whether texture and other reads share a queue or a status entry (count per queue by source file). Every CPU-reader fact beyond 0x140123730. Whether the device takes block-compressed formats shared or from a buffer. All timings are from another Mac under translation.

Note: the harness pins the author's writes to another agent's worktree, so this file lies in the scratchpad and the branch seams-texture-loading (made at 659a77f4, worktree .claude/worktrees/seams-texture-loading) is empty.

# Part 3: numbers from the M6 (coordinator, 24 Dec 2026)

From the recorder's own lines ("read waits") in the logs of seams115, 116, 118, 119, 120, 122, 123, 124: M6, ARM64 build, 12 cores, WinMac's own split (the log says 4 workers and 2 helpers, not 2 + 2 as on the M1), flight along a road at 18 m/s, all checks of the layer on (4 to 13 frames a second), last 90 s of each run. Middle and worst of ten are means over seconds, weighted by reads.

| | reads in 90 s | unpacked | a read runs | from request to finished: middle | worst of ten | worst |
|---|---|---|---|---|---|---|
| textures | 52,000 to 83,000 | 3.2 to 5.7 GB | 0.5 to 0.75 ms | 5 to 22 ms | 25 to 64 ms | 159 to 340 ms |
| others | 40,000 to 58,000 | 3.8 to 5.5 GB | 0.35 to 0.5 ms | 3 to 11 ms | 11 to 40 ms | 67 to 235 ms |

So the 73 to 102 ms of part 1 (M1 Max, translated, 50 m/s) do not hold here. The line is still nearly all of the time, but it is shorter; the share of the steps after the read (shown in order, uploaded, drawn) is not measured and may now be the larger one. Speed and frame rate differ from the M1 runs, so the two cannot be compared as machines.

**Eight workers on the M6** (seams126, `WINMAC_DSTORAGE_WORKERS=8`, the log says workers=8 burst=0; same road, speed and switches as seams124 with WinMac's own 4 + 2, so 8 hands against 6): textures middle 14.5 ms (14.5 before), worst of ten 36.1 (35.7), worst 252 (212), a read runs 0.73 ms (0.68); others 3.3 (3.7), 17.0 (16.5). No gain. One pair only, and runs with 4 + 2 spread from 5 to 22 ms in the middle, so a small gain is not excluded; a gain as large as on the M1 (4 hands against 8) was not to be expected from 6 against 8. So "more workers" is not the way on this Mac, and what holds a request back here is not the number of workers alone (up to 1,276 requests come at once).

# Part 4: the small test on the M6 (tool by B, run 24 Dec 2026 with no game running)

Level 0 only, made-up bytes for (c), (d), (e); real packs for (a), (b). One run; load average 9.6 at its end, so the machine was not at rest.
- **Upload.** Shared texture written by the CPU: 0.007 to 0.27 ms. Staging and blit into a private one: 0.01 to 0.19 ms on the CPU, 0.004 to 0.22 ms on the GPU, 0.16 to 0.67 ms with commit and wait. All for 256 to 2048 texels in BC1, 3, 5, 7.
- **A block-compressed texture made from a buffer:** the device makes none (BC1 256: nil).
- **Sampling:** the first measurement (shared 1.6 to 1.8 times private at 2048) was wrong: the kinds ran one after the other while the GPU's clock was still rising. See part 6.
- **Untile:** 40 to 83 GB/s on one thread with made-up bytes: no cost that matters.
- **Inflate:** zlib-rs 872 MB/s on one thread, 5.7 GB/s on 8, 7.0 on 12; Apple's Compression 18 to 21 % slower. No reason to change.
- **BCPack:** 80 (BC7) to 184 (BC1) MB/s on one thread: the slowest step of a read by far.

**Decided then:** private texture, staging and blit, the view's entry changed in the same queue order. The reason given (shared is slower to read) does not hold; the reason that does is in part 6.

# Part 5: answers by reading (agent B, 24 Dec 2026; nothing compared in a run)

- **Why a read waits on the M6.** The hands are mostly idle: the run time of all texture reads sums to 0.2 to 1.0 s for each second on 6 to 8 hands [log]. The waits fit bursts: several hundred requests in one tick of the game, each waiting its place in the line. When requests arrive is not logged, so this is not proved; no sign of an order, a lock or the 32 MiB limit.
- **After a finished read** the game needs its next tick (0x144FD22D0) to show it: up to a frame, half of one on average. The walk (0x140121F20) stops at the first unfinished batch, so one slow batch holds all later ones. At the frame times of these runs that is about as long as the read or longer. This is the game's rule.
- **Order at swap-in.** The game's write of the view goes through sga, which is ours; the GPU reads only our table. If blit and change of the entry are committed inside the call that writes the view, lists committed before read the old levels, which the game keeps at least two more frames, and all later ones the new. The entry changes by a copy on the GPU in the same buffer after the blit, never by the CPU.
- **Loaded textures in the caller's memory:** their bytes are complete at texture_create; the CPU reads some of them later, so that memory stays.
- **The game's wait before it gives memory back** counts frames begun, not work the GPU has finished. A texture of ours ends when the game's record has left its list and our last buffer that named it has completed.
- **Writers through the map function 0x145121690:** open. 24 call sites in 17 functions; one read, it writes rows that a GPU copy tiles.
- **BCPack:** 11 % of the data in the packs; its share while driving is not counted.
- **The reader's own numbers (seams129, a line every 5 s while driving at 18 m/s):** 50 to 275 MB/s unpacked, 480 to 3,300 requests a second, 0.3 to 1.7 of the 6 hands busy, of it reading 0.1 to 0.5 and inflate 0.2 to 1.0; waits for staging memory 0, for the table's lock 0.00, for the GPU 0. BCPack 2 to 17 % of the megabytes and up to a quarter of the hands' time. So nothing holds the readers back; the waits are bursts of the game's own requests.

# Part 6: one texture for life (tool `reads`, M6, 24 Dec 2026, no game running)

BC1, 3, 5, 7 at 2048 with the level chain; the kinds in turn in one process, 24 rounds, 4 thrown away, median of 20.
- **Reads of level 0, 16 a texel:** private 0.41 to 0.42 ms; shared 1.00 of private; placement sparse with its pages scattered over a heap three times as large 1.00 to 1.01. Same picture as private.
- **Minified with 8 times anisotropy, above and inside the tail:** 6.855 ms for every kind and format alike. That it is the same for BC1 and BC7 says the sampler is the limit there and not the memory: this part shows no loss, but would not show one that comes from memory.
- **The other kind of sparse heap (not placement):** its picture differed from private, so its times do not count. Why is not looked into; we do not use it.
- **Limit of the test:** one texture of 3 to 6 MB may fit the chip's caches. Many textures at once are not measured.
- Mapping a level costs at most 0.024 ms on the CPU. Whole tiles of 64 KiB and one tail of 64 KiB: 2048 costs 0.8 % more than its bytes, 1024 3 %, 512 12.5 %, 256 50 %; a texture of 128 or less takes 64 KiB whatever it holds (computed from the tile sizes).

**Decided:** a streamed texture of 512 and more is one placement sparse texture for its whole life; levels come and go by mapping pages from a pool of ours, filled by a blit in the same queue order. Small ones (up to 256) are plain private textures. Nothing is made again because its level changed. Open: how many textures stand at their tail alone at one time, which decides what the pool wastes.

# Part 7: the streamed textures programs read, as textures of the layer (C, 26 Dec 2026; one page, no code)

Marks as above. [image] here is read by me in the one build, [WinMac] in `~/Downloads/winmac-recorder` as it stands, [log] the host's log of run seams133 (M6, all checks of the layer on, 7.8 frames a second, windows of 600 frames). Nothing was run by me.

**The answer first: this needs more than one change in the host that is thrown away, so it should wait for the argument tables, and one decision has to be taken before it.** The reason is 7.2.

## 7.1 What the game makes and when [image]

- **One object for a texture's life.** A streamed texture has a slot in a table of 16-byte entries (the texture object, and bytes for the levels shown and wanted) and a class in a table of 56-byte records (description, level offsets, sizes). The swap-in (0x1443C4BF0) takes the texture from the slot and writes into the same object: its memory field (+0x18), its size (+0x8) and a flag; it makes no new object. So a change of level never makes a texture of the game's again. "Made again with no release between" (46,876 in seams101) is therefore not the swap-in; what it is stays open (the loaded textures of a resource, made in place by their own constructor, are the likely ones).
- **One view object for a texture's life too.** The texture holds its view at +0x28; the view holds the texture (+0x8) and the place of its record (+0x18). The record is rewritten in place.
- **Which call rewrites the view.** Not 0x145121690 (that one maps a resource for the CPU). It is 0x144ECC510 (view, first level, mode), reached from the swap-in through the thin 0x14555EB70 (texture, mode, first level). The view is first built by 0x14501F530. Where the texture has no size (+0x8 is 0), 0x14555EB70 copies a ready record for "nothing", chosen by the texture's kind, instead.
- **What the view's record is made from:** the format (texture +0x3F), the kind (flat, layers, cube, volume, from +0x3C and +0x3E), one of two orders of the components (by the mode), the first level, the count of levels (the texture's count less the first), the plane for the one format with two, the layers. No smallest-level limit beside the first level. For a texture with a resource object the record is made by the read view on a resource (0x140164EE0); for one that is only an address by the device's call for a view of placed memory, from the description and the address (through 0x144ECC8F0).
- **Two shapes of memory** (2.1 above, [WinMac]): a whole set gets a fresh range at each change, tied to the texture only at swap-in; in place, one range for life with pages coming and going. For a texture of ours the difference is only where the new bytes lie.
- **The order.** Read finished (a status entry, the platform's rule) -> the next tick shows finished batches in request order -> swap-in writes the memory field -> the view's record is rewritten with the new first level -> tables the game fills afterwards copy the record by value -> first use. The game writes the record with the CPU and copies it by value: a list recorded before the rewrite holds the old value.

## 7.2 What can be adopted with today's one question, and why not now [WinMac] [log]

**The runs are not what part 2.1 says.** `WINMAC_MIPS_ON_CARD` is on in the launchers the runs use (the log's first lines: "10 title functions of mip streaming replaced; streamed levels live on the card only, under handles"), with `WINMAC_PAGER_ARENA` and `WINMAC_METAL_MIP_KEEP`. So in every run of ours:
- the swap-in, the two view writers, the residency update, the releases and the loaded textures' constructor and release are WinMac's transcriptions (`apps/winmac/src/mips.rs`, 2,702 lines, "no original kept"). The game's functions of 7.1 do not run; a seam of ours on them would sit on code nobody calls;
- the memory field holds a handle and no address; the bytes of a level never reach the game's memory. They go read -> a buffer of the host's -> untiled into staging -> blit into a texture of the host's;
- the host makes **a texture for each change of a level set** and copies the kept levels across on the GPU (`winmac-gpu/src/mips.rs`). That is the opposite of one texture for life;
- the views are written by the host's own writers (the log: views "through device 0x230: 0").

**The question "who makes this texture"** is asked in one place (`metal/texture.rs`, `make_as`), and only for a texture the GPU writes that is not a handle's. To adopt a streamed one through it, the host would need: (1) the question asked for a handle's texture; (2) an answer that names a texture that exists already, since ours is one for life and the host asks at every change; (3) its copies of kept levels left out for ours; (4) its uploads left out for ours, which are queued by its handles and not at the making; (5) its kept textures and their ceiling (which drops by a guess of its own) kept away from ours; (6) a way for a blit of ours into the order of submission that is not inside a list of the game's, since the tick records into none. Six places, all thrown away. With the switch off it is not better: then the host fills by page watching and checksums (`watch.rs`, 5,616 lines; `metal/texture.rs` `refresh`), keys by address so that a whole set that moves is a new texture, and may make a texture with fewer levels than the game's and make it again when a finer one is viewed. There is one flag that already means "hands off" (a handle's texture: no layout, so nothing tracked, checked or uploaded from memory), but the other points stay.

**What has to be ours first.**
1. **The argument tables** (the lead's page). The host makes a streamed texture only when one of its heap slots first names it. Once the entries programs read are ours, the host is never asked for these textures: no making, no watching, no upload, no eviction, and nothing to tell it. "Hands off" becomes no place at all instead of six.
2. *(Taken back after seams141, see part 8: the switch stays on until the streamed textures are ours.)* **A decision on the ten replaced functions**, which is the user's or the coordinator's and not mine: for the layer to hear the game's own swap-in and view write, the game's own streaming code must run, so `WINMAC_MIPS_ON_CARD` goes off for these runs (the unpacked bytes then lie in the game's memory as on the console, and way A reads them there). The other way, transcribing those functions ourselves, is WinMac's debt copied and I do not propose it. Not known: whether a run with the switch off has been made on the M6 at all; one such run, with no change of ours, should come before anything is built on it.
3. Then two functions of the game found by discovery (the view's first build and its rewrite; both read by me in the one build only), and the tables of slots and classes witnessed in the swap-in.

## 7.3 An entry of a streamed texture: what it holds, when it changes, what must be in order

For the lead's page; it says who writes it.

**Holds.** A view of the one texture of ours: the texture, the format, the kind, the order of components, the first level and the count, the layers, the plane. Nothing else; every value comes from the game's call (7.1). The size programs see is the size of the first level, so a limit on the smallest level cannot stand in for it: it has to be a view from that level. One view for each first level a texture has had, made once and kept until the texture goes (at most as many as it has levels).

**Changes** at exactly three calls of the game: the first build of the view; the rewrite with a new first level (after a swap-in, finer or coarser); the copy of the record for "nothing" where the texture has no memory. Never by the layer's own doing: a level arriving or leaving changes nothing until the game writes the view.

**Order, finer levels arriving.** Inside the game's call that rewrites the view, before the new value can be copied by anyone: map the pages of the new levels, blit their bytes, both at one point of the queue. Then:
- a list that holds the old value reads levels that are still there: nothing to do;
- a list recorded after the rewrite is committed after that point: nothing to do;
- **the one hazard:** a table that programs read when they run and that the game writes in place with the CPU (the stages that pick views by numbers they compute). A list committed before our point and not yet run would find the new value before the bytes. Such a table's entry must change in queue order behind the blit (a copy on the GPU), or its lists must be known to have run. The lead's answer (26 Dec, `docs/graphics-layer/argument-tables.md` section 2): the kind exists (programs that take views from the heap at an index from data); which slots they are and who writes them is not read yet. So the plan is the change behind the blit in queue order. For the levels leaving, the mark is a number of the list in the order of submission: the lead gives it for lists of the layer, the host has to be asked for the lists it still records.

  - **The lead's later reading** (`docs/graphics-layer/argument-tables.md` section 3, with seams148): the heap of views has a lower part, a pool of view records in which a view takes one slot when it is built and keeps it for life (the place at view +0x18), and above it the tables, filled by stores and copies. The pool is written only at the three moments above: the first build and the rewrite through the device's call for a view, and the record for "nothing" by two stores of 16 bytes in the game's own code, with no call the host would hear (whether it hears it is not read). Not proved: that the numbers programs compute are slots of the pool; it is taken so, since it is the one stable place a view has. Then the hazard is as written: the game rewrites such a slot in place with the CPU. The plan stands: the change behind the blit in queue order. For the record of "nothing" this means the layer has to hear two stores inside the game's code, which is step 3's to find a place for.

**Order, levels leaving.** The game rewrites the view to a coarser first level, then gives the levels up. Their pages go back to the pool when the last list of ours that could hold the old value has completed, not when the game's count of frames is over (part 5).

**Order, a whole set that moves.** For ours nothing moves. Only the levels the texture did not have are brought in; the ones it had stay where they are, whatever range the game now keeps them in.

**The bytes** are taken from the game's memory inside the same call (untiled into staging of ours), so the game may do with its range what it likes afterwards.

## 7.4 Who brings the bytes

Way A of 2.2: WinMac reads, unpacks and writes the game's memory; the layer untiles and blits at the view's rewrite. From A's row copies the blit of rows from a buffer into a level is the existing command; new are the untile (the two tiled modes, 21.1), the mapping of pages, and the pool. Not from A: the place in the queue outside a list of the game's, which waits for the order of submission being ours or is asked of the host once (the only thing of 7.2's six that remains when the tables are ours).

## 7.5 The count that decides the pool

No change in the host and none in the game: a watch that walks the game's table of slots at a frame's border every so many frames and counts, by class (size, format, levels), the textures alive and the levels each shows; from it, how many stand at their packed tail alone at one time, and the most at once over a run. The slot and class tables are the game's also while WinMac's transcriptions run, so it can be counted in today's runs. Name: `streamed_textures_alive`. Its end: when the pool's size and the limit between sparse and plain are decided. Its places are discovery rules in the swap-in (the two tables and their record sizes), consistent with the one build until a run compares them.

## 7.6 What the host's part costs today [log]

Per window of 600 frames (about 77 s in that run), three windows while driving:
- **Textures made:** 36,000 to 49,000 handles of whole sets and 6,500 to 8,700 in place handed out; 91,671 textures of handles made since the start, 77,474 of them gone again. Ours: one for each texture of the game's, none made for a change.
- **Bytes:** 33,700 to 55,300 reads with 3.1 to 3.7 GB unpacked into buffers, 3.0 to 3.4 GB untiled into staging, then the blit: each byte is written three times after the disk. On top 20,500 to 38,800 copies of kept levels on the GPU (291 to 643 MiB), which one texture for life does not have.
- **Thrown out by a guess:** kept textures dropped for the host's ceiling 34,000 to 43,500 (2.7 to 3.6 GB); a change found its texture among the kept ones 6,087 to 16,177 times and not 35,473 to 56,278 times.
- **At the swap-in:** 38 slots a frame are made at a handle that shows no texture yet, and 1,482 of 1,485 such handles showed one a frame later. So today a level the game has swapped in is seen one frame late. With the bytes brought inside the view's rewrite it is seen in the first list recorded afterwards.
- **On the frame:** `upload_ms` 2.2 a frame on the submitting path, in frames of 129 ms; small beside the rest in a run with every check on, not measured without them.
- **Memory:** 12,000 to 20,500 handles stand for 4.4 to 6.1 GB of the game's ranges; the handles' textures standing hold 0.94 GB. What way A costs against that is the game's own pool (its budget in the log: 6.2 GB) holding the tiled bytes beside our textures, until a reader of ours (way B) leaves the write into the game's memory out.

## 7.7 One texture for life with a view a level set: the trial's answers [GPU, this Mac, one run]

A bounded trial (Metal 4 objects only; 50 command buffers, 0.35 s; run once by the coordinator, then deleted, commit `8b00f4ef` holds it) asked the questions 7.3 stands on, for Metal's pixel formats 70 (RGBA8) and 130 (BC1, a block format) at 1024 by 1024 with pages of 64 KiB:

- **A view from a later level of a placement sparse texture can be made and read by a program**, and shows the size of its first level: yes.
- **While a finer level gets pages and bytes, a view from a coarser level reads what it read before**: 0 texels different in all nine reads of each format, each held against the like view of a plain private texture with the same bytes.
- **A level without pages reads as nothing** through a view that includes it: before mapping, after unmapping, and while a finer level stands on the same tiles of the pool: 0 texels not zero.
- **Pages taken from a level after its last reader and given to another level**: the other level reads its own bytes; bytes copied out 0 different.
- **A block format through such a view**: as above.
- **Measures of this device:** sparse tier 2; tiles of 128 by 128 texels (RGBA8) and 512 by 256 (BC1), 64 KiB each; the packed tail starts at level 4 (RGBA8) and level 2 (BC1) and is 65,536 bytes.

So the plan of one texture for a streamed texture's life with a view for each first level stands on this Mac.

**Other Macs.** What an M4 answers (its sparse tier, whether it has placement sparse textures with Metal 4 at all, its tile sizes and where the tail starts) is **unknown**: the trial ran on this one machine and I did not find the answer in the headers. Nothing above may be assumed there. The layer therefore takes every measure from the device when it starts (tier, tile size by format, first level of the tail) and hard-codes none, and where the device does not give what 7.3 needs, a streamed texture is a plain one with all its levels: more memory, same picture. That fallback is not built. The trial is the thing to run once on an M4 before the layer is called right there.

## 7.8 The numbers 7.5 waited for [census, two drives of the same road, switch on]

`streamed_textures_alive` in seams145 (28 looks, whole drive) and seams146 (28 looks; its rows were taken at look 14, the one with the most alive; it ended at 12,243 alive). The arithmetic on the rows is mine; sizes of levels are computed from format and size, not read.

| | seams145 end | seams145 most | seams146, look 14 |
|---|---|---|---|
| alive | 12,303 | 21,966 | 21,486 |
| showing the coarsest piece alone or none | 11,115 | 20,556 | 20,025 (most over its looks) |
| bytes of the pieces shown (the game's pages of 4 KiB) | 721 MiB | 866 MiB | 866 MiB at that look; 897 MiB at most over the drive, 736 at its end |
| all levels of those textures, if every one were held | 6.1 GiB | | 9.4 GiB |

- **Nine of ten textures stand at their coarsest piece.** Pieces shown at the end of seams145: none 620, one 10,495, two 447, three 356, four 385. The levels shown agree with 7.1's reading of a piece: a 1024 by 1024 of 9 levels at its coarsest shows 6, from 128 by 128 down.
- **What the coarsest pieces weigh:** about 0.29 GiB of the 0.87 at the most (estimated from the rows); the finer levels shown about 0.6 GiB.

**The limit between sparse and plain: the whole texture, all levels, no larger than one tile (64 KiB) is plain.** A sparse texture costs a tile for its tail whatever it shows, so below a tile it can save nothing; that is the reason and not a tuning. By the look of seams146: 6,958 textures are plain and hold 163 MiB with every level; 14,528 are sparse. A higher limit costs more (128 KiB: 321 MiB plain and 790 of tails; 256 KiB: 905 and 571) against 163 and 908.

**Where the limit falls in what the game has** (both drives' ends, by the bytes of all levels): 3,965 and 3,980 textures are plain; of them 27 and 29 lie between 48 and 64 KiB, and the next above are 939 and 928 at 87 KiB (256 by 256 at a byte a texel, 256 by 512 at half a byte). So the limit lies where the game has almost nothing, between 44 and 87 KiB. It is not a limit by size: a 256 by 256 at half a byte a texel (44 KiB) is plain, one at a byte a texel is sparse. Counting by size (4,559 and 4,556 up to 256, the rest from 512) is another cut, and "none between" says nothing there, since the sizes are powers of two. The limit is the tile's bytes as the device gives them, so on a device with another tile it moves.

**Both drives are the same road.** Every number of this part is of that road; the most of another place, the city's middle above all, is not known.

**The heap of tiles:** 14,528 tails are 908 MiB, the finer levels about 0.6 GiB (above the tail a level of these sizes is whole tiles, so no rounding to speak of): **about 1.5 GiB at the most of this road**, plus the 0.16 GiB of plain ones. A placement heap is allocated whole, so not one heap of a guessed size: heaps of 256 MiB (4,096 tiles) made as the tiles run out and let go when empty, six at this road's most. The step is ours to choose; nothing of the game's says it.

**The price of the tail.** The tails hold about 0.25 GiB of bytes in 0.9 GiB: 64 KiB for a coarsest piece of 11 to 22 KiB. The game's own pages are of 4 KiB and so it stands at 0.87 GiB where ours stands at about 1.7. A second way was seen while step 1 was built: Metal also has pages of 16 KiB, with which a tail would cost a quarter (about 0.23 GiB of tails where 0.9 stand) and the limit to plain would lie at 16 KiB; the trial did not try them and step 1's test reports whether this device makes them. Otherwise the way to have it back is the coarsest piece in a small plain texture and the sparse one made when the first finer level comes: two textures in a life and a copy between them. Not proposed; said so the number is not a surprise.

**Decided (coordinator, 26 Dec):** the limit as above with the tile's size from the device; heaps of 256 MiB made as needed and let go when empty, and only after the last list that could read from one has run. What is gained is no wait, one texture for life and no third copy; not memory.

**The peak against today's 14.4 GiB.** Today's streamed part is inside the host's 1.9 GiB of textures in heaps. Ours is about 1.7 GiB at the most plus in flight (tens of MB, 8.4): **the same as today within a few tenths of a GiB, 14.2 to 14.6**, when the pool's pages of slot textures are given back (8.2, 8.5). It is not less than today. 8.4's range of 13 to 19 was written before the census; this replaces it for this road. Another road or the city's middle is not counted.

**The gap to seams141's 5.6 GiB "in use".** The counting, by arithmetic: the host counted textures whole by their description, and with the game's own streaming a texture keeps its whole description while it shows a few levels (7.1). All levels of the textures alive are 6.1 to 9.4 GiB by this census; 5.6 fits that and not the 0.87 of levels shown. Three things are not separated by it: whether the host then really allocated every level (its heaps of 12 GiB say it did), loaded textures without a slot (in the host's number, not in the census), and whether the game streams more when its own code runs (seams141 has no census). Tile rounding is no part of it; nothing was sparse there.

## 7.9 The same for pages of 16 KiB, and the choice of one page size

**Measured** (step 1's test on this Mac, one run, 56 command buffers): the device gives pages of 16 KiB; a tile is 16,384 bytes; the same road as with 64 KiB ran for RGBA8, BC1 and BC7 without a byte different. For 1024 by 1024 the tail begins at level 5 (RGBA8), 3 (BC1) and 4 (BC7) and is one tile ; with 64 KiB it began at 4 (RGBA8) and 2 (BC1), one tile (the trial, 7.7). Also measured there: a texture of 44 KiB is plain and one of 87 KiB sparse at 64 KiB; a heap the device refuses leaves nothing.

**Arithmetic** (mine, on the rows of seams146's end, 12,243 alive, scaled by 1.755 to its most of 21,486; the rows of the look with the most are not kept. Sizes of levels from format and size; tiles taken as the device gave them for the three formats tried and by the same rule for the others; a tail of a texture that is not square is computed, not measured; "the coarsest piece" of a kind is taken as the whole number of levels its textures show on average):

| at the most of this road | 64 KiB | 16 KiB |
|---|---|---|
| limit of plain: all levels no larger than | 64 KiB | 16 KiB |
| plain textures, with every level | 6,985 holding 0.15 GiB | 3,490 holding 0.02 GiB |
| sparse textures | 14,500 | 18,000 |
| their coarsest pieces on tiles (tail, and the levels of the piece above the tail) | 1.2 GiB | 0.6 GiB |
| the same bytes in the game's pages of 4 KiB | 0.42 GiB | 0.44 GiB |
| finer levels shown (the game's 0.88 GiB less its coarsest pieces; whole tiles either way) | about 0.5 GiB | about 0.5 GiB |
| **streamed textures in all** | **about 1.9 GiB** | **about 1.1 GiB** |
| heaps of 256 MiB at the most | 7 | 4 or 5 |

- This corrects 7.8 for 64 KiB as well: there I counted one tile of tail a texture (0.9 GiB) and 1.5 GiB of tiles; counted by kind, a coarsest piece often has a level above the tail (RGBA8: its 128 by 128 is a tile of its own), and it is 1.2 GiB and 1.7 GiB of tiles, 1.9 with the plain ones.
- **The peak against 14.4 GiB:** with 64 KiB about today's (the host's streamed part lies inside its 1.9 GiB of textures in heaps); with 16 KiB about 0.8 GiB under that, so about 13.6. Same condition as before (8.2, 8.5), same road only.
- With 16 KiB ours stands at 1.1 GiB where the game's own pages stand at 0.88: the tail's price of 7.8 is mostly gone, and the plain texture for the coarsest piece (part 9, point 9) is not needed for it.

**What smaller pages may cost. Not measured, and no number is guessed here:**
- four times the tiles for a level: four times as many to map and to take away at every change, runs four times as long in the bookkeeping, and a heap of 256 MiB has 16,384 of them;
- possibly slower sampling, since the GPU's tables for the texture have four times the entries;
- whether a level that changes pages costs the queue more with more tiles in one change.

**One page size in the layer.** The choice is not plain from the numbers: memory says 16, the costs are unknown. So one bounded measurement before step 4, added to step 1's test host and deleted when the choice is made:
1. **Changing pages:** for both sizes, a level of 1024 by 1024 and one of 2048 by 2048 (BC7) given tiles and taken away again 50 times, each change followed by an empty command buffer that is waited for; the time from the change to its end, middle and worst.
2. **Sampling:** for both sizes and a plain texture, a 2048 by 2048 BC7 with all levels and bytes, read by one compute program that samples every texel of every level through a sampler; 20 dispatches each, the GPU's own start and end times from the feedback; middle and worst.
- Bounds as before: own device, every command buffer waited for, 3 s, the process ends if one hangs; about 400 command buffers; under 100 MB.
- **The rule, set by the coordinator before the run:** 16 KiB, unless (a) sampling through it is slower than through 64 KiB by more than the spread between rounds, in three rounds with the order of the three kinds changed each time, or (b) the changes of pages of a busy frame take more than 0.5 ms with 16 KiB. Where sampling lies between, the coordinator decides.
- **"A busy frame" is an assumption.** Only sums over 600 frames are to be had. The host's count of streaming in its busiest window (seams133 and seams140 agree): 38,033 whole sets handed out, 6,552 in place, 5,692 level sets grown, 4,205 shrunk, 50,716 released: 105,198 in 600 frames, 175 a frame, with whole sets in it twice (handed out and released). Times ten: **1,750 changes in a frame.** Most are of small levels; the measurement times levels of 2048, 1024, 512 and 256 a side and prints the sum for each as if every change were of that size.
- Built as `graphics-layer/metal/tests/gpu_page_size_choice.rs` (about 620 command buffers, 25 changes a level and direction instead of 50, four sizes of level instead of two). Its times are of one program on a Mac that does nothing else, not of the game.

**The measurement and the decision (26 Dec).** It ran twice (618 command buffers each, on a Mac not wholly idle, load about 2.9; one program, not the game) and is deleted.

- **Sampling**, middles of the three rounds in microseconds. Run 1: plain 400.2, 395.7, 393.5; 64 KiB 393.8, 393.7, 394.8; 16 KiB 396.1, 395.5, 394.5. Run 2: plain 402.7, 394.9, 390.9; 64 KiB 404.2, 392.7, 397.8; 16 KiB 394.8, 398.0, 395.4. 16 KiB is slower by about 1.7 in the first run (spreads 1.1 and 1.6) and faster by about 2.4 in the second (spreads 11.6 and 3.2): no difference that holds. **Rule (a) does not speak against 16 KiB.**
- **Changes of pages.** The call alone: 1.4 to 1.8 microseconds in the middle for every level and both sizes; 256 tiles cost what one costs. To the end of a command buffer without work: about 95 to 158 against 13 to 14 for that command buffer alone, for both sizes.
- **Rule (b) is broken by its letter:** 1,750 changes are 2.4 to 3.1 ms of calls with 16 KiB, more than 0.5 ms. With 64 KiB they are 2.5 to 2.8 ms: broken just the same. So the rule does not choose between the two; what it says is that 1,750 separate calls in a frame are too many with any page size.
- **Decided by the coordinator, against the letter of rule (b): 16 KiB.** Reason: the rule was to tell the page sizes apart and it does not; memory speaks for 16 KiB (the table above); the cost it found is of the count of calls and is dealt with there.
- **What follows for step 4:** the 1,750 is ten times an average that counts whole sets twice; 175 would be about 0.25 ms. Step 4 counts the real changes a frame, most and middle, and makes one call for all the operations of a texture. Whether the time to the end adds up over changes or is one delay is not known; step 4 measures it with many changes before one wait.
- In the layer the page size is one named constant, held against the device at the start (`graphics-layer/metal/src/streamed_texture.rs`).

## 7.10 The roads of a request, read before step 4 [image, the one build; nothing of it compared in a run except the counts named]

A request is an entry of 16 bytes in a ring: a word with the record's address in the middle, the pieces the texture has in its low three bits and the pieces wanted in its top three; and a second word, which carries memory or a texture as below. A class has a number S (three bits of its word at +0x4, from bit 24): pieces up to S are kept as **one set in one range**, made new at every change; pieces beyond S lie **in place** in one range reserved for the whole chain.

The function that decides (0x140122CE0, once a tick over the ring) first sends every entry that has more than it wants to the drop (0x1443C4D90), then goes over the entries again:

| road | when | what the deciding function makes | take-in (0x1443C4850) | swap-in (0x1443C4BF0), after the read |
|---|---|---|---|---|
| A | has 0, wants up to S | a carrier through 0x145204D60 on fresh memory for the set | the slot's texture takes the carrier's memory, object and count of bytes (0x145454CA0); the read is asked into that memory | sets the counts; the view is written |
| B | has 0, wants more than S | a carrier through the common make on the reserved range | the same absorb; reads are asked piece by piece, in place | the same |
| C | has some, wants more, up to S | fresh memory for the larger set, no texture | no absorb; one read of the whole set into the fresh memory, the pieces it had included | the texture's memory becomes the fresh one, the old one goes back in the request to be freed; the view is written |
| D | has some, wants more than S | the reserved range if it was still a set, else nothing | reads in place; coming from a set, every piece is read again into the range | memory changed if it came from a set; the view is written |
| E (the "third road", 0x140122E9E) | has at least what it wants, wants up to S | fresh memory for the smaller set, and the read asked at once, in the deciding function | **not called** | as C: the memory changes, the view is written |
| F | has more than it wants (the drop) | nothing | not called | not called: the drop frees in place and writes the view itself; to nothing it gives the memory up (0x145454CA0 with no source: the host's object queued to be let go, count of bytes 0) and writes the record for "nothing" |

- **Can the absorb come before the read has ended? Yes, always:** it is done when the request is taken in, and the read is asked after it. It happens only where the texture has no piece (roads A and B), so no view shows the memory that is not filled yet: the view stands at "nothing" or as built. Where the texture shows pieces (C, D, E) its memory changes only in the swap-in.
- **The third road** shrinks a set by reading the smaller set again into fresh memory. It did not run in seams158 (519 take-ins, 519 swap-ins) or cannot be told from the counts; it names the texture first by its swap-in only if nothing named it before, which cannot be, since it has pieces. It is another case of 8.3: levels the texture holds are read again (also C, and D coming from a set).
- **What follows for the layer:** in every road the first moment at which the new bytes are whole and the texture's memory field names them is the **writing of the view** that ends the swap-in (or the drop). There the first level, the texture and its memory are all in hand, in one call. So step 4 acts at three calls only: the view written from a level (make ours if it is the first, bring the levels between the new first level and the one ours has, or mark the ones leaving), the view written as "nothing", and the texture given back. The take-in and the swap-in need no act of the layer; they stay heard for the rule of when a texture is known.
- **Not read, and deciding for step 4:** where each level lies from the texture's memory field. The tiled layout (`tiled_levels.rs`) puts the smallest levels first, which fits a set that grows at its far end; that a set of some pieces and the reserved range of all both begin where the layout begins is taken, not read. **And the check as asked cannot see it:** ours read back against the game's bytes untiled by the same layout from the same address is equal whatever the address. It needs a witness that does not come from our reading: the host's texture for the same object (the host untiles by its own code), or a picture. Asked of the coordinator below.
- Also not read: that the swap-in runs only for reads that have ended (taken from 7.1's reading of the tick, 0x140121FCD on); the inside of the reads' asking (0x1401941B0); what the count at slot +0xB is beyond that C raises it.

## 7.11 Step 4 as built: which thread, what order, what is settled where [built 24 Dec; unit tests only, no GPU run, no game run]

- **The game's call only notes.** At the writing of a view from a level the layer reads the texture's description (once a texture), asks its book which levels are new, and puts one note down. No object of the device is made there and nothing is committed.
- **One thread of ours brings** ("seams streamed textures"): it takes the notes, makes the texture at its first note, gives tiles in one change a texture, untiles each level from the game's memory into shared staging and commits one list of copies for the round through the host's word of patch 0080. It rests 50 ms where there is no note.
- **What is settled inside the game's call after all:** when the game is about to change or free the memory a note still points at (the swap-in and the drop, at their entry; the giving back), the notes of that texture are untiled there, into memory of ours, and the call waits while the bringing thread is reading that same texture. Both are counted. They are the price of reading the game's memory at all and end with way B.
- **What orders the list before the first reader:** nothing reads these textures in step 4. The change of tiles goes to the queue before the list that copies, the list has a barrier against the stage of resource state, and each commit has the host's rising number; the book keeps for every texture the number of the commit that brought its newest level. Step 5 may put a level into an entry only behind that number.
- **The tiled mode, as read [image, the one build; disk tool on 3,838 textures]:** `texture_describe` reads one byte of flags from the description; one bit says "no mode said" (refused by us, counted), one says large blocks (64 KiB display mode), otherwise the standard mode of 4 KiB. Three rules of discovery give the byte and the two bits.
- **Taken, not read (as in 7.10):** the memory field names where the tiled layout begins whichever levels are held. The check against the host's texture (delivery 3) is what shows it; delivery 2 is not driven without it.
- **Not shown:** that a thread of ours may call the bridge and commit beside the game's threads (read in the host's source: its uploads do it under its lock of commits; the change of tiles takes that lock).

## 7.12 The check of step 4: the host's texture as the witness [built 24 Dec; unit tests only]

- **What is compared:** after a view is written, every level it shows, read back from our texture and from the host's texture for the same resource by one list, compared as bytes. Equal means equal to the host's. For the levels that view brought, ours are also held against the rows we untiled (our blit only).
- **When:** ours behind our own list in the queue; the host's two of its frames after its texture first showed every level as given to an upload. Levels the host does not hold in time (it may keep fewer levels than the game shows, or make its texture later) are counted as not compared, with the reason.
- **The roads, as told in the running game:** A and B at the take-in, from the request's wanted pieces against the class's S; F at the drop; C, D and E from the first level before and after a view with no take-in and no drop (finer and up to S pieces shown: C; finer and beyond: D; not finer: E). The three bit fields come from `streamed_levels_memory` by rules of discovery: the request's wanted pieces (its top three bits), the pieces it has (its low three), and S (three bits of the class's word from bit 24), as 7.10 reads them.
- **The times asked for:** the layer counts how long the game's calls waited for the bringing thread and how long they untiled themselves, in all and the longest once.
- **Not shown until the cut run:** everything here; and that two frames are enough for the host's upload to stand in the queue before the check's list.

## 7.13 What the first runs with our textures showed, and the second witness [log: seams178, seams182]

- **Ours:** seams182 made 513 textures and brought 2,366 levels in 16 lists; the game's calls waited 0 microseconds for the bringing thread and untiled nothing themselves; no GPU error. 256 levels of 43 views were equal to the host's texture and to the rows untiled.
- **Why few were compared:** of 104 classes of layout 15 had a view compared; 206 views waited for "a texture of the host's" and 5 for the two frames. The host makes its texture only when one of its slots names it, and while the game loads most streamed textures are not named.
- **The second witness, built and taken out again:** the host's untiler on the CPU, on the same memory at the moment we untile (WinMac patch 0094). It met the same wall (7.14) and is deleted, with patch 0095 taking the host's word out.
- **Where the memory begins** is shown by a view compared equal with the host's texture that begins at a later level than 0, for each sort of layout that differs in it (texels or blocks, element size, tiled mode, tail). The check counts those sorts from now on; which the 15 classes of seams182 were is not known.
- **Formats:** seven of plain texels are in the table since seams178; "not flat" (11 views in seams182) is counted by its case and layer count from now on.

## 7.14 The cut run seams184, and why the second witness went [log: seams184; 24 Dec]

- **Ours:** 776 textures made, 3,720 levels (48.4 MB) in 24 lists, no GPU error; the game's calls waited 0 microseconds for the bringing thread and untiled 0 microseconds themselves.
- **Against the host's texture:** 53 views, 305 levels equal, 0 different, 22 of 127 classes of layout. Sorts whose beginning of the memory is shown (a view compared equal from a later level than 0): blocks of 16 and of 8 bytes, tiled in 64 KiB, with a tail (38 views from a later level, and from level 0) and without a tail from level 0. **Not met: plain texels, and tiling in 4 KiB.** For those, where the memory begins is still only read.
- **Against the host's untiling:** 676 levels equal, none different, 23 classes: one more than the texture gave. 3,030 levels were not compared because the host knew no texture resource by the object. So the untiler needs what the texture needs: the host knows a streamed texture's resource only once a slot of its heaps names it, and in the 30 seconds a cut run lasts most are not named. The check and patch 0094 are deleted (patch 0095).
- **Not flat:** 3 volumes; textures of layers: 2 layers (6), 3 (6), 8 (2), 16 (1), 32 (2), 48 (2), 64 (2). No cube, none with more than one sample. 24 of about 800 (7.16).
- **What follows:** the proof of the remaining classes belongs where the host always has its texture, at the first use (7.15, "The proof").

## 7.15 Step 5, the page: views of the game that name our texture [reading only, no code; image = the one build; host = WinMac's source; nothing here compared in a run unless said]

**1. Which call writes the view a program reads.** There is not one; a program finds a view at one of three places, and each has its own writer (7.1, and the lead's `docs/graphics-layer/argument-tables.md` section 3):

| where the program reads | who writes it, and when | what is written |
|---|---|---|
| a slot of a table made for a draw or a dispatch | the game's two fills, at the flush before the draw, from the views bound in the context (sga's binding of a read view; the layer hears it today, `live/watching_views.rs`) | the view's record of 32 bytes, copied by value |
| a slot of a prepared table | the one function that builds a table object (0x144FD29E0), into the copy of the pair that is not in use, from the views bound in the context's slots at that moment; 62 such sets exist (point 6, seams196) | the same record, copied by value |
| the view's own slot in the pool at the low end of the heap of views, read by programs that compute the number | the three moments of a view: its first build (0x14501F530) and the rewrite with a new first level (0x144ECC510, from the swap-in or the drop through 0x14555EB70), both through the device's call for a view; and the record for "nothing", two stores of 16 bytes in the game's own code | the record, in place, by the CPU |

So the one call of sga that changes what a streamed texture's view shows is the rewrite (and the "nothing" stores); the fills and the build of a table object only copy what the pool slot holds at that moment. That the numbers in the game's data are pool slots is read since (point 6, seams196): the game's code computes them from a texture's own view and the heap's start.

**2. What an entry must hold for a texture of ours.** The program reads three words (`seams_metal4::heap::HeapEntry`): 0; the resource id of a Metal texture view; the least level it may show, as float bits. Beside the heap, by slot, the words the lead's page names (stride, "view address", marks), which are nothing for a texture. For ours:
- **the resource id:** of a view of the one sparse texture, made from the view's first level to its last, in the format of the table's line. One view for each first level the texture has had, made on the bringing thread in the round that brings the level, kept until the texture goes (7.3). The id is the view's `gpuResourceID`; nothing of the host's.
- **the order of components:** the game's record has one of two orders, chosen by a word of the rewrite (7.1), and Metal gives a view its own order ([header] `newTextureViewWithPixelFormat:textureType:levels:slices:swizzle:`). **Read since (image, 24 Dec): every direct call that reaches the rewrite passes the number for "as the texture has them"**: the three calls of 0x14555EB70 (end of the swap-in, the drop, the release of levels 0x140121C70) and the one way past it, 0x144ECC4F0 (a slot's number and a level; it sets the same number itself). So a streamed texture has one view a first level, in the texture's own order. Counted from now on at both functions ("view rewritten: in the order of the texture's components", and in capitals for any other), the number from discovery (`streamed_view_order_of_the_texture`). A call through a pointer cannot be ruled out by reading; the row in capitals would show it.
- **the first level:** in the view, not in the entry (7.3: the size a program sees is the first level's).
- **the least level that is there:** 0 in the entry's third word. The view begins at the first level the game wrote, and by the order below every level of a view is mapped and filled before an entry names the view, so no limit is needed. **The game's own limit, read since (image):** the rewrite stores 0 into the limit word of the description in each of its four kinds of view (flat, layers, cube, volume) and takes it from nowhere. An entry of ours is only ever made from a rewrite, so the limit of a view as first built never reaches it. No count is built for this: it would need the layout of the record from discovery for a number the code writes as a constant.

**3. How a view that grows levels is changed while frames are in flight.** Nothing of ours is written by the CPU where a list already committed can read it.
- The bringing thread's list for a view written from a finer level holds, in this order: the change of tiles, the blit of the new levels (both as today), then **a copy of the 24 bytes of the new entry into the view's pool slot of the heap programs read**. One list, so one point of the queue. A list committed before it finds the old entry and the old levels, which stay; a list committed after it finds the new entry and its bytes.
- Tables written by copy (the fills, table objects) are filled by the CPU while a list is recorded. They take the entry from a mirror the layer keeps on the CPU: for every view, **the entry of the finest view whose list is committed** (next point). A list recorded now is committed later than that list, so it is right by queue order.
- A view written from a coarser level, or as "nothing": the entry changes by the same copy in a list of its own, the mirror with its commit. The levels that left keep their tiles until every list committed before that copy has completed (`finished_up_to` of the round, as step 4 lets go today), not for a count of frames.
- The record for "nothing": two stores in the game's code that no call tells of. Step 4 hears them at the entry of the function that holds them (0x14555EB70, where the texture has no count of bytes). **Checked in the image (24 Dec):** the game keeps five ready views for "nothing", one a kind, in a table made at start-up; the table is named at seven places of the code and nowhere else by an address: three in the start-up that makes the views; one in each of the two fills and one in the function that writes a slot of a table object, which take "nothing" for a slot with no view bound and write it into a table, never into a view's record; and 0x14555EB70. So that function is the one place a view's own record becomes "nothing", and the drop reaches it by a direct call (as do the swap-in and the release of levels). Searched: every instruction that names the table's address; a pointer to the table kept elsewhere would not be found this way, and none of the seven keeps one.

**4. When the first draw may name a level: the commit number.** `Written::list` is the number of the bringing list in the order of commits on the one queue; the book keeps it for every texture and level. The rule: **an entry names a view from the moment the list that brought its finest level is committed**, never earlier and with no wait:
- the mirror changes when the bringing thread has committed, so a fill that runs before that writes the entry of the view before (coarser, whole, still mapped) or, for a texture's first view, the entry for "nothing" as the game had it until then;
- nobody waits: not the game's call (it notes and returns, as measured: 0 microseconds), not the thread that records, not the commit of a pass.
- What this costs is the time from the rewrite to the bringing list's commit, during which draws show the view before. It is ours and to be counted, not guessed: **"lists recorded with the view before, because the bringing list was not committed"**, with the longest time from rewrite to commit. In seams184 the bringing thread was woken by the note and the game's call never waited for it; how long a round takes from note to commit is not in those rows.

**5. What happens between "the bytes are there" and "the view shows them"**, each wait by whose it is. "On the console" means: it is in the game's own code, which is the console's build; nothing was measured on a console.

| wait | what it is | on the console too | the host's share today | ours after step 5 |
|---|---|---|---|---|
| the queue ahead | a read's status entry is written only when every request asked before it on its queue has ended | yes: the platform's rule for a queue of reads | how fast the reads end is the host's doing (its workers; on the M1, 23 Dec: request to finished 73-102 ms with one, 13-17 ms with eight); the rule is not | none; the reads stay the host's until way B |
| the tick | nothing is shown until the next tick (0x144FD22D0), entered from two places of the frame | yes: the game's design | none | none |
| the order asked | the walk (0x140121F20) shows finished batches in the order they were asked; one that is ready waits behind an earlier one that is not | yes: the game's design | none beyond the first row | none |
| one frame | a table filled after the rewrite copies the record; the frame recorded next draws with it | yes: the game's design | none | none |
| the bytes onto the GPU | on the console none: the memory the read filled is the texture, and the view's record written is the view shown | **no** | its upload: taken once a frame for textures a slot names, handed to its submitting thread, visible about two frames later (read in the host's source, the rule check 1 waits by; not measured) | **from the rewrite to the commit of the bringing list** (point 4): draws show the view before meanwhile. To be counted: most and in all |

So the one wait beyond the console's is the last row. Today it is the host's two frames; after step 5 it is the time of one round of the bringing thread, with nobody waiting for it. The four rows above are the game's and stay as they are; shortening the first is the read's speed (the host's workers now, way B later). The count of 2.4 (read ended to view written) still does not exist; with it and the last row's count the game's wait and ours can be told apart in one run.

**6. The proof (the coordinator's decision 2).** A view of ours is held against the host's at the moment a slot of a heap names it, class by class, and only a class held equal is answered with.
- **The moment.** Before E the layer hears it where the game binds a read view whose resource is a streamed texture (the seam `watching_views` stands on); from E on it is the layer's own fill writing that slot. From that moment the host makes its texture for the draw, so the waiting that ended 206 views in seams182 and 3,030 levels in seams184 does not arise. The compare itself is today's (7.12): both textures read back, level by level, two frames behind the host's upload.
- **By class.** The key is the class of layout (format, extent, levels, tiled mode). A class is "held equal" when one view of it was compared equal in every level it shows, and "held equal from a later level" when one such view began after level 0 (that alone shows where the memory begins, 7.13). **Only a class held equal from a later level is answered with from a later level**; a class held equal from level 0 only is answered with while its view begins at 0. A class with a level different is never answered with and its row is written in capitals.
- **Answering** means the entry of ours goes into the mirror and the pool slot; for every other class the host's entry stays, with the host's texture. That needs both to stand, which is E's time of coexistence.
- **This replaces the sample of roads** (`VIEWS_OF_A_ROAD_AND_CLASS`, admission by road) if every road is met at a first use; the road is kept as a row of the compare so that a road never met reads 0. If road E or F is not met in a drive, the sample stays for that road alone.
- **Not known, and it decides how much this meets:** whether a streamed texture is first named by a bound view at all, or only by its pool slot through a number a program computes. For the second kind there is no moment the layer hears before E, and the host has to have its entry from the view's build. One count settles it, at the rewrite: does the host have a texture for the object now (today's `keep`, None or not), by road. seams184's 53 views of about 800 fit "most were not drawn yet in a run that ends a second after the world comes up" and do not tell the two apart.
- **seams190 (24 Dec, a whole road with the host's streaming) and what it does not show.** The count's rows: 1,242 "shows no piece, never bound" and 12,309 "shows pieces, never bound, no object of the host's"; no row "bound". That is every streamed texture alive at the report. **It is not proof that binds are no way**, because the count heard one method of one kind of context. Read in the image since: a context's slots of read views are written by five methods (each kind of context has its own code for most of them): one takes a view (the one heard); two take an object and bind the view that object keeps in the word the rewrite also takes a streamed texture's view from (0x14555EB70 begins with the same word), so they are the way a texture is bound by itself; one takes an object that holds such an object; one takes raw memory with a count; a sixth empties a slot. All write the same slots and mark them the same way, and the two fills read those slots. So the count now takes its views at the fills (`table_fill`, `async_table_fill`), which covers every method and both kinds; rows "in a slot of read views at a fill" / "never in a slot ...". **Still unheard:** a view copied into a prepared table by the function that builds a table object (0x144FD2B50 writes its slots); if the next drive again counts no fill, that function and the pool slot are what is left, and the proof sits at the build of a table object and at E's fill, not at a bind.
- **seams196 (24 Dec, a whole road, both fills at compare) and what reading settles after it.** The count at the fills: 399 "shows no piece, never in a slot at a fill"; 11,161 "shows pieces, never in a slot at a fill, no object of the host's"; 3 "shows pieces, in a slot of read views at a fill". So streamed textures do not come to programs through a bind and a fill. Of the two ways left, read in the image (the one build; nothing of this compared in a run):
  - **Materials carry the slot's number.** The game's code above sga takes, for a texture, the view the texture keeps (the word the rewrite also takes it from), the address of that view's record (the word the view's maker stores what the pool's allocator gave), subtracts the start of the heap of views (two globals, both set once at start-up from the heap object's own answer) and shifts by five, which is a record of 32 bytes; the result is stored as a number of 32 bits into a structure of data. 147 places subtract that start; in 143 of them the shift by five stands within a few instructions, in 138 the load of the record's address too (counted by a window around each place, so the last two are lower bounds), and 88 more load the start into a register for a loop. Four were read whole: one stores one number, one stores three into consecutive words of a record in a buffer, one stores two into a structure after resolving each texture from a reference, one computes it beside a reciprocal of the texture's size. **So the numbers in the game's data are slots of the heap counted from its start, each the own slot of a texture's view, fixed for the view's life.** That was the lead's taking in `docs/graphics-layer/argument-tables.md` ("not proved by a read of a program's input"); it is read now on the side that writes the input. Which programs read which of these numbers is not read.
  - **Table objects are not the way.** The build of a table object (0x144FD29E0: context, table object) walks the object's layout as a fill does and copies, for each entry, the record of the view **bound in the context's slot** at that moment (read views from the same slots the fills read; written views and constant buffers from theirs; raw memory is turned into a view first, as in the fill). 0x144FD2B50 is its store of one read view's record (the view's record, or the "nothing" record of the entry's kind). It has three callers. The one read whole takes the object from the global table of pairs by an index, calls one function of a table of 62 by that index, which binds what that set holds, then builds; a flag a set and frame keeps it to once. The table of pairs has 62 entries, the table of functions 62. So there are 62 sets, each filled by its own function from what that function binds: sets of the frame and of a pass, not of a material. A streamed texture reaches one only if one of the 62 functions binds it; the other two callers and the 62 functions were not read one by one. One more writer exists: a function that puts one view into one named slot of a table object (0x1400317A0: table object, slot, view), with a single call site, which gives it the view an object keeps; one slot of one set.
  - **What follows for the order of E:** the 11,161 are named by number, so their entries are the pool slots themselves: **E5 (views by number) carries the streamed textures, and comes before table objects.** A table object can hold a streamed texture's record only as a copy of what was bound in a context's slot, and the count says that almost never happens (3). The proof of piece e has nothing to compare at a bind or a fill: it belongs at the pool slot, which is the record the three moments of a view write (first build, rewrite, "nothing"), each of which the layer already hears for streamed textures. The check by class against the host stays as it is.
- **What can stand behind a number (read for E5, 24 Dec; image, the one build; nothing compared in a run).** In short: any read view. The places do not single out streamed textures, and one pool holds every kind.
  - **The pool holds the records of all views.** Its allocator (0x1455AC240) has 28 callers: 17 in the start-up (the views for "nothing" among them); the maker of a texture's read view (0x14501F530); three makers of a buffer's read view (0x144EC5A70, 0x1415E6C70, 0x144EC5BB0); the maker of a texture's written view (0x141647460); three of a buffer's written view (0x1406EB900, 0x145C4D730, 0x145B54C30); one for a view over an address (0x1456AC000); one inside a raw-buffer maker (0x145BDB950) and one that keeps a record in the object itself, not in a view (0x14006DDE2, word +0x38). Texture or buffer is certain for the eight named by kind: one routine (0x142473963 on) walks two lists of views and calls them by the resource's kind word. That the first list is the read views is by the texture's view maker standing in it; that the second is the written views is taken from that, not read in a maker. Every view object keeps its record's address in the same word, so "the number of a view" is formed the same way for all.
  - **The 147 places, by where the view comes from** (the walk back from the subtraction is by window, about 20 instructions; a branch that joins is seen on one side only):

    | the view is | places | certain / by window |
    |---|---|---|
    | the one a resource keeps (the word the rewrite and the destructor also take it from) | 135 | by window; the form itself certain at each |
    | a view from elsewhere: returned by a call, out of a table of views, or kept in a global | 12 | by window |
    | the record a written view or a table object keeps (the other word, +0x38) | 0 | certain for the 147: none subtracts the start from that word |

    The resource's own view is its **read** view, for buffers as for textures: the common destructor (0x144FAFE50) gives back that word's view, and buffers made by the buffer maker are taken through it below. So **no place forms the number of a written view from the object it writes**; a written view could only be among the 12 "from elsewhere" (two read: one is the view of a buffer of words filled the moment before, one comes out of a table of views by an index).
  - **By what the resource is**, as far as the place tells:

    | kind | places | how it is told |
    |---|---|---|
    | a texture | 43 | by window: the other side of a "found, or else" is one of the 12 textures one start-up routine makes (38), or a global that copies them (5) |
    | a texture or other asset found by a reference (the look-up by key, 0x140134770, and three resolvers) | 19 more | by window: the look-up 8, the three other resolvers 11. 18 of the 38 above go through the same look-up, so those 8 are most likely textures; the three other resolvers were not read |
    | a buffer | 9 | by window: a global filled by the buffer maker (0x141D47DA0: a count and an element's size) 7, the buffer of words just filled 1, a view made beside the raw-buffer maker and kept in a global 1 |
    | made by one maker not read (0x140AD0AD0) | 3 | |
    | not told by the place (a register or an argument) | 73 | |
    | a colour or depth target, as such | 0 told | a target is a texture with a read view like any other; no place tells it apart. Not ruled out |

    The 88 places that load the start into a register for a loop are not in this table.
  - **Where the number goes** (first store after the shift, by window): a structure on the stack 34; memory through a register 74 (a buffer of constants or a kept structure: not told); returned to the caller 7; **a global 3**; the rest leave the window. The three in globals are each stored right after the object is made in the same function and kept beside it (one is read at three other places). Some places pack it: 24 or 16 bits beside other bits (two seen), or as a float (six). So a slot's number must stay the game's own; nothing of ours may renumber.
  - **Is a number kept over a view's rewrite? Always, by design.** The rewrite (0x144ECC510) writes the record in place and the view keeps its address, so every number, fresh or kept, names the slot before and after. What a program finds is the slot's content when its list runs. That is point 3's order, and it concerns streamed textures only: for every other view the record is written once, at the view's making, by the CPU.
  - **Is a number kept over a giving back? The game cannot afford it, and nothing read does it; not proved.** Giving back a view (0x144FB0580, from the resource's destructor and the view's) puts the record on the pool's free list at once: **the first four bytes of the record become the list's link**, and the allocator hands the same slot to the next view made (last given back, first taken). Nothing writes "nothing" into a slot that is given back. A program reading the slot after that would read a damaged record or another view's, on the console too. So a number is good exactly as long as its view lives; the three kept in globals stand beside objects kept as long. Not read: whether the game puts off the destruction of a resource until the lists that name it have run (the release 0x144FAF600 itself does not; it has 852 callers), and the 74 stores through a register one by one.
  - **What follows for E5.** (1) The pool is one: a material's draw goes without the host only when **every kind of read view has its entry at its pool slot** (textures of all kinds, buffers with and without a format, the "nothing" views), because the places take the number from whatever resource they are given and at least 9 are buffers. Written views need not be there for the numbers (0 of 135; the 12 are open). (2) For all views but streamed textures the entry is written **by the CPU at the view's making**, as the game writes its record: the same order as the console's, no copy in a list. A slot taken again is simply written again. (3) At a giving back nothing is to be written; the entry before may stay until the slot is taken again, which is more than the console leaves there. (4) The seams are the makers above (eight by kind, the one over an address, the start-up's "nothing"), not the 147 places: nothing has to be heard where a number is computed.
- **The 9,697 "object differs" of `read_views` in seams190 were not differences.** The host answers for a view it made at an address (of no resource object) with object 0 and "not compared" (its source: `view_for_checks`, the placed kind); the layer's judge looked at the object first. It now says "not compared" for these. Whether all 9,697 were of that kind is taken from the first one printed and from the code, not counted; the next run's row says.
- **A cut run is too short for it.** It ends by the guard a second after the world is there. The classes still open (plain texels, 4 KiB tiling among them) are met only in a drive, and a drive with the game's own streaming stays under the guard only once ours is answered with and the pool's pages go back (step 6). So the proof and the takeover cannot be two runs one after the other: the first drives answer with the classes held so far, and each drive holds more.

**7. What depends on the heap of views (the lead's step E), said plainly.** Everything that puts an entry of ours where a program reads it:
- the pool slot's copy in queue order (point 3) writes the heap's buffer: that buffer is the host's until E;
- the fills and the table objects write table slots: the host's until E, made by it at a slot's first use, under its locks;
- the ids of our views mean nothing in the host's tables of textures in use for a list.
**Step 5 as a takeover cannot come before E.** A way round would be a word for the host ("for this resource, this id and this level") built into exactly the part E deletes (entries made lazily, lists of uses, pins); that is extending the host beyond a check, and not proposed.

**The part that can come before E**, each piece used by E as it stands:
1. the views: one a first level (and order of components), made in the bringing round, with their ids, in the book (`graphics-layer/metal`, one native call; no word of the host's beyond the device it gives today);
2. the mirror: for every view of a streamed texture the entry that holds now, changed at the commit of the bringing list; with point 4's row;
3. the proof of point 6 as a compare only (no answering): begun at the bind instead of at the rewrite, by class; with the count that tells whether binds are the way;
4. the two counts of point 2 (mode by format, the limit word);
5. the check in the image that the drop reaches "nothing" through the one function.
With E: the copy into the pool slot, the fills taking the mirror, answering by class, the host's switch and its allocator for the pool off. Step 6 (pages given back) stays tied to the takeover as part 9 says.

**After the lead's E.12 (24 Dec): the form of E changed, and what that changes here.** E no longer walks what a context has bound. An entry is made where a view's record is made and kept **at the record's own slot of the layer's heap**; a fill copies the entry from the source record's slot as the game's fill copies the record. Held against the points above:
- **Point 3 stands, and is now the whole of it.** The entry of a streamed texture's view lives at the view's pool slot of our heap, and it changes there by the copy in the bringing list, behind the blit. That is the one place; "the entry for this view now" is "what our heap holds at the view's slot".
- **The mirror is still needed, for one reason only, and it is keyed by the slot, not by the texture.** The copy behind the blit is made by the GPU, so the bytes of the slot change when the list runs, not when it is committed. A fill is the CPU's and runs while a later list is recorded: read from the heap's bytes it could find the entry before, or bytes the GPU is writing. Written by the CPU at the commit instead, the slot would be found too early by a list committed before the bringing list that reads the slot by a number it computes: the levels it names are not mapped yet for that list. So the slot's bytes are the GPU's to write, and the fill takes a streamed view's entry from the mirror (the entry as of the last committed bringing list), which is what the lead's page means by "C's mirror in front". For every other slot the fill copies the heap's bytes.
- **So that the fill asks no book for the other slots:** the mark the lead keeps beside the heap by slot ("not the layer's", with its reason) gets one more value, "a streamed texture's: take the mirror", set when the layer first notes a view of that slot and cleared when the texture goes. Proposed, the lead's to decide.
- **What changes in the code as built:** `entry_of` is asked by texture today and will be asked by the view's slot; the note of a rewrite has to carry the slot (the place of the record in the view object, less the pool's base, by the record's size: item 2 of the list below, from E). The commit-of-the-round step itself fits as it is: it already changes the entry at the commit of the list that holds the levels and leaves the entry before where the list was not taken. Not changed yet: the slot's place comes with E's heap.
- **Of the list below,** item 3 becomes "the mark by slot and the mirror by slot" (no question for a view that is not marked), and item 7 is answered by E.12's choice A (the host tells of every record; the two stores of "nothing" are heard at the one function either way). The others stand.

**What step 5 deletes when it is whole:** check 1 with patch 0087 and its sample; `streamed_textures_alive`; the counts of `streamed_texture_calls`; the rows of this page; the host's part for streamed textures.

**As built so far (24 Dec; unit tests only, no GPU run, no game run):**
- **The counts (piece a).** `graphics-layer/src/live/streamed_textures_first_named.rs`, and rows in check 1 and in `streamed_texture_calls` (`graphics-layer/README.md`, "Counts for step 5"). The limit word has no count (point 2).
- **The views and the entries (piece d).** Every writing of a view is noted for the bringing thread, also one that brings nothing and the one for "nothing". The thread makes the view from that first level once (`StreamedTextureMaker::view_from`; WinMac patch 0097, ABI 70: one more question of bridge entry 36, answered by the layer's native code) and keeps it with its id until the texture goes. The entry a program is to find (`StreamedTexturesMade::entry_of`) changes when the list of the round has run (at its commit until 7.17): for a view that brought levels, the round whose list holds them; where that list is not taken, or the levels could not be brought, the entry before stands. Row: "from a view's rewrite to the commit of the list with its levels", microseconds in all and the longest. **Nothing reads the entries yet**, and the copy into the pool slot is not recorded, since the heap is not the layer's.
- **What E must give for the rest**, one list:
  1. the heap of views programs read as a buffer of the layer's that a list of the layer's may copy into (handle and the byte place of a slot), so that the entry of a pool slot changes in the bringing list behind the blit;
  2. the pool: its first slot and count read where the game keeps them, and for a view object its slot (the place at view +0x18 less the pool's base, by the record's size), so that the layer finds the slot of a streamed texture's view without a table of its own;
  3. at the fills and at the build of a table object, for each record copied: the view it came from (or its pool slot), and one question to the layer there, "the entry for this view now" (`entry_of`), answered without a lock the bringing thread holds for long; the layer says "not mine" for every other view;
  4. which lists must name a texture of the layer's in use, if any must (residency or use lists of the pass), and the call for it; ours are untracked and stand in heaps the layer makes resident through the host today;
  5. while both heaps stand: the host's entry at the same slot, so that a class is held against the host's texture before it is answered with (point 6);
  6. the number of the last list committed before a moment, for lists of every kind, not only the layer's own: the levels that left go when those have completed (today `finished_up_to` of the lists of their own);
  7. the answer to the open question of the lead's page: whether the host hears of the record for "nothing"; the layer hears it at 0x14555EB70 either way.

## 7.16 Arrays and volumes [header; device = the coordinator's run of a trial on the M6, 24 Dec; host = WinMac's source; counts from seams184]

24 of about 800 streamed textures are not flat: 3 volumes and 21 of layers (2, 3, 8, 16, 32, 48 or 64).

**What Metal's headers give** (this SDK, read 24 Dec):
- The tile is asked by the type of texture: `sparseTileSizeWithTextureType:pixelFormat:sampleCount:sparsePageSize:` answers an `MTLSize`, which has a depth.
- One change of tiles (`MTL4UpdateSparseTextureMappingOperation`) names a region in tiles, a level and **a slice**: "Provide `0` in this member if the texture type is not an array"; "Metal walks the tiles in the region in X, Y, then Z order, assigning the next tile from the heap in increasing order". So layers are mapped a slice at a time, volumes by a region with depth.
- The tail: "When `textureLevel` is equal to the texture's `firstMipmapInTail`, set `origin.y` to `0` and `size.height` to `1`"; `firstMipmapInTail`: "Mapping this mipmap level will map all subsequent mipmap levels."

**What the device answered** [device] (a bounded trial, 36 command buffers, no GPU error, pages of 16 KiB, tier 2; the trial is deleted, its answers are these):
- A placement sparse texture of type 2D array is made, with 3 and with 64 layers of 1024 by 1024, in RGBA8 and in BC1. A change of tiles of one layer gives pages to that layer alone: the bytes written came back whole and the layer without pages read zeros. **The tail is one a layer**, of 1 tile, from level 5 (RGBA8) and from level 3 (BC1); `tailSizeInBytes` is one layer's.
- A volume of 256 by 256 by 64 in RGBA8 is made: tile 64 by 64 by 1, tail from level 3 with 8 tiles. In BC1: tile 256 by 128 by 1, level 0 wants 128 tiles, the tail 32 (more than the trial's heap held; not a refusal).

**How layers lie in the game's memory** [host]: each layer holds its whole chain of levels as a flat texture does (the smallest first), and the layers follow one another, the bytes of one whole flat texture apart; a 2D layout does not weave the layer into the address. Our layout does this now (`tiled_levels.rs` `untile_level_of_a_layer`) and was held against the host's untiler outside the repository: 1,456 layouts of 2, 3, 8 and 64 layers in both tiled modes and every size of element, whole size, distance of layers and the rows of every level of the first, second and last layer equal; four stay as a unit test.

**Built (24 Dec): textures of layers are the flat code with a layer in three places.** The description has a layer count (a fifth word; WinMac patch 0100 passes it on, and has to go in with it); the maker makes a 2D array, counts a level's tiles for all layers and changes them a layer at a time, one layer's tiles after the other's in the run the heap gave; the rows of a level are brought layer by layer; a view shows all layers. A level comes and goes for all layers at once: the host's transcription of the game's functions reads every layer of a new level (one read a layer, the class's distance of layers apart), never one layer alone.
- **Not shown in a run, any of it.** In particular where the layers of a texture that holds a few levels lie. The host reads them at the distance of the whole chain, as a prefix cannot hold them; the layer does the same, and reads a layer only if it ends inside the bytes the game counts for the texture's memory ("NOT BROUGHT: A LAYER THAT LIES PAST THE BYTES THE GAME COUNTS FOR THE TEXTURE" otherwise).
- **A cube is not told apart.** sga has more than one number for a flat kind; the host's source says a cube that holds a few levels lies otherwise (as the image of a smaller texture, face after face). No streamed texture of 6 layers was met in seams184. The row "described: flat with N layers, sga's kind number K" says in the next run which numbers the textures of layers have; a number that belongs to 6 layers alone would have to be refused by a rule from discovery before such a texture is trusted.
- **A level of 64 layers can want more tiles than a heap holds** (256 MiB): then "NOT BROUGHT: more tiles at once than a heap holds", and the view before stays. Not met yet; the sizes of the 21 are not printed by any row so far.
- Check 1 (the host's texture against ours) still reads one layer of each side, so it leaves textures of layers out; they are held at the first use with the rest (7.15).

**The 3 volumes: not built, and why not "plain" yet.** A plain texture with all its levels needs no tiles, but it needs the untiling of a volume, which is another layout than ours: in these tiled modes a volume's blocks are deep (the address weaves x, y and z, and levels are placed slab by slab; the host's source keeps it as a case of its own). That is a second layout to write and to hold against the host's, for three textures whose measures no row has printed. The refusal row now prints them ("NOT OURS: a volume of W by H by D, L levels, sga's format F, layout flags"), and the host's source says a volume is read whole, never level by level. With those three lines from a run it can be said whether one small layout for exactly those (one mode, one element size) is enough. Until then they stay the host's.

## Unproven

- Everything in 7.1 is read in the one build; nothing of it was compared in a run, and in today's runs it cannot be, since those functions are replaced.
- What "made again with no release between" is. Read since (step 3, part 9): the carriers of streamed textures are destroyed in place after the slot's texture took their memory, with no release, and their addresses come again; seams155 saw 1,821 makes at 23 addresses. That this is all of the 46,876 of seams101 is not shown (that run had the host's transcriptions).
- The costs are one run with every check of the layer on; the shares differ without them.

## 7.17 The game draws with our streamed textures (C, 26 Dec; built, nothing of it ran) [image = the one build; host = WinMac's source at 074f216]

- **Key: the record's address.** A streamed texture keeps one view, the view one record for life ([[texture+0x28]+0x18], two new places by discovery). The game hands that address to the host as the place of the view; there the host asks "whose", and for ours keeps our number in the record instead of the memory. Its table slots are copies of the record, so every copy carries the number. [image, one build; not compared in a run]
- **The host makes nothing for ours:** no texture at that memory, no upload, untiling, watching or reading back; its caches of entries never keep ours. WinMac patch 0107, what is new in one file.
- **The entry follows by the CPU, when the list has run, not at its commit.** A CPU write is read at once by lists already on the queue; before the bringing list has run it would show levels without bytes. The bringing thread looks every millisecond while an entry waits (the host has no word for "this list has run").
- **Every slot is found.** The host notes each slot before it asks for its entry, under its stripe's lock (as it does for its mip handles); at a change all noted slots are written again before the layer's call returns. Not covered: an entry the host copied by value into something of its own outside its heaps; I found none for textures, and did not read every draw path.
- **Coarser and given back:** the slots go to the coarser view, or to a view over nothing, first; the tiles are taken after, as work of the queue behind every list committed until then; the texture and its views go one list of ours later. Views live as long as their texture, so an entry never names a freed view. A compute queue of the host's is not ordered by this: not checked whether a list there reads these textures.
- **Refused stays the host's** for the texture's life (the answer to the record is nothing; counted in capitals). Never id 0: a view without an id is answered as nothing. No cap in this mode.
- **Needs** the host's own streaming off (`WINMAC_MIPS_ON_CARD=0`): with it on the game's functions that write views do not run.
- **Ends** when the layer's heap of views is what programs read: it takes the same `entry_of`.

### 7.17a Five points closed on the way (C, 26 Dec; reading and unit tests, nothing ran)

1. **Memory, in figures (GiB; seams141's last line "by kind", 8.1).** What stood beside the host's textures then: buffers 6.96 (the game's pool, three allocations the host makes into buffers, wired), wraps 5.99, buffers in heaps 0.50, targets 0.44 + 0.68: **14.57 without any texture of a streamed kind.** The host's textures were 12.06 (5.6 shown, 5.5 no slot showed and it had not let go, the rest its estimate). Ours in their place: the levels shown, once, in whole tiles: about 1.7 at the most by the census (7.8), 2.5 by the game's own count in seams140, 6.2 if the game filled its whole budget. So **16.3 to 17.1, at the very worst 20.8, of 25.0**; seams141 had 26.6. The pool stays wired as it is: we make no buffer over it and need none, but the host's buffer over it stays while the GPU reads other things there (8.3), so 8.2's "pages given back" is not counted on here and step 6 keeps its condition. Which textures the CPU reads is 8.5 (read: no CPU reader takes a slot texture's memory; the loaded ones stay).
   - **The bound, built:** no heap of tiles (256 MiB) is asked for unless the device's allocated bytes plus the heap leave an eighth of the recommended working set free (`DeviceMemory::has_room_for`; with 25.0 that is 21.9). Then the levels are not brought, the book is turned back, the coarser view stays, and the next view the game writes from such a level asks again. The same for a staging or a heap the device does not give. Not built: asking again by ourselves when room returns; the first levels of a texture refused show nothing until the game writes its view again.
2. **The queues.** [host's bridge, `mtl4-cmd-state.h`, `mtl4-fx.h`] One Metal 4 queue takes every list of the game's, of the host's and of ours. A second one is made for showing: it takes the finished picture, the interpolated frame and the drawable, and waits for the first by the shared event. No list there reads a streamed texture. So the order of the one queue is the order.
3. **A slot with a write of the GPU's own order waiting** takes a new entry behind that write. Now the host waits for the slot to be free of it (200 ms at most, it lands with the next submission) and then writes at once, so the tiles go after the write as for every other slot. Past the bound the entry goes behind and an error line is written: then, and only then, a list could read the entry before after its tiles left. With the host's own streaming off such writes come only from buffers' slots being forgotten.
4. **No asking every millisecond.** While an entry waits for its list the bringing thread waits on the event the queue signals behind each commit (the host's, bounded by 50 ms; WinMac patch 0112), and looks once when it fires.
5. **A view over nothing is of float type, and that is right:** the nineteen formats with a line (`translation/streamed_formats.rs`) are float, normalised or compressed; none is of whole numbers.

## 7.18 The module whole: every texture with bytes of the game's memory (C, 26 Dec; built, nothing of it ran) [image = the one build; host = WinMac's source at 97a38f2; layouts compared outside the repository]

**What a texture's bytes lie in, read where the game decides it.** `texture_describe` writes the word of the layout into the console's description from two bytes of sga's own: the flags and the mode. A bit of the flags leaves rows standing where the mode says rows; another bit makes the large blocks; one value of the mode leaves the choice to the console's library. The four places are rules of discovery (`texture_description_mode`, `texture_mode_left_to_the_library`, `texture_layout_mark_of_a_mode`, `texture_layout_of_large_blocks`). The console's numbers of the modes themselves are written down (`TiledMode::of_the_consoles_number`, `VolumeMode::of_the_consoles_number`).

**Layouts.** Rows; blocks of 256 B, 4 KiB and 64 KiB in both orders; volumes in thick blocks of 4 KiB and 64 KiB (`resources/tiled_levels.rs`, `tiled_volume.rs`, `levels_in_rows.rs`). Held against the host's implementation outside the repository: 94,276 layouts of volumes, 23,478 of rows, 11,256 of flat blocks, 0 different. Not built and counted where met: the modes that mix the bits another way, more than one sample a texel. Taken and not read: what the console's library chooses for a volume (blocks of 4 KiB). No volume and no texture of rows of the game's was untiled by either side in a run.

**Formats.** A line for each of the 63 formats of the console's list that Metal holds with the same element, and the 9 it does not hold by name (`translation/streamed_formats.rs`); the rest of the list has no kind of number, is depth or is video. Written down from the two published lists.

**Whole at its making.** The 10,464 "placed at once in given memory" (159 alive at most) and the textures made with only an address have all their levels in memory when their view is built. The game builds that view in one function (`texture_view_build`), right behind the making. The layer hears it: a texture whose memory the GPU does not write is named, noted from its first level and brought by the same thread as a streamed one, all levels at once. One difference is kept apart: the function that decides the streamed requests (`streamed_requests_decide`) builds views too, for carriers whose memory is not filled yet; inside it no texture is taken as whole. Where that function is not heard, none is taken at all and a row says so.

**A texture made where one stood** that nobody gave back replaces it (a row counts them); the one before is let go when no list names it.

**No room.** Levels the device had no room for are kept in a list and asked again, coarsest first, when a heap or a texture is let go and once a second; a texture whose first levels were refused does not wait for the game to rewrite its view.

**The maker.** The layer's own native library (`metal4/native/library_streamed_textures.{h,m}`, entries 48 to 55: measures of tiles, a streamed texture, a heap of tiles, a change of tiles under the lock of the commits, a view from a level, a staging, the device's memory, a view let go). The maker holds what it made and gives it back with `give_back`; a view goes back through its own entry. One bounded GPU case is written and not run: a volume of 8 by 8 by 4 with two levels, filled from a staging, read back, and viewed from its second level (`metal4/tests/gpu_library.rs`). It also answers what Apple's header leaves open, a view of a volume from a level.

**What went.** The mode beside the host's with its cap; the check against the host's levels and the census of the alive with their switches, rows and rules; in the host (patch 0114) its maker for our textures and the bridge's entry 36, the check's services, and every road from a read view of placed memory to its own texture, upload and untiling. Which slot shows a texture of ours is the matter of the layer's own heap of views, which asks `texture_of_the_record` at every record.

**What stands against "whole".**
- The host's upload and untiling stand in its source: textures on resource objects that copies fill still pass through them.
- A write of the CPU into a whole texture's memory after its view is built is not heard. The writers have to be found by reading the game.
- The start of the layer does not hand the library to `streamed_textures_of_the_layer::turn_on` yet; with patch 0114 the host hands nothing.
- Integer formats shown by the null view of a heap, and elements of 12 bytes in a tiled layout, are not settled.

## 7.19 Who writes a whole texture's memory with the CPU after its view is built (C, 26 Dec; reading of the one build and unit tests, nothing ran) [image]

**What sga offers the CPU.** Two ways into a resource's bytes, and no third was found in sga:
- **A lock.** One function opens every lock (`resource_lock_open`; 24 places call it, 21 by call and 3 by jump, in 17 functions) and one ends it (`resource_lock_end`). For a texture the opening asks the texture's object for the bytes and has no other branch: a texture without an object cannot be locked, the call would go through nothing.
- **A copy** between two resources, which names objects on both sides and is heard already.

**What a whole texture of ours is.** Readable, nothing on the GPU writes it, made as "only an address" or "placed at once in given memory", its view built by `texture_view_build`.
- **Only an address** (101,869 made in the drive seams171): it has no object, so neither a lock nor a copy can name it. The function that decides tracking gives no tracking number to a texture whose only word of use is "readable", and without one, with bytes handed in, the maker stores the address and no object.
- **Where their bytes come from.** The common maker has 93 calls. Of those that say only "readable", all but five hand in pixels, which sga copies into memory it takes itself: the caller never holds the texture's memory. The five that hand in memory: the deciding of the streamed requests, twice (carriers, heard apart); and three loaders that read a file into the memory first and make the texture after. The constructor of a loaded texture hands in the memory its resource came with.
- **Placed at once in given memory** (8,413 made in seams171, almost all at an address where one stood before: resources coming and going): it has an object, so a lock can name it. This is the case the layer now hears.

**What is built.** `live/locks_for_the_cpu.rs` hears both functions. At the end of a lock of a texture of the layer's, after the game's own end, the levels the layer holds of it are noted again and brought into the tiles they have (`the_cpu_may_have_written`; the book's `bytes_changed`). Whether the lock was for reading is not read, so a reading lock costs a bringing. Every lock is counted by whose its resource is; a texture as the GPU keeps one that nothing on the GPU writes and the layer has not is counted in capitals. For the layer's textures opened and ended are counted apart, which would show an end the game makes without its function.

**What reading does not exclude.** Code of the game outside sga that takes the address out of a texture (its memory field) and writes there. Readers of that kind are known (the host had to serve them when it took the memory away: the fills of views the CPU samples, the wind's read-backs, a colour ramp, rows of numbers an object keeps in a texture); they read, and ours leaves the game's memory as it is, so they are untouched. A writer of that kind was not found and cannot be excluded by a search of this size. The streaming's own writes are the ones heard at the swap-in and the drop.

## 7.20 Textures placed in memory that nothing on the GPU writes: which there are, who makes them (C, 26 Dec; reading of the one build and unit tests, nothing ran) [image]

What the pages called "textures only copies fill". In the drive seams171 they are the row "placed in memory given or taken by sga, no work of the GPU said": 317 made, 243 given back. The name was a guess; this is what the code says.

**What they are.** The common maker is called with the words "readable" and "the CPU has a copy" together (10 of its 93 calls, in 8 functions). With two words of use the texture gets a tracking number, and the maker takes its third way: the texture is placed by the device in memory, has an object, and keeps **no address** of its memory. So a lock and a copy can name it, and nothing else of sga's reaches its bytes.

**Three kinds, by what is handed in at the making:**

| Handed in | Calls | Where the bytes are | Whose now |
|---|---|---|---|
| Memory (and its size) | 3, of one shape: an object asks the address and the count of bytes it holds, makes the texture in them and keeps the texture (what the objects are was not read) | in that memory from the making on, in the layout the description says | **the layer's**: the memory is heard at the making and the texture is whole at its view, as one placed at once |
| Pixels | 1 with pixels of its own object; 1 that passes on what its caller handed it | sga takes memory itself and copies the pixels in before it places the texture | nobody's: where that memory is, only the device was told |
| Nothing | 4, in 2 functions (one keeps three textures in a row), and 1 with an empty description of bytes | empty until a lock or a copy | nobody's |

How many of the 317 are of each kind no report says: the census had one row for all three.

**Built.** The rule `texture_given_memory` (0x10 in the one build, witnessed where the maker takes the memory to place the texture in). At the making of a texture nothing on the GPU writes, placed, with memory handed in, the layer keeps the address (`a_texture_was_made`), and from the building of its view it is a whole texture like the others: described and untiled from that memory, brought again at the end of a lock (7.19), forgotten when it is given back or another is made where it stood. The other two kinds are counted at their making in capitals, and their views by "view built: of a texture without memory the layer knows".

**Not built, and what each needs.**
- *Pixels handed in, nothing handed in* (26 Dec, built on the layer's side, not yet told): the address of the memory sga took is the second argument of the device's method that makes a placed resource, and the object comes back through its last argument, which the maker points at the texture's word for its object. Whoever answers that method tells `streamed_textures_of_the_layer::the_device_placed` (object, address) on the thread of the call; at the end of the texture's making the layer takes what was placed last on the thread and, if the object is the texture's, keeps the address as it does for memory handed in. Until the method tells, these stay nobody's and are counted in capitals. Read in the one build and not run: before it asks the device, the maker moves an address that lies in one range of the game's memory into another range of the same length (three words the game sets up at its start, either from two addresses it was given or by taking two pieces of memory itself). The address told is the one the device is asked, so the book of the game's memory must hold that range for the bytes to be found; if it does not, the levels are refused by name.
- *A copy on the GPU into or out of a texture of these* (built 26 Dec, unit tests, nothing ran): asked of the one place that answers the texture of an object (`graphics-layer/src/live/textures_of_the_game.rs`). A texture whole from its view is refused there only until a committed list has brought all its levels; from then on the streamed textures say it stands, with the texture itself (`it_stands_once_brought`), until the game gives it back. A copy that names it before waits in the game's call for the bringing thread, at most 250 ms (not measured), and is then refused by name and counted in capitals. Why it matters, measured: the drive seams202 has 624 copies out of plain memory of the CPU and 1,420 copies between two formats whose target is a block format (numbers 71, 77, 78, 99), which only a texture nothing on the GPU writes can be. Open: the end of a lock brings such a texture again from the game's memory, which a copy on the GPU did not reach here as it does on the console; whether the game locks a texture it also copies into was not read.
- *What the book lets go waits for the game's lists* (26 Dec): levels that left and textures given back went when the layer's own lists had run. A list of the game's recorded before may name them too (an entry a program reads, a side of a copy), so they are now held until the game's lists recorded by then have run (`streamed_textures_of_the_layer/held_for_the_games_lists.rs`).
- The maker of target textures does not cover them: it makes flat colour targets without block formats and refuses a texture nothing on the GPU writes.

## 8. The run with the game's own streaming (seams141), and what ours must cost [log] [WinMac] [image]

seams141 was seams140 with `WINMAC_MIPS_ON_CARD=0` and nothing else changed. It failed: 27.5 to 28.5 GiB allocated of a working set of 25.0, GPU errors, frames of seconds. It is not repeated. The decision of 7.2 point 2 (run with the switch off) is taken back by the coordinator: **the switch stays on until the streamed textures are ours and goes off in that same step.** Sources below: the two logs `bench-logs/seams141-games-own-streaming.log` and `seams140-written-views.log` in the recorder's folder; WinMac's source; the game's image for 8.3. Nothing here was compared in a run of ours.

### 8.1 Where the 27.5 GiB went

The host's last line "by kind" of each run, GiB:

| kind | seams140 (on) | seams141 (off) | difference |
|---|---|---|---|
| textures in heaps | 1.94 | 12.06 | +10.1 |
| buffers | 0.87 | 6.96 | +6.1 |
| wraps of game memory | 7.07 | 5.99 | -1.1 |
| buffers in heaps | 2.16 | 0.50 | -1.7 |
| targets in heaps, textures alone | 0.44, 0.68 | 0.44, 0.68 | 0 |
| sum | 13.2 | 26.6 | +13.4 |

- **The 6.96 GiB of buffers is the game's pool:** the frame summary of the same moment says `physical=3 physical_mib=7131`, three allocations, 7,131 MiB, made into Metal buffers and so wired. With the switch on that number is 57 allocations and 2,655 MiB.
- **The 12.06 GiB of textures in heaps is two things**, by the host's own count a little earlier (frame 1080; its estimates): 5.6 GiB of textures some slot shows, and **5.5 GiB of textures no slot shows any more that it had not let go** (18,548 of them old enough to go). The host lets a texture go by its age and a ceiling of its own, and fell behind.

So the doubling is the larger part and not the whole: there were three copies, not two. Pool 7.0, the host's textures in use 5.6, the host's textures out of use and not released 5.5. The third is the fault of a lifecycle by guess, which point 3 of the user's four rules out for ours: a texture of ours goes at the game's word and the last list, so that part does not exist. The first two are what ours must not repeat.

Not explained: why the textures in use were 5.6 GiB when with the switch on the game's own count of its pool stands at 2.5 GB of a budget of 6.2 (seams140, same road). Either the game streams more when its own code runs, or the host's estimate counts whole textures where levels are loaded. seams141 has no line of the game's count. `streamed_textures_alive` gives the game's side of it in a run with the switch on.

### 8.2 The game's pool is where the bytes pass through

What ours has to be from the first day:
- **Never made a buffer of the GPU's for a streamed texture.** Ours untiles from the CPU's view of the pool into staging of ours and blits from there (7.3); nothing of ours reads the pool on the GPU. What else in the pool the GPU reads is 8.3.
- **After the blit the pages cost nothing:** given back to the system while the game believes it owns them. Pages the game writes at the next load come back by themselves, empty, and the load fills them.
- **Who gives them back.** The pool is the host's memory (it stands for the console's physical pages), so this is one request to the host: "the contents of these pages are not needed". It is a new dependency on the host and ends when the pager is ours. Not built; to be said in the README when it is.

### 8.3 Does the game read a level again from its pool?

- **A move of memory: no.** [WinMac, its transcription of the residency update; not read by me in the image] A whole set gets a fresh range at every change, finer or coarser, and **all its levels are read from disk again** into that range ("a drop to a coarser whole set: one read of the set into a new whole range"). Nothing is copied from the old range. In place, the range stays for the texture's life, pages are committed for the levels that come and given up for those that go; the kept levels are not touched.
  - For ours that has a price in way A: at a whole-set change the game reads levels our texture already holds. We blit only the new ones; the rest of the read is waste until the read is ours (way B).
  - It also means that after the blit no code of the game needs the old bytes for streaming itself.
- **A copy to a smaller level set: no**, same source: it is a read.
- **The CPU: yes, a few readers.** WinMac had to give each of them bytes because with its switch the bytes are not in memory, so its list is the list of readers it met: eight fills of views the CPU samples, a read of level 0 for a block cache, read-backs of levels for wind, rows of dwords an object keeps in a texture's memory, a colour ramp sampled on the CPU, and one texture found by its name. Some go through an item that copies from the GPU on the console, some take the address of the texture's memory.
  - **Consequence:** pages may be given back only for textures no CPU reader takes. Which textures those are (by a mark in the description, by class, or by the reader's own lists) is **not read**; it is the first thing to read before 8.2 is built. Until then the safe form is: give back nothing, and say what that costs (the pool stays resident, not wired).
- **Other things than levels in the pool.** [image] The budget is set beside nine budgets of kinds (`0x1424796a0`): the whole 6,236 MB (the other configuration 3,977), the kinds 1,855, 246, 200, 80, 100, 64, 8, 64 and 1 MB, together 2,618. Which kind is what was not read. [log] With the switch on, the allocator that stands for the pool had 1.6 GB in use and 3.1 GB committed while the textures' levels were not in it at all: so about that much of the pool is other things (the geometry the game streams is the likely part; not read). Those pages are not ours to give back and some are read by the GPU.
- **How large.** [image] The game asks for a pool of the size its start-up computes and a window of addresses four times as large (`0x145c4ceb0` calls the pager's start with the pool and four times the pool); two windows of addresses are reserved, one for the CPU and one for the GPU, and the pool's pages are of 64 KiB. [log] In seams141 it was 7,131 MiB in three allocations.

### 8.4 The peak

Ours: for each streamed texture alive, the levels it shows, once (pages of the pool of ours, in whole tiles); plus in flight: the staging between untile and blit, and the pool's pages between the read and the giving back.

- Against today (14.4 GiB allocated, of it 1.9 GiB textures in heaps): ours replaces the streamed part of the 1.9. By the game's own count the levels can be no more than its budget, 6.2 GB with everything else in the pool, and stood at 2.5 GB in seams140. So the peak is today's 14.4 less the streamed part of 1.9 plus between about 1 and, at the worst, 6 GiB: **13 to 19 GiB, under the 25.0**, on the condition of 8.2. Without 8.2 the pool's 7 GiB resident comes on top and it does not fit.
- In flight is not measured. A mark from seams133: 3.0 to 3.4 GB untiled in 77 s is 44 MB a second; staging freed when its blit has run is then tens of MB, not GB.
- What narrows this to a number: the row "bytes of the pieces shown at most" of `streamed_textures_alive` over one drive (switch on), and the count of textures a CPU reader takes.

### Unproven

- 8.3's first two points rest on WinMac's transcription, not on my reading of the game's function.
- Which kind of the nine budgets is what; what else lies in the pool. (Which textures the CPU reads: 8.5.)
- Why seams141's textures in use were more than twice the game's count of seams140.
- That pages given back under the game cost nothing on this system when the host's memory for them is shared with a second mapping (the GPU's window): depends on how the host makes the pool; not read.

### 8.5 Which textures the CPU reads, and by what the layer can know them [WinMac] [image, in part]

Read in WinMac's replacements and the tables of the game they name; the game's readers themselves only as far as said. There are two populations, and the readers divide by them.

**Textures with a slot (the streamed ones of part 7; their levels come through the swap-in).** One reader, the texture found by its name. It does not read the pool: the game copies the texture on the GPU into an item's buffer and reads that three frames later. For ours that is a copy from the texture of ours, asked by the game's own call. **No reader of the CPU takes the address of a slot texture's levels.**
- How far that is known: not from reading every user of the memory field. It rests on WinMac's switch: with it, the memory field of such a texture holds a handle with bit 62 set, which is no address; code of the game that read through it would fault. Every drive of ours and of WinMac's runs with the switch on, and the readers WinMac had to answer are the ones listed here. So it holds for what those drives reached, not for code they did not reach.
- **So the pages of a slot texture's levels can go back after the blit, and the mark is the game's own: the texture stands in the table of slots and its bytes came through the swap-in.** No list of names.

**Loaded textures (placed whole with their resource by the constructor for loaded textures; no slot, no swap-in).** All the other readers take these:
- through a copy on the GPU, asked by a call: level 0 for the block cache, and the levels for wind;
- **at the address of their memory, on the CPU:** the eight fills (each takes one texture from a global of the game or a getter without arguments, once, and keeps the address in a view the CPU samples from then on); the colour ramp (asks for the address at every sample); the rows of dwords (the first texture of an archetype's drawable with memory and a view of its own, once per object).
- **A mark: none found.** The fills name their textures by globals, the rows by whichever drawable has such an object, the ramp by its caller (not read). Nothing in the description of a texture was found that says "the CPU reads me"; the readers do not test one. A fill keeps the address for the rest of the run, so even "after its last read" is never.
- **So the pages of loaded textures stay**, all of them, unless a mark is found by reading the three readers' callers. Whether their memory is in the pool at all, and how much it is, is not read; the rows of `streamed_textures_alive` do not count them (they have no slot).

What this makes of 8.2: the giving back is for slot textures only, and for them it needs no exception. The condition of 8.4 (the pool's pages given back) is met for the part of the pool that is levels of slot textures; loaded textures and the other kinds of 8.3 stay resident, and are not wired by ours.

Unproven here: that no code the drives did not reach reads a slot texture's memory; the callers of the colour ramp; where loaded textures' memory lies.

# Part 9: steps for the streamed textures (C, 26 Dec 2026; a list, no code)

Each step is delivered and checked by itself. "Tables" says what it needs of the argument tables being ours (`docs/graphics-layer/argument-tables.md`).

**The constraint the order comes from.** The three calls of the game an entry changes at (7.3) and the swap-in are among the ten functions the host replaces while its switch is on. A seam on them is on code nobody calls, and a whole drive with the switch off does not fit in memory (seams141). So nothing that listens to the game can be compared in a whole drive before the step that takes over. What can be: a run cut short. In seams141 the host's textures stood at 259 MiB up to frame 660; the menu and the first scene run with the switch off. **Decided:** such runs are allowed for steps 3 and 4. They end by themselves at a frame number well before the drive, and at once if the device's allocated bytes pass 18 GiB, by the game's ordinary way of closing and never by a kill; one a delivery; the coordinator starts them.

1. **The pool and a texture's life, Metal side** (`graphics-layer/metal`). The device's measures asked at start; heaps of tiles in steps; a texture made from a class's description, sparse or plain by 7.8's limit; pages for a level and its tail given and taken; the views by first level, made once. Check: a bounded GPU test of the layer's own (what the trial showed, now through the layer's code). Tables: nothing. Game: nothing.
2. **The untile.** The two tiled modes into rows in staging of ours. Check: tests on made-up bytes; against the game's bytes only in step 4. Tables: nothing.
3. **The game's calls, found.** *(Built 24 Dec, `graphics-layer/src/live/streamed_texture_calls.rs`, not yet in a run. The "nothing" record is heard at the entry of the function that writes it, 0x14555EB70 in the one build, by the question it asks itself: the texture's count of bytes is zero; its two stores follow with no call. The first build is the constructor of every texture's view and no seam. After seams155 the make, 0x145204D60, is not heard either: it is one of two places that make a record's textures, and what they make is the slot's texture only the first time and a carrier afterwards. 0x1443C4850 (record, request) takes it in: it stores the slot's first texture, or has the slot's texture take memory (+0x18), the host's object (+0x20) and the count of bytes (+0x8) from the carrier through 0x145454CA0, which then destroys the carrier in place (0x144FAFE50 and the free), not through the release 0x144FB0460. The layer follows the slot's texture, heard around 0x1443C4850. After seams158 (519 take-ins, the slot held its texture at every one): the slot's texture is made earlier, by 0x1400E9BE0 (record, count), which takes a hold on a record; for a record without a slot it takes one from the free list (0x1455CC180), makes a texture from the class's description alone (0x14501F1A0, its only caller) and stores it at slot +0x0 (0x1400E9C67), inline; nine callers. Other writers of slot +0x0: the take-in's three stores for an empty slot (0x1443C48D3, 0x1443C493E, 0x1443C4B7A; the second road that takes a slot, 0x1443C51B6, makes no texture; none ran), and the give-up's clearing (0x14516B5E5). The table's pointer is stored once (0x143BDDD38). Searched: qword stores within 0x70 bytes after each of the 55 references to the pointer. **The rule:** a streamed texture becomes known at the first take-in or swap-in that names it; one never filled (221 of 715 in seams158) is not ours, nor is its release. The release of a slot's texture is two moments: 0x14516B5D0 takes it out of the slot and returns it, and the ordinary release follows when its last holder lets go. Beside the counts each texture in the tables is held against the first level last heard for it.)* Discovery rules for the view's first build, its rewrite, the copy of "nothing", the swap-in and the release of a slot's texture. Check: `seams check` in the one build; a count of the calls in a run cut short, held against the census (rewrites of views against changes of pieces shown). Tables: nothing. Needs the switch off for the cut run.
4. **A texture of ours beside the host's, nothing reads it.** At the game's calls the layer makes its texture, maps, untiles, blits, lets go at the game's release and the last list. Check, in a run cut short: every level of ours read back and held against the game's bytes untiled on the CPU; made once and never again (count against the census); memory by kind. Tables: nothing. Needs a place in the queue for a list of ours outside a list of the game's (7.4), asked of the host. **Built (7.11, 7.12):** the place in the queue (patch 0080), the texture, tiles, staging, blit and letting go (patch 0086), the check against the host's texture (patch 0087); not yet in a run.
5. **The takeover.** Entries of streamed textures in tables of ours name views of ours; the host is never asked for these textures; the host's switch and its allocator for the pool go off in this step. Tables: **all of it**: the entries programs read are ours; for the slots programs read by a number at run time, the entry changes in the queue's order behind the blit (section 2 of the lead's page); for levels leaving, the number of the last list in submission order. By the lead's reading (7.3) that is one slot a view to change, the view's own in the pool at the low end of the heap of views, behind the blit in queue order, plus the copies of it in tables made afterwards; the levels leaving stay until the last list from before the change has run. The wording is agreed with the lead when the step comes. Check: a whole drive; pictures; the census; memory by kind against 14.4 GiB. Without step 6 the pool stays resident (not wired), so this step may need step 6 in the same delivery to fit; the cut run of step 4 says how much.
6. **The pool's pages given back** after the blit, for slot textures only (8.5). One request to the host (patch 0068, ABI 62), which ends when the pager is ours. Check: resident memory of the pool before and after in a drive. Tables: nothing by itself, but it has no meaning before step 5. **Condition (the lead's trial):** pages given back with the system's call did not leave the footprint while a buffer of the GPU's stood over them, and the GPU went on seeing their bytes. So the pages of the pool that are to go back must be under no buffer at all, neither ours nor the host's: the host must not make a buffer over the part of the pool that holds levels of slot textures, and where the GPU reads other things of the pool (8.3) those must lie apart from them, page by page. Whether they do is not read; it decides whether this step can be built.
7. **The copy the game asks from a streamed texture** (the one read by name, 8.5): the game's copy on the GPU takes a texture of ours as its source. Check: its count and the bytes of the item. Tables: nothing; with step 5 or straight after, since until then the reader gets nothing and asks again.
8. **Deletions.** `streamed_textures_alive` when 7.8's numbers are confirmed after step 5; the host's part for streamed textures is unused from step 5.
9. **Later, not in this list's order:** the read being ours (way B), which ends the reading of levels a texture already holds (8.3); a plain texture for the coarsest piece if the tail's price (7.8) is to be had back.

Not known and deciding: for step 5, see its page (7.15): the takeover cannot come before the lead's step E, the views, the mirror and the proof at the first use can; whether a streamed texture is ever in a slot of read views at a fill (seams190 heard one bind method of five: 7.15 point 6); for step 6, its condition.

# Part 10: module 7's trial, one pack converted ahead of time (C, 26 Dec 2026; measured on the M6, no game running, nothing on the GPU)

The program is `graphics-layer/converted_packs_trial` (a crate of its own; it needs no game). One run of each line, load average 3.5 to 4.4, so not a Mac at rest. The pack is `data/ttdb/peds/peds_loose.ttpf`, read only; everything written lay in `local/code-analysis/converted_packs_trial` of the worktree (1.9 GB, in no git; deleted after the runs, the `convert` command makes it again in five seconds).

**What "converted" is here.** Every piece of the pack unpacked (zlib, BCPack) and written at its unpacked place into one file, still in the console's tiled order. The game asks for ranges of exactly these bytes, so a request becomes one plain read with nothing to unpack. This needs none of the game's tables. The untile stays at run time: 4,080 MB/s on one hand with the layer's own code, written without care for speed.

**Rows instead of tiled bytes** (what the library uploads without an untile) need to know which pages are which texture. That stands only in the running game's tables, so only the 132 textures of this pack that an old list names were written as rows: 10.0 MB tiled, 9.8 MB as rows, 10.7 MB with each texture at a multiple of 16 KiB. So rows save no space and cost the catalogue; they save the untile, which is small. Not worth building before the catalogue is read from the game's data without the game.

## a. Sizes

| Form | This pack | Against the pack | All 57 packs if they behave like this one (61.9 GB packed, 151.6 GB unpacked; the unpacked sum is counted, the rest is this pack's ratio) |
|---|---|---|---|
| the pack as it is (zlib 106.2 MB, BCPack 24.9 MB) | 135.7 MB | 1 | 61.9 GB |
| unpacked, as it is | 409.6 MB | 3.02 | 151.6 GB |
| unpacked, packed again with LZ4 | 167.1 MB | 1.23 | about 62 GB |
| unpacked, packed again with LZBitmap | 147.1 MB | 1.08 | about 54 GB |
| unpacked, packed again with LZFSE | 138.0 MB | 1.02 | about 51 GB |

The three fast formats are the ones Metal's file loading reads by itself. Packed in pieces of 4 MiB, each piece unpacked again and held against what went in. If the originals stay beside the converted files, as the to-do list asks, the converted size is all extra disk. Free on this disk now: 137 GB.

## b. Time until the unpacked bytes stand in memory (409.6 MB, the whole pack)

| Way | Wall time | Unpacked MB/s | Time of all hands |
|---|---|---|---|
| today: read past the cache, unpack, 1 hand | 0.83 s | 496 | reading 0.02 s, unpacking 0.81 s |
| today, 6 hands | 0.16 s | 2,519 | reading 0.02 s, unpacking 0.95 s |
| today, 12 hands | 0.11 s | 3,644 | reading 0.05 s, unpacking 1.26 s |
| converted, unpacked as it is: pread past the cache, pieces of 8 MiB, 1 hand | 0.061 s | 6,583 | 0.06 s |
| converted and packed again (not run end to end; from the parts): the read is 0.34 to 0.41 of the bytes, then one hand unpacks | | LZ4 7,220 to 7,599, LZBitmap 6,005 to 6,311, LZFSE 2,465 to 2,646 a hand | |

Today nearly all of the time is unpacking, as the earlier logs said; the disk is 2 to 4 % of it. BCPack is 8 % of this pack's bytes. "Today" here unpacks zlib with Apple's library, which B measured about a fifth slower than the host's own, so the host's real number is somewhat better than this line. One hand reading the converted file is 13 times one hand today and 2.6 times six hands today, and uses a fifteenth of the processor time.

## c. Read paths, the converted file read from the disk (not from the cache)

| Path | 48 pieces of 8 MiB (402.7 MB) | 391 pieces of 256 KiB, every fourth of the file (102.5 MB) | Remarks |
|---|---|---|---|
| pread with F_NOCACHE, 1 hand | 6,583 MB/s | 2,196 MB/s (0.12 ms a read) | straight into the memory given; leaves nothing in the cache |
| pread with F_NOCACHE, 4 hands | 6,979 MB/s | 6,072 MB/s | |
| dispatch_io | 5,764 MB/s | 1,478 MB/s | one copy more (its handler gets memory of its own); it read through the cache although F_NOCACHE was set on its file, and filled it |
| mmap, copied out | 3,749 MB/s | 930 MB/s on 1 hand, 2,061 on 4 | through the cache; a second read of the same pages is 18,000 to 39,000 MB/s |
| Metal's file loading (one concurrent MTLIOCommandQueue, loadBytes) | 6,366 MB/s | 4,726 MB/s | run afterwards with the coordinator's word; it reads through the cache and fills it (98 % of the file after the first run; a second read 25,000 to 29,000 MB/s) |

Whether a file was in the cache was asked of the system before each run (mincore): 0 % for every line above.

**What this says for the decision.** pread past the cache on a few hands is as fast as the disk and the simplest; nothing here speaks for dispatch_io or mmap. Metal's file loading is as fast as pread on large pieces and between one and four hands of pread on small ones, without threads of ours; it could load straight into a buffer or texture, which pread cannot, and it is the only path here that unpacks LZ4 and the others by itself. The choice that costs disk is between unpacked as it is (152 GB, no processor time at all) and packed again with LZ4 (about the size of the packs today, one hand unpacks 15 times as fast as one hand does today). Both remove BCPack and zlib from play. One pack was converted; the other 56 may pack differently (BCPack is 11 % of the dump and 8 % here).

**Not done:** a run of the game with converted files (the reader would take a request for unpacked bytes from the converted file where one exists, else from the pack: the one seam, not built); the catalogue of textures without the game; any untile ahead of time beyond the 132 listed.

