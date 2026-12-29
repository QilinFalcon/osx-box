# The recording threads: what limits them, and what could be patched

29 Dec 2026. Static reading only, of `local/game_scarlett_master.original.exe` with llvm-objdump (Binary Ninja's server was not running). No game was started, nothing was patched, nothing ran on the GPU. [C] = read in the code at the address given. [L] = likely, my conclusion. Nothing here is measured: every "cause" below is a candidate until a run counts it.

## Short

1. The count of recorders is the literal 5 in one instruction. Raising it is **not** a patch of constants: the game's per-thread tables have six places (render thread + 5) and lie packed between other globals.
2. One frame is one batch: pass 62 alone on the render thread, then every other pass handed to the five recorders at once, then pass 64 alone. The render thread never holds passes back.
3. **The new lead:** every recording draws 256 KB blocks from a pool of 32, under a quota by its place in the line. Only the job the render thread is waiting for may take blocks freely; the four behind it stop when quota and reserve are used up, and everybody sleeps 1 ms at a time when the pool is empty. The pool's size is a number the engine reads from its device description: one constant.
4. Async compute is turned on by the engine itself.
5. Recorders: normal priority, core mask 0x1F00. Render thread: priority -1, any core. Submit thread: priority +1, any core.

## 1. The count

- [C] `0x1443C38DC: C7 05 7A 9D 87 05 05 00 00 00` = `mov dword [0x149C3D660], 5`, in the first run of 0x1443C38A0 (guard byte 0x149C3D7D0). No console switch, no setting, no core count. The only other writer (0x1443C39CA) lowers it when a context cannot be made.
- [C] The same loop makes each thread: name "Subrender:%02u" (0x146779762), graphics context 0x142474930, async context 0x1459189E0 when 0x14A943959 is 1, two events, then 0x141AD0FD0(0x1443C4140, index, stack 0x57800, priority 0, mask 0x1F00, hash of the name, 0).
- [C] A weight table for **up to 12** recorders is in the image (0x1465F6880, 12 rows of 12 doubles, read by 0x1407D1730; row 5 = 0.300 0.239 0.190 0.151 0.120). So the design allows 12; this build's arrays do not.

What is sized by five (or six):

| What | Where | Size | Who indexes it |
|---|---|---|---|
| Recorder slots (thread, two events, name, two contexts, running flag) | 0x149C3D670, 0x40 each | 5; the next global, a lock, starts at 0x149C3D7B0 | address taken at 0x1443C3118, 0x1443C38C0, 0x1443C3D7E, 0x1443C406C (+8), 0x1443C4160 |
| Block quota by place in line | 0x149C3D7F0, 4 bytes each | 5; 0x149C3D808 is a live pointer of other code | written by 0x1407D1550 for `count` entries, eight at a time under a mask (count 8 would overwrite 0x149C3D804..0F); read at 0x1455CC09A, 0x1455CC0AA, 0x144DEB702, 0x1443C3A4A |
| "place <= 4" tests for that table | 0x1455CC060, 0x1455CC066, 0x144DEB657 | constant 4 | |
| Core mask | 0x1443C3977 (`C7 44 24 20 00 1F 00 00`) | five bits | |
| **Per-thread tables of the renderer** | indexed by the recorder's number (thread block +0x1294, set at 0x1443C4196) plus 1 for recorders (+0x1110) | **6 places** | 163 functions load the byte, 495 more places take its address |

- [C] Three of those tables checked for their end: 0x148FCA220 (0x80 a place) ends at the next table 0x148FCA520 = 6 places; 0x148FCDEB0 (0x290 a place) ends at 0x148FCEE10 = 6; 0x14908F660 and 0x14908F690 (8 bytes a place) are 0x30 apart = 6. 25 table addresses were found by a rough search (0x1487669C0, 0x148FCA220, 0x148FCA520, 0x148FCAEC0, 0x148FCDEB0, 0x148FCEE10, 0x148FCEE60, 0x148FCF880, 0x14908F660, 0x14908F690, 0x1475EACC0 ...); the search is not complete.
- [L] So a sixth recorder writes past the end of every such table into the neighbour. Each table would have to move and every instruction that names it be repointed: hundreds of places, and the list above is not all of them. **Memory must move; no patch of constants is enough.** There is no hidden larger count for another console or a developer setting.
- [L] Also: this Mac has six fast cores, and render thread, submit thread, main thread and five recorders are eight threads already.

## 2. How the work is handed out, and what waits

**The render thread** (0x1443C38A0), per pass popped from the queue ring (queue +0x50, 128 places):
- [C] Normal pass (table queue+0x530 not 0x80000000): fills job n of 128 (0x149C3BE60, 0x30 each) with 0x1455CC030, pushes it into the ring 0x149C3BA30 under the lock 0x149C3BE30, releases the semaphore 0x149C3BE58. At the first job of a batch it sets every recorder's start event (0x1443C4076). Then the next pass at once: **no batch size, no waiting between passes**.
- [C] Serial pass: one empty job per recorder into the ring (they park), then for every job **in order**: mark the job (0x1455ACF10 adds 0x2000000 to job +0x28 and wakes a recorder waiting for blocks on it), WaitForSingleObject(job event, infinite), join (0x1451706A0); then wait for each recorder's "parked" event; then the pass itself on the render thread.
- [C] No Sleep and no polling in this function. The lock 0x149C3D7B0 spins up to 1000 `pause` (0x149C3D7CC) before it waits.

**A recorder** (0x1443C4140): waits for its start event, then takes the semaphore. [C] The semaphore's spin count is 0 (it is made with 0x7F at 0x1443C2F2E, the count is bits 7 and up), so an idle recorder goes straight into a kernel wait. Job taken under the lock 0x149C3BE30; an empty job means: set "parked", wait for the start event again. After a job: SetEvent(job +0x18).

**What a frame's queue looks like** [C for the sites, L that nothing else queues these numbers]:
- 0x140804940 queues pass 62 first (0x1408049A0), then pass 32 (0x140804960), then walks the phases (0x140804A30, pass 90 and the rest). The end step 0x143D97350 queues pass 64 (0x140511A40).
- So: 62 on the render thread with all recorders parked; then all other passes go out together; the render thread stands at 64 and joins in order as jobs finish.
- [L] Consequences: (a) nothing reaches the recorders before pass 62 is done; (b) a list goes to the submit thread only when every list before it is done, so one long early pass holds finished later ones back.

**The block budget (the lead).**
- [C] 0x145C5FF00 makes a pool of blocks: count 0x20 (`0x145C5FF4A: 41 BE 20 00 00 00`), size 0x40000 (`0x145C5FF50: 41 BF 00 00 04 00`), each replaced by the device description's own number when that is not 0 (count 0x14A943914, size 0x14A943910; both are 0 unless somebody writes them). The pool is a linked list made by 0x14247AC20 for any count; the memory is asked for as count x size.
- [C] A recording asks for a block in 0x1400049B0 (graphics; twin 0x140031B90). Its job word (+0x28): low byte = blocks allowed, next byte = blocks taken. If taken < allowed, or the render thread has marked the job (bit 25): take one. Else take one from the shared reserve 0x149C3D7EC. Else **wait** in 0x140037A50 on the thread's own wait object (0x1475DEFC0[n]) until a finished job gives its rest back (0x144DEB5A0 -> 0x144DEB640) or the render thread reaches this job.
- [C] The allowance is by place in the line (0x1455CC030): the budget is count - 4 = 28; 20 % is the reserve; the rest is shared out to places 0..4 by the weight row above. Reckoned from the code, about 6, 5, 4, 3, 3 blocks and a reserve of 7. A job further back than place 4 gets 0 until jobs in front finish.
- [C] If the pool itself has no free block (0x14005C280: a block is free when its fence is passed, asked of the queue's method +0x40 through 0x144DAD000), the recorder calls **Sleep(1)** and tries again (0x140004AFC: `B9 01 00 00 00 E8 ..`; twin at 0x140031CE3).
- [L] So only the front job records without a limit. A heavy pass in places 1 to 4 that needs more than about 1 to 1.5 MB of blocks stops until the jobs in front are done: the recorders then run one after another, not side by side. And blocks come back only when our layer reports the fence as passed, so a late answer there costs sleeps of 1 ms. This would fit "recorders busy 60 % of the time", but **it is not measured**.

**Count it first** (host side, no patch): calls and time inside 0x140037A50 (a recorder waits for blocks), and Sleep(1) with the return address 0x140004B06 or 0x140031CE8 (the pool is empty).

**Patch if the count says so** (not applied):
- More blocks: `0x145C5FF4A: 41 BE 20 00 00 00 -> 41 BE 40 00 00 00` (64 blocks, 16 MB in place of 8), or write 64 into the dword 0x14A943914 before the device starts. Quotas scale with it.
- Larger blocks: `0x145C5FF50: 41 BF 00 00 04 00 -> 41 BF 00 00 10 00` (1 MB each), or the dword 0x14A943910.
- [L] Both are read as plain numbers by the code seen (0x14247AC20, 0x14247AF60, 0x144E9B480, 0x1407D1550; the job word's bytes hold up to 255). Not checked: every reader of 0x1475DF1CC (block size), and what our layer does with a larger heap.

## 3. The serial passes

- [C] The table is filled once by 0x14355B800: 91 calls of the setter 0x1443C3860(queue, pass, name hash, flag, 0). Default for all 92 places is 0x80000000 (0x145FC6F10); the setter gives 0x1F to passes 1..61 and 65..90 and 0x80000000 to pass 0 (0x14355B822), 63 (0x14355C140), 62 (0x14355C15D), 64 (0x14355C17A). Pass 91 is never set and keeps the default.
- [C] Pass 62 = begin of the frame: 0x142246990 calls the "begin render" marker 0x140120CE0, opens list id 0, then 20 set-up functions in a row. Pass 64 = end of the frame: 0x142246A40 (0x143EFD050, 0x140324090, then 0x14011FD60, which ends in 0x144FD22D0).
- [C] Passes 0, 63 and 91 have no queue site with a constant number. [L] They are not queued in a normal frame.
- Making 62 a worker's pass would be `0x14355C15D: 41 B9 00 00 00 80 -> 41 B9 1F 00 00 00`. [L] Do not: its 20 functions set what the other passes read while they record, and it would then run beside them. Its length is the wait before any recorder starts; time 0x142246990 before thinking further.

## 4. Async compute

- [C] 0x14A943959 = 1 at 0x1419F4F78, no condition around it, in the device start 0x1419F4DF0. Recorders then get an async context each (0x1443C39A0) and hand it to the pass (0x1443C4303).
- [C] Which work goes there: 0x14522DDA0(bit) says yes when the bit is in the mask 0x1476B8FE0 and the flag is 1. The mask is set to 0xDE4F by 0x141CA31F0 (0x142629530 copies it, or 0, to 0x1476B8FE4 for threads marked 6). Per frame slot the byte 0x1477D8D10 keeps the answer for bit 2 (0x140CBC4FE); 0x14522DD70 reads it for the plain phase recorder 0x14047DF60 (passes 0x53 to 0x59), pass 90 (0x140527B80) and about ten more recording functions (0x1425D8590, 0x143299E30, 0x145D445C0, 0x14200F700, 0x1403DE930, 0x14038FCB0 ...).
- Whether our host or layer leaves the flag at 1 was not read here (WinMac wrote 0; `docs/todo.md` says ours must stay as the engine has it).

## 5. Priorities and cores the engine asks for

0x141AD0FD0(function, argument, stack, priority, core mask, name hash, x): CreateThread suspended, SetThreadPriority, SetThreadGroupAffinity with the mask, ResumeThread [C]. The wrapper 0x141AD0EF0 takes a core number in place of the mask: -1 = the mask of all cores (0x1471BE5B8).

| Thread | Function | Priority | Cores | Hash | Stack |
|---|---|---|---|---|---|
| Recorders x5 | 0x1443C4140 | 0 (normal) | mask 0x1F00 = logical cores 8 to 12 | of "Subrender:NN" | 0x57800 |
| Render | 0x1423CEFB0 | -1 | any (-1) | 0x08EE0C0F | 0x57800 |
| Submit | 0x142481E90 | +1 | any (-1) | 0xEE295129 | 0x8000 |

- [C] When the hash is not 0 and the loaded table exists (0x1471BE5B0), 0x141B67CD0 may replace priority and mask by the table's (count at +0x4E8, entries at +0x4F0 of the object behind 0x14ABBEEF0). The table comes from a data file; its values were not read.
- [L] For the host: the five recorders are meant to have a core each and nobody else on it; the submit thread is the one the engine ranks highest.

## Not proven

- That the block budget is what stops the recorders in our runs. It is read, not counted.
- What the blocks hold (upload memory of a recording is likely) and how many a heavy pass takes.
- That raising count or size is safe in our layer.
- That passes 0, 63, 91 never run; the length of pass 62.
- The full list of six-place tables.
- When the queue is built relative to the render thread's start (taken from `docs/engine/render-pipeline.md`).
- The values of the thread table loaded from data.
