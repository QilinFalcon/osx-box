# The base: device, queue, order, residency

What `docs/graphics-layer/host-left.md` lists as lines 1 to 3. Memory over the game's pages and pipelines (4 to 6)
come after it.

## Where it takes the game's work

- The game submits in two places only, both on its submit thread: a batch of up to 256 lists,
  and single lists after a new frame token (`docs/graphics-interface/map.md` section 6). Its one entrance is a ring
  of work items; each item holds packets of four types: list, callback, present, new frame token.
- The base answers at the submit call, the fence signal and the present of that thread. The
  rings, the packets and the thread stay the game's: they are its order, and nothing in them is
  D3D12.
- Order inside an item: submit, release its semaphore, signal the fence, write the fence value.

## What is built

| File | What |
|---|---|
| `src/submission/value_wait.rs` | a list's wait for a value in memory, and a value it writes at its end |
| `src/submission/owed.rs` | what the game is owed for commits still running: values and fences, paid in order |
| `src/submission/order.rs` | the game's five queues in one order. A list that waits for a running one is committed behind it with a barrier, without the CPU |
| `src/submission/list_parts.rs` | one list of the game cut at its waits; each part is a commit |
| `src/submission/submitter.rs` | carries submissions to the queue, pays what has run, stops for good at the first GPU error or list that cannot be encoded |
| `metal4/native/metal4_queue.{h,m}` | the one Metal queue: numbered commits, command buffers used again, residency, giving back after the last commit, the first GPU error |

## What is missing

1. Query counts, which are values too, and the clock the game expects for the GPU's time.
2. The layer has to hear a wait and an end-of-list value where the game records them (`queue_wait`, `queue_signal` and their async twins in `sga.description`).
3. Encoding: the recorded passes of a list into one command buffer (`metal4_encoder.m`,
   `metal4_pass_encoder.m` take the buffer from here).
4. The seam at the submit thread, by witnesses, and the frame token with its pacing (A).
5. Present in the queue's order (`metal4_present.m`, A).
6. The host's bookkeeping before each submission (page watching, heap syncing, uploads) has no
   counterpart here: what of it the game needs is C's, the lead's or falls away.

## The seam: a queue object of ours

Read in the image, 24 Dec 2026: the submit thread (0x142481E90) reaches the platform only
through virtual calls on objects the platform gave it:

| Call | On | When |
|---|---|---|
| +0x118 (count, lists, frame token, 3) | the queue of the work item | up to 256 lists are gathered, the last packet, or another packet type follows |
| +0x100 (plane count, planes, parameters) | the same queue | a present packet; the frame token is cleared after it |
| +0x80 (fence, value) | the same queue | after the item's packets and its semaphore |
| +0x280 (wait for a frame event) | the device | a new-frame packet without a token (flag 2), and before a present whose frame has one |

After each batch the thread calls every packet's own callback. That may run at once: it hands
back what recording needed, not what the GPU reads.

So nothing in the thread has to be replaced or found by its address. The game is given a queue
object of ours where it makes its queues, with the methods it calls and no others; every other
method stops the run and says which it was. The same holds one step up for the list objects,
once no pass is the host's. Nothing has to be found by witnesses for
it: the queues are made by the device (+0x40 the graphics queue, +0x180 the four compute queues,
all in the start-up function 0x142478440), and the device is the host's until it is ours. So the
host's two methods that make a queue hand out ours.

**Built:** `src/platform/queue_object.rs`. The whole image was searched for uses of the five
queue pointers. The game calls seven methods: release +0x10, signal +0x80, the frequency of the
times +0x90, suspend +0xb8, resume +0xc0, present +0x100, submit +0x118.

Closed, 24 Dec: 0x1402714a9 is no use of the graphics queue. The four bytes at 0x1402714ac are a
whole instruction (`mov rcx, [rsi+8]`) that, read as a displacement, happens to land on the
queue's pointer. The pointer is handed on in three real places: start-up (0x1424787d1) gives it
to 0x145A86180, which stores it at the start of the ring of work items (0x1475E0E98) and calls
nothing on it; 0x140cd750a and 0x142484503 give it to 0x1401F6330, which makes no virtual call
either and puts work into that ring. The ring's one writer (0x1450BB280) calls no method of a
queue; its reader is the submit thread, whose calls are in the list above. A call through a copy
that no search saw still ends the run with its slot.

**A sixth queue.** The function that tells the device of the page pool (0x141e6c110, device
+0x250) makes a queue for copies with +0x40 (kind 3, kept at 0x1471BFCE8). One place calls it:
0x140f2cc54, method +0xf8. Read there: the game first has the system map physical pages into
the pool (`XMemMapPhysicalPagesScatter`), then asks the queue to show pages of the pool at
addresses of the block its streamed textures have their bytes in, or nothing there (batches of
24 bytes, ranges of 12: `src/platform/page_mappings.rs` says the form and what is refused). It
does not read the answer, and calls nothing else on that queue.

