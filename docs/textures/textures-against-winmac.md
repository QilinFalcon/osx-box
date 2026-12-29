# Streamed textures: WinMac against ours

25 December 2026. Read: WinMac upstream `7f643b4` (25 Dec, launcher 0.1.16), our `seams` at `27571d1e`, `winmac-strip` at `1fe600d`, the one game image. Measured: runs 60, 61 and 62 of ours, and an old log of WinMac runs up to 13 Dec. WinMac is GPL: facts, names and places only.

Marks: **measured**, **read** (in source or in the game's code), **guessed**.

## The answer

- **No proven single cause was found for WinMac looking better.** There is no drive of today's WinMac with the same recorder, so nothing compares the two like for like.
- **Most of the delay in ours is in the game's own chain, and WinMac keeps that chain.** From the engine's asking to the picture takes 353 ms in the middle and 1,081 at nine of ten in run 61 at speed. About 210 and 850 or more of that is the game waiting for its own frames, its own line and its own locks. The disk takes 5 and 22.
- **Because these waits count in frames, a slower frame rate makes every texture later.** This is the likeliest link to what the user sees, if today's WinMac runs faster on the same road. That is not measured.
- **What is ours alone is about 45 ms in the middle and 90 at nine of ten**, after the engine has switched. WinMac puts the upload in front of the frame's own lists instead.
- **Draw distance:** WinMac's launcher holds it at 0.7 of the game's; ours has run at the game's 1.0 since run 57. The setting goes against the user's impression, so a shorter view in ours has another cause, or the impression is from before run 57.

## One texture, step by step

Times are ours, ms, middle / nine of ten, **measured**. Run 61: seconds 88-115 and 255-280, a frame about 61 ms. Run 62: seconds 45-75 and 190-215, a frame about 50 ms. The drives differ. Middles of steps do not add up to the middle of the whole.

| # | Step | WinMac | Ours | Run 61 | Run 62 |
|---|---|---|---|---|---|
| 1 | The engine wants a finer level | the game's; the world detail scale held at 0.7 | the game's, at 1.0 | see "Not explained" | |
| 2 | It makes a batch: one a frame, at most 128 textures that have no level or grow as a whole set, 512 entries, 1,024 pages of 64 KiB | the game's | the game's | | |
| 3 | The batch waits to be let through to the disk (tick 0x144FD22D0) | the game's, with one question asked differently (below) | the game's | 144 / 848 | 83 / 302 |
| 4 | Queue, read, unpack | 2 readers and 2 low-priority helpers up to 12 cores | the same rule; the log says 4 | 5 / 22 | 5 / 47 |
| 5 | Where the bytes go | a buffer of WinMac's; no game memory for streamed levels | the game's memory, pages mapped as on the console | | |
| 6 | Untiling | on the reader that lands the last bytes, before the read counts as done | after the engine's switch, 4 hands beside the bringing thread | in step 8 | |
| 7 | The engine sees the finished batch and switches the view (0x140121F20, in order, once a tick) | the game's | the game's | 68 / 338 | 60 / 222 |
| 8 | Upload | recorded in front of the frame's lists | own list, behind what was submitted | 22 / 52 | 19 / 54 |
| 9 | Shown | the entry changes on the GPU, after the copy | the CPU changes the entry once the list has run | 26 / 40 | 21 / 33 |
| | Asked to shown | not measured | | 353 / 1,081 | 244 / 570 |

## What holds a batch in step 3

The tick takes batches strictly in order and stops at the first that fails. **Read** in the image:

1. **Two frames** (0x144FD2327). A batch with any texture that loses shown levels is stamped "now + 2" (0x1443C5414). **Measured:** 6,659 of 7,916 batches in run 62; own frame 63 ms on average.
2. **Pages in use** (0x144FD26E0, 0x144FD2870). A texture that gives levels up may not do so while a read writes to those pages.
   - The byte is raised for the pages a list of reads writes to, when the list goes to the disk (0x1400E88F0). I found only reads raising it.
   - It is lowered when the whole list is finished and the game asks, oldest list first (0x144F65820, 0x1400065C0).
   - The tick looks at the byte before it asks. So a batch can be refused on old knowledge and wait a frame. How often is not measured.
3. **The lock on reads** (0x1478F6940), only tried. If another thread holds it, the tick stops.
4. **Room for reads** (0x144F2A440). Not the limit: 13 to 16 of 16 lists free in the coordinator's six looks. The WinMac log agrees.

**Measured** in run 62: after its own frame a batch waits 91 ms more on average; at worst about 29 stood in line. Which gate says no is not yet counted in ours.

**The same in WinMac, measured, older build** (`~/macbox-local/scene/tex.log`, 45 runs with mixed experiments, last 13 Dec; whether its mips-on-card mode was on was not checked):

| Speed | Own frame, average | After it, average | Refused: pages | lock | no room | other |
|---|---|---|---|---|---|---|
| 20 to 32 | 71 ms | 69 ms | 11,145 | 9,219 | 40 | 81 |
| 32 and more | 66 ms | 166 ms | 32,259 | 16,811 | 16 | 94 |

So the line stood in WinMac too. It is a cause of late textures, not a difference between the two.

**What WinMac does about it:** it does not replace or repeat the tick, and skips no gate. It keeps the two frames; its source gives no reason that I found. It replaces ten functions of the streaming (`apps/winmac/src/mips.rs`), among them the page question: `drop_ready` (:990) asks whether that one texture has a read still to land. That is answered as soon as the read lands, without the game asking list by list.

## The differences, ranked by how much each can explain

| # | Difference | Size | Mark | Kind |
|---|---|---|---|---|
| 1 | Frame rate. Steps 2, 3 and 7 run once a frame. | Going from 16 to 20 frames a second would take about a fifth off those waits | size guessed; that the steps count in frames is read; today's rates are not compared | the renderer's speed |
| 2 | Upload and entry (steps 8, 9) | about 45 ms in the middle, 90 at nine of ten | ours measured; WinMac's order read, not timed | real design difference |
| 3 | The page question is per texture and has no stale answer | up to a frame for each refusal at the front, and all behind wait along | read; number not measured | follows from having no game memory |
| 4 | Kept textures: a dropped set wanted again needs no read (`crates/winmac-gpu/src/mips.rs:96`, 128 to 512 MiB) | 74 % of the levels loaded in run 62 had been there before, 47 % within 5 s. The time saved is small, as reads take 5 ms; fewer reads also mean fewer pages in use | share measured; what 512 MiB would catch is not known | workaround for the engine dropping and asking again |
| 5 | Draw distance 0.7 (`tools/macos/play-main-mac.sh:113`) | fewer things to load and draw; far things appear later | read; effect on textures not measured | workaround; do not adopt |
| 6 | No page mapping for each level (`WINMAC_MIPS_ON_CARD`, :452) | under 1 % of run 61 in each of the two kinds of mapping calls | estimated from the gaps between trace lines | follows from 3 |

**Not differences** (read): the batch limits, reader count and priority rule, crowd and traffic 0.5, the map-piece budget 40, and the order and grouping of reads. Neither sets the stream pool, and ours is never full (at most 4.1 of 6.2 GB). WinMac leaves out no level (`METAL_TEX_MIP_DROP 0`, :161). Both pass on the game's sampler bias and anisotropy; ours was told a bias of -1.78 for 32 samplers and 0 for 54. WinMac's bias rewrite is by its own note not for this GPU. Which settings the user's own WinMac runs had was not checked.

## Does the GPU still read the game's memory of a streamed texture?

- **Not through a texture view, read in source.** The views show the layer's own textures. A record that no owner has shows nothing; 5,900 second views of streamed textures were such records in run 60 (measured). If one of them is ever sampled, it is a missing texture and worth a look of its own.
- **Our CPU reads that memory.** The layer ends such a read first in the drop (0x1443C4D90), before pages go, and in the swap-in (`streamed_texture_calls.rs:321`, `:334`). Levels leaving ours wait for the game's lists recorded by then (`held_for_the_games_lists.rs`).
- **Not proven:** buffer views, root addresses, and copies between addresses (33,037 in run 60) that point into such memory.

So the two frames before the reads look useless in ours, and one count would decide it. The stamp is used a second time, before replaced memory is freed (0x140122141). That one delays nothing on screen and should stay.

## What ours should do

1. **Count refusals at the front of the line by reason, with the thread id.** The scene mod already wraps both calls (0x4FD2388, 0x4FD23D4).
2. **Give the tick a second go in the same frame**, argument 0, same thread, right behind its return (call at 0x14011FDC3).
   - The first go ends by asking for finished lists, so the second sees fresh page bytes.
   - The game itself calls the tick in a loop (0x1420CF800), but with argument 1, which skips both frame waits. Never use that in play.
   - I found nothing that counts calls. Which threads enter is not proven.
   - Helps if reason 2 or 3 is what holds the line; it does nothing for the two frames.
3. **Drop the two frames before the reads**, once a drive shows 0 buffer views, root addresses and copies into streamed textures' memory. Up to 63 ms a batch on average. Less where something else holds the line.
4. **Order the game's lists behind the levels their views name**, as already noted in `docs/todo.md`. It removes the round trip to the CPU in step 9.
5. **Later: reads that land in the layer's own memory.** Then there are no pages to be in use. It means owning the functions WinMac replaced, so only if 1 shows pages as the main reason and 2 does not cure it.

Do not adopt: the 0.7 draw distance, or a store of kept textures before it is known why the engine drops and asks again so often.

**To settle the comparison:** one drive on the same road in today's WinMac with the same scene mod, writing `waits.log` and `batches.csv`, draw distance at 1.0 in both.

## Not explained

- **Slots that want a level, have none and are not asked for:** 1,704 at once in the middle of one window of run 62, 6,464 in another, most for over 2 s. The old WinMac log has about 5,000 slots with nothing loaded at speed, so it is probably not a difference. What they wait for is not known.
- Textures that already show a coarser set are rarely in that state: 5 and 25 at once in the same windows. For a texture on screen, the wait is therefore mostly after the asking.
- **Our scene mod changes the engine:** it turns a speed rule off (0x144FCAB50) and holds a value named "upgrades" at 40 (manager +0xDA8). The game's own value is not known. One run without both would show whether they matter.

## Corrections to earlier notes

- `docs/todo.md`, "No fixed cap a frame": there are limits for each batch (0x149C3E1C0: 128, 512, 1,024), and one batch a frame. Run 60 has 31 batches at exactly 128 where its neighbours have 0 to 10. They bite in bursts, not in the middle case.
- `docs/todo.md`, "all six threads": this build starts 4 disk threads.
- The brief spoke of two gates. There are four reasons to stop: frame, pages, lock, room.

Scripts used, temporary: `/private/tmp/claude-501/s/772272667428/scratchpad/texres/` (`join.js`, `again.js`, `unasked.js`, `caps.js`, `asks.js`, `maps.js`).