So +0xf8 is a mapping of the game's memory and no work for the GPU. The game's address space is
its loader's, which stays the host's: the queue reads the runs and hands each to the loader
(`ShowPages`, the host's `xmem::map_alias`), at once and not as work of a queue. The loader
tells the book of the game's memory what stands there now and what went, as for any mapping,
and the book holds what earlier lists still read until they have run. **To confirm with the
book's side:** that the loader's `map_alias` tells `taken_away` and `view_mapped` like the
game's own maps do; this was not read (it is the host's patch 0116).

**Built:** `src/platform/device_methods.rs` (what the device answers for +0x40, +0x48, +0x120,
+0x180, +0x248 and the frame event +0x270 to +0x288, each read at its call sites; +0x60 is
called nowhere and ends the run), `command_memory_object.rs`, and `device_object.rs`, which puts
them into the host's table through `takeover`, all or none. The command memory answers three
methods, all the game calls on one (read at every place that makes one and at the readers of
the two holders start-up fills, 0x1475DF220 and 0x1475DF240): release +0x10, begin anew +0x40
(0x144E9B530, its status is checked) and +0x48, which hands it a function of the game's that
gives memory (0x142474a90); the layer's never asks for any.

**Built:** `src/live/start_up.rs` (`start`): the whole start in one order, each step standing
or the start ending with its name: the library (`seams_metal.dll`), `platform::start`, the book
of the game's memory, the ray structures over `BaseOverTheLibrary`, the streamed textures over
the same library and queue, then the two changes the game meets: `device_object::install` and
`rays::memory_calls::route`. `windows_entry.rs` calls it between installing the seams and
routing what the switches name; an error takes the seams out again and is the host's reason
not to run the game (host patch 0119 gives the device's address and the loader's mapping, and
ends the run on the error). The
presents ask `live/textures_of_the_game.rs` for their pictures, the rays ask
`heap_of_views::structure_named_by` which structure a view names.

**Built:** `metal4/native/metal4_work.{h,m}` (`SeamsWorkQueue`): recorded lists, passes and
dispatches, as one commit of the layer's queue. Every list waits for all work before it, with
every stage but the building of ray structures, which only a list that reads them waits for
(`RecordedList::waits_for_ray_structures`); narrower waits come from the game's own barriers once the picture is right. A
refused list leaves its whole commit out. `tests/gpu_work.rs` holds it: 800 lists that each read
what the one before wrote, passes between copies, upload bytes larger than a block, a refusal.

**Built:** `src/platform/game_queues.rs` (`GameQueues`, the `QueueCalls` of the game's five
queues): a submitted list is what was recorded into it (`src/submission/lists_of_the_game.rs`),
a present is a list of one frame in the queue's order, a thread of its own pays what the GPU has
run. No call of the game's waits. The numbers of commits are the Metal queue's own, since the
texture loader commits to the same queue.

**Built:** the layer's own native library, in place of the host's bridge script:
`metal4/native/library.{h,m}` (eleven entries), `library_window.{h,m}` (the Metal layer on the
game's window), `metal4/build-library.sh <folder> <windows clang>`, and its Windows side
`metal4/src/native_library.rs`. A handle is the address of a Metal object.
`src/platform/metal_queue.rs` (`OneQueue`) is the `MetalQueue` over it, and the texture loader's
`ListOfItsOwnHost`. `tests/gpu_library.rs` goes through the door as the game will.

The host's bridge must not compile our native files too once this library is loaded: two copies of
the same Objective-C classes in one process, and two queues.

**Built:** `src/platform/around_the_queues.rs` (the `Surroundings` in the game: its memory, its
fences, the frames, the GPU's progress), `fence_object.rs` (the game's fences as objects of ours),
`system.rs`. Every fence the game has must then be ours: the device's method +0x120 makes them.
Both clocks the game reads are the processor's, because the queue tells it that frequency (+0x90);
the times are taken when the work is seen to have run, a little after it has.

**Built:** the base of the ray structures over the library (`src/rays/base_over_the_library.rs`):
entries 8 to 10 (sizes of a structure, a structure, a shared buffer), the work of a builder's
call as one piece of the game's list, put there when the call is answered. What a recorded list
may name is let go by moments of recording (`ListsOfTheGame::moment`, `submission/lists_run.rs`,
told by `GameQueues` whenever nothing submitted waits), since such a list has no commit yet.
A list counts from where the game begins it (+0x458), before anything is staged for it. A list
of the game's that is begun and never submitted nor begun anew holds every later moment back; nothing of the rays' is then given back, and the pool fills (counted as refused).
Not yet handed in: `GameMemoryOnTheGpu::resident` (memory over the game's pages), and the call
of `rays::live::turn_on`.

The game's functions that set memory for ray structures aside and give it back are found by
discovery (`ray_memory_set_aside`, `ray_memory_give_back`: each by its shape alone, one candidate
in the one build that exists) and heard in `src/rays/memory_calls.rs`, routed by the start
(`live/start_up.rs`). The host's `[bvh]` detours go with host patch 0119: both must not stand
at once (every block would be told twice).

Missing, in this order:
1. The entries for what is made: pipelines (24 to 31, the coordinator). Done: the counts of samples (11),
   the game's memory, typed views, textures of nothing and samplers (16 to 19, README "The
   memory of the game for the GPU: the book"), streamed textures (48 to 55).
   (Ray structures: B.) Each moves here from the host's bridge with its caller.
2. `PassHost::insert`, `insert_pass`, copies and upscales record into `GameQueues::lists`.
3. The window. The host's mouse look is set up where it makes its own Metal layer and must stay
   without it.
4. Queries that count samples: done, see the table below (list methods +0xe0, +0xe8, +0xf0).

**Built:** `src/platform/list_object.rs`: the game's command lists as objects of ours, made by the
device's +0x60 and +0x248. `reverse-engineering/code-analysis/listslots.js` lists every method the game calls on something that
looks like a list, with the functions; those that remain once the layer answers the game's own
functions are the list's life, waits (+0x248, +0x250), written values (+0x238, +0x240) and state
that means nothing here. So the layer hears waits and end-of-list values without a seam of their
own, and a function nobody answered shows itself by its place.

**Built:** `src/platform/place_in_a_list.rs` (`PlaceInAList`): dispatches, passes and upscales put into
`GameQueues::lists`. Before a wait and at the close of a list, what the recording thread still holds
for it goes in (`Surroundings::put_in_what_is_held_for`). Not yet called by the recorders of `live/`:
that change takes `insert`, `insert_pass`, `insert_copy`, `insert_upscale`, `keep_for_a_list` and the
late addresses away from the host at once, in both trees.

**Built:** `src/platform/start.rs` (`start`): the one Metal queue over the opened library, the game's
queues in front of it, the paying thread. `games_window.rs` takes the game's window at the first
present that finds one. Called by `live/start_up.rs`; the pictures (`Pictures`, the layer's
textures by the game's resources) are still to come.
`Started::queue` is also where the streamed textures get their library and their queue.

## The methods of a list

Every method the game's code calls on one of its command lists, found by a census of the image
(`local/code-analysis/` tools; one build, read and not watched in the running game), with the functions of the
game's that call it and what a list of ours (`src/platform/list_object.rs`) does there.

| Method | Called by | A list of ours |
|---|---|---|
| +0x08, +0x10 | everywhere | references: answered |
| +0x48 | the close of a list, both kinds of context | closed: what the thread holds goes in, the list can be submitted |
| +0x458 | the reset of a list | begun anew |
| +0x238, +0x240 | the written breadcrumb, the signal of a queue, a timestamp of a set of queries | a value due behind the work recorded so far |
| +0x248, +0x250 | the waits of a queue | the list waits for a value |
| +0x60, +0x68, +0x408, +0x1e8 | the ten draw functions (plain, indexed, mesh, and their forms from a record) | the run ends: the layer takes every pass at the draw functions, so this is a draw nobody took |
| +0x70, +0x1e8 | the three dispatch functions, both kinds | the run ends: the layer takes the dispatch at the function |
| the 26 of state | the three flushes of state | nothing: state is read from the context when the layer records |
| +0xd0, +0x418, +0x420, +0x490 | the sending of barriers, start-up | the next dispatch waits for the ones before it in its run; a list of ours waits for all work before it |
| +0x198, +0x1a0, +0x328 | the clear function | nothing: the layer makes the clear where the function returns (`live/making_clears.rs`) |
| +0x78 | the two builds of ray structures (the size a structure can be packed to, from the buffer the build wrote it into to the structure's own); the copy function, never reached | a copy between the bytes of two buffers the device made, at this point of the list |
| +0x1f0 | one function, six callers | a copy of bytes between two addresses (`live/copies_between_addresses.rs`) |
| +0x2a8 | the copy function, never reached: the layer answers it whole | the run ends |
| +0x2b0 | the copy function (two resources, flags 0), never reached; one function with one depth and stencil target as both and flags 0x10 | nothing for that one call (the console brings the target into the form its samplers read; the object, its format and what a shader reads stay; what the driver does inside is not in the image); anything else ends the run |
| +0xe0, +0xe8, +0xf0 | the begin, the end and the resolve of queries | the layer counts the samples of its passes and writes the results (`live/occlusion_counts.rs`); a kind that asks nothing about samples is counted by name and gets no result |
| +0x3f8, +0x400, +0x420 | the flushes | nothing |

Not found called: +0x100, +0x248 of the device's older shape, +0x80, +0x88, +0x4a0, and every method
that marks a stretch of a list with a name. Every method not in this table ends the run by its place.
