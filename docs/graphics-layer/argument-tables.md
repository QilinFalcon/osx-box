# Argument tables: from `stage_arguments` to tables of ours (a page before code, 24 Dec 2026)

**[R]** read in source (WinMac `crates/winmac-gpu/src/list/metal/bindings.rs`,
`list/metal/seams_pass.rs`, `descriptor/metal.rs`, `metal/memory.rs`; the contract in
`crates/winmac-shader/src/emit/mod.rs`, module notes) or in a report. **[I]** inferred.
Not read: the host's `pages.rs` and `texture_entry`, its pipeline layout type, how the game
makes a sampler, and the game code that prepares a table without the fill.

## 1. What `stage_arguments` gives today

Per stage three things: the bytes the program reads at buffer index 2, the GPU addresses of
two heaps (index 0 views, index 1 samplers), and what the host still does at submission.

**The bytes** [R]: the root parameters the stage sees, in their order.

| part | form | what stands there | who knows it |
|---|---|---|---|
| constants | 4 bytes a word, where they fall | a root constant of the game | the game (we read it) |
| | | for a table: the byte offset of the table in its heap (slot x 32 for views, x 16 for samplers) | the game's table word less the heap's start: we can |
| | | for a root buffer of a program that reads the game's memory by address: the two halves of the game's address | the game |
| | | for any other root buffer: the heap index of the raw view of the mapping that holds the address, and the address's offset in that mapping | the host: its mappings |
| | | thread counts of the dispatch, the frame's seconds, the quad mask, words of replaced programs | the host; the first is ours to give, the others are its own additions |
| addresses | 8 bytes at a multiple of 8 | a root constant buffer: the GPU address of the game's address | the host's mapping, filled again at submission |
| | | tables the translated program needs: strides by slot; the page table of the game's memory and its bitmap of written pages; "view addresses" by slot; write marks by slot and their bitmap | the host makes and fills them |
| | | ray structures | the host (not ours before ray tracing) |
| last address | 8 bytes | the table of the stage's fixed samplers | the host, from the pipeline |

**The heaps** [R]: one entry of 24 bytes at the game's own slot number. Buffer: GPU address,
0 (or the id of a texture buffer for a view with a format), byte count (at most 2^32-1).
Texture: 0, the id of the Metal texture view, the lowest level it may show as float bits.
Sampler: its id, 0, the level bias. The heap of views has at least 2^21 entries, the heap of
samplers 2,048; past the game's slots null entries, two null raw views at fixed places.
Beside the heap of views, **by slot**: a stride word, four "view address" words, two mark
words. An entry of ours has to fill all of them, not only the 24 bytes.

**A rule of the shader translation (fixed contract, read from it, not copied):** the lists a
translated program carries (which word of the constants is which parameter's which word;
which parameters are root buffers; whether it reads the game's memory, view addresses,
marks; its fixed samplers), the layout rule of the bytes, indexing the heaps by the game's
slot, the 24-byte entry, the sizes, the forms of the page table and the tables by slot.

**Only the host's way:** many mappings (one for every commit), so a pair of entries for each
and three kinds of late fill; entries made lazily at the first use of a slot, under locks,
with lists of which slots use which mapping and texture; depth textures in two forms and the
copies between them; pinning for a list; stand-ins for what is missing; replaced programs.

## 2. What the layer needs to fill them itself

The game's fill only copies records; what a view is, is said once, when the game makes it.
So **an entry belongs to the view**: made when the view is made, kept beside it, copied by
the fill. (Owner of the entry's form and of the copying: this page. Owner of the Metal
texture and its id: C, `docs/textures/texture-loading.md` part 7.3.)

Agreed with C, 24 Dec:
- The question between the two: given an sga view, the id of the Metal texture view, and
  a notice when it changes.
- A streamed texture is one Metal texture for its life, but its id is that of a view from
  the game's first level (programs see that level's size), so it changes when the first
  level does: one view for every first level a texture has had, kept till the texture goes.
- No list of slots is needed. The game keeps one view object for a texture and rewrites its
  record in place at three calls; those are the notice, and there the entry beside the view
  is written again. Tables get the new value by the game's later fills. An old value in a
  slot stays valid (the same texture, the coarser levels still there).
- Open, C's question: a table that programs index by numbers they compute and that the
  game writes in place. A list committed earlier and not yet run could find the new value
  before C's blit. Such programs exist (the contract's "heap access"); which slots they read
  and who writes them is the part of section 3 not read yet.
- For levels that leave, C needs the last list committed before the rewrite. The layer
  knows its lists; the host's are asked of the host while they exist.
- Depth in two forms reaches no entry kept beside a view. A written view on a depth plane
  is a texture of numbers that lives for one dispatch: its entry is written into the table
  of that dispatch and not kept.
- In our runs the host's own streaming is on (`WINMAC_MIPS_ON_CARD`), so the game's ten
  streaming functions do not run; streamed textures of ours need it off (the coordinator's
  decision).

| entry for | from the game (we read it already) | a Metal object needed | smallest question meanwhile |
|---|---|---|---|
| constant buffer, buffer view without a format | address, range, stride (`resources/view.rs`, `buffer.rs`) | none: an address | the GPU address of an address of the game now (the host's mapping) |
| buffer view with a format | the same and the format | a texture buffer over the memory | the mapping's Metal buffer: not before the mapping is ours |
| read view of a texture | resource, format, levels, slices | a texture view | the id of the host's view for this sga view; ours where the texture is ours (119 colour targets today, C's depth textures next) |
| written view | the same (`resources/written_view.rs`, C) | a texture view with write | the same question |
| sampler | the sampler's words | a sampler state | none: made by our own native code with the device it is given |
| depth plane as numbers | which plane of which texture | a view of one plane | the same question as a read view; the two forms end with C's depth textures |

## 3. Bindless

[R, seams140] The game's heap of views has 1,245,184 slots; it writes about 90,000 slots a
frame (86,000 by its six record stores, 3,000 by copies), in 20 takings; the fill ran
161,609 times in the run. The host keeps 48 MiB of entries and 56 MiB of tables by slot, and
makes an entry at the first use of its slot by a program: a lookup of the record, locks, and
lists of uses, on the thread that records.

Do we need a copy? [I] A table in the 24-byte form must exist, because the converter's
programs read that form and the game's record is 32 bytes in another form. But it need not
be a mirror found again later: **our fill writes the entries where the program reads them**,
at the table's own slots, as it copies them from the views. No lookup, no lock, no list of
uses.

Who writes the heap without the fill (read 24 Dec in the game and in the notes of the
host's loader):
- The six stores the host's loader patches are the three loops of each of the two fills.
- **Prepared tables.** One setter (context, bank, table object) puts the place of the
  object's records into the context; the flush takes it instead of making a table
  (seams140: 67,665 draws had one). A table object is built by one function that walks a
  layout as the fill does and copies the record of each bound view into the object's own
  records, in place. That function has three callers, and all three take the object from
  one global table of pairs, the copy chosen by a global that flips: the game writes such
  a table in place, but into the copy that is not in use.
- So the order of an entry's write in a table written in place is the game's own: the
  entry is written when the game builds that copy, and the build is one more seam beside
  the two fills, not a mirror.
- The setters, read whole (24 Dec): there are two, one for each kind of context, and each
  field of prepared tables is written nowhere else. Each is called by a function that
  clears bank 0 when a context is reset, and by the functions that take the object from
  the global pairs. **The exception to name:** the setter of the second kind is also
  reached through a method of an interface object (it takes a table object, and the bank
  from the object's layout). Its callers call through the object, so reading does not say
  which objects they pass. Whether one is not of a pair has to be counted at the setter in
  a run (is the object one of the global pairs), with the step that builds E.
- Programs that read views by numbers they compute: the host knows them (its translated
  program says so) and tells the check "reads not known: a stage picks views by numbers it
  computes" (seams142: 9,017 compared passes, 523 of them at +0x5215856).
- **The heap has two parts** (read in the game 24 Dec, and counted in seams148 with patch
  0071). The game keeps the heap of views behind a bump allocator (object, cursor, end).
  At start-up it takes one run of slots from it for a **pool of view records**: as many as
  two numbers the game sets at run time add up to, chained into a free list of slot
  numbers. A view object takes one slot from that list when it is built and keeps it for
  its life (the view holds the place of its record); the record is rewritten in place.
  Everything taken from the allocator afterwards lies above the pool: the tables.
  - Counted: of the 16 most frequent places and lengths of copies into the heap (of 495),
    none starts below slot 360,448 (0x58000); the lowest first slot is exactly 360,448. So
    the copies write the tables, and the lower part is not written by them. That 0x58000 is
    the end of the pool is taken from this fit, not read: the two numbers are set at run
    time. It is never to be written into code; the layer reads the pool's base and count
    where the game keeps them.
  - Most of these copies are no view records: lengths of 12, 16, 68, 84 and 164 bytes are
    no multiples of a record (32 bytes), and the host's "view records" among them are
    constants that pass its test. So "2,758 slots a frame by copies" overstates, and the
    guess that the slots of streamed textures come by copies is **withdrawn**.
  - Who writes the pool: the three moments of a view (`docs/textures/texture-loading.md` 7.1). The first
    build and the rewrite with a new first level go through the device's call for a view
    (the host mirrors those where they are written); the record for "nothing", where the
    texture has no memory, is two 16-byte stores in the game's own code, no import and none
    of the six patched stores. Whether the host hears of that one is not read ("0 told by
    nothing" says no slot of a taken table went unheard, which is another question).
  - What follows, as far as reading gives it: a number a program computes is, by all that
    is read, a slot of the pool (the view's own slot, fixed for its life; that the numbers
    in the game's data are these slots is not proved by a read of a program's input). Then
    such a slot is rewritten in place by the CPU when a level arrives or leaves, and a list
    already committed finds the new value: C's hazard is real, and the noise at +0x5215856
    (a pass of this kind that changes under our own two runs) fits it. Not proved.
  - For E, beside the hazard: on the console a list still running sees a pool slot
    rewritten in place too, so the game already lives with either value. What it never
    sees there is a new value whose texels are missing: the bytes are in memory before the
    record is written, while ours come by a blit. So the change of a pool slot goes behind
    the blit in queue order, and the texture's old levels stay until the last list from
    before the change (the same words as `docs/textures/texture-loading.md` 7.3, agreed with C).
  - To settle by reading before E, not before D: whether the host hears of the inline
    store of the "nothing" record, and which programs' numbers are pool slots. No second
    count. Patch 0071 has done its work and left the recorder.
- Open: which of the build's two roads our runs take (a plain copy, or a call through a
  device object).

## 4. The mapping of memory

[R] An entry for a buffer is an address and a byte count; nothing else, unless the view has
a format (then a texture object over the Metal buffer). [I] One mapping made once would make
every address a fixed sum: late addresses, `keep_for_a_list`, the pairs and the lists of
uses would have no reason left, and the page table would be written once. Against it [R]:
Metal refuses pages without access, and the game commits and frees. So it needs the game's
blocks handed out as committed memory (item 11 of the README's plan, the loader's side), and
whether one buffer of that size is allowed has to be asked of the device in the test host.
Until then: the host's mapping, asked for an address.

Facts of 24 Dec (the host's log of seams140 and seams141): 10,007 MiB stand wrapped in
34,118 mappings; 33,167 of them are slices of 57 physical sections (2,655 MiB) that the
game maps by pages, the same page at more than one address. There no fixed sum can hold:
the address goes through a table by 64 KiB page. With the game's own streaming on
(seams141) its texture pool stood wrapped beside the textures made from it and the run
ran out of memory: what is mapped and what is resident are two questions, and a pool no
program reads as bytes is left out of the mapping. So the mapping is one for each kind of
memory.

A trial in the test host (24 Dec, the M6 with 32 GiB; deleted since, its answers are in the
last section of this page) settled what one buffer over much memory can and cannot do:
untouched pages cost nothing, a page without access is refused, and **fresh pages mapped
over a part of the range are not seen by the GPU: it goes on reading the old page.**

How much the mappings move after loading (the host's log of seams140, its lines "metal
wraps made since the last line" and "metal memory wrapped now"): in the 966 frames after
frame 964 the host made 16 buffers over commits (512 MiB, steps of the streamed arena)
and 29 slices; the standing counts went from 945 to 951 buffers and 33,147 to 33,167
slices, so about 10 buffers and 9 slices went. Less than one change in 30 frames.

### The two forms of D, weighed

What our Wine does (its `virtual.c`, as built into `target/crossover`): a reservation is
mapped without access; a commit inside it only changes the protection of the pages that
are there; a decommit maps fresh pages without access over the range
(`decommit_pages`: a fixed anonymous mapping). So after a decommit and a new commit the
address holds other pages than a buffer made before.

What the host does today (`xmem.rs`, `metal/memory.rs`): one buffer for each commit,
made at the commit (`title_memory_committed`), let go at the title's `VirtualFree`
(`title_virtual_free`, hooked). Both notices exist already. With
`WINMAC_METAL_LAZY_RESIDENCY`, which is on in our runs, a commit of 64 MiB or more is
cut into steps of 32 MiB, each a buffer that becomes resident at its first use: 217 steps
over 6,898 MiB, of which 47 were ever used (seams143). The trial says that cut buys
nothing in memory: pages nobody touched cost nothing under a resident buffer.

**A. One buffer a reservation.**
- The reservation must be accessible from the start and a decommit must leave the pages
  in place. Wine does neither. Without a change in Wine itself it means: the host commits
  every reservation whole when it is made and answers a decommit by doing nothing.
- Freed pages do not go back: `MADV_FREE_REUSABLE` did not lower the footprint in the
  trial, and the GPU still read what was written there.
- A reservation over 19,169 MiB cannot be one buffer. How large the game's are is not in
  any log yet (patch 0069 counts it): of the kind "protect 0x4 flags 0x21" 51,540 MB were
  asked since the start, reservations and commits together.
- Not asked of the device: whether Metal counts the length of such a buffer against its
  working set although the pages are untouched. seams141 died at "28 GiB allocated of 25".
- What it gives: an address is a fixed sum for good; nothing crosses an edge.

**B. One buffer a commit, made at the commit, let go after the free and the last list
that may read it.**
- Nothing changes in the loader; the two notices are the ones the host has.
- It cannot show the GPU stale pages: the buffer goes with the pages it was made over.
- The address is known before any view over the memory can be made: no late address.
- Its weak point, counted as far as the log goes (seams143): the host stands with 25
  buffers over runs of neighbouring wraps (1,058 MiB), each made because a range ran
  past the end of its wrap. The 12 of 32 MiB or more are named in the log: 10 are runs
  of 64 or 128 MiB at step edges, and one is a range over a whole run of 174 MiB: all
  steps of the host's own cutting, which B does not have. One is a range over a whole
  run of 36 MiB, too small to have been cut: neighbours made apart. The other 13 are
  smaller than 32 MiB each (144 MiB together) and the log does not say what they are.
  So at most 14 runs cross between wraps made apart; whether those are commits of the
  title side by side or other wraps of the host is what patch 0069 prints.
- After loading it moves little: under one change in 30 frames (below).

**What the count of patch 0069 says (seams146, one drive):**
- Reserved only: 2 of 24,576 MiB, 1 of 24,576 MiB, the alias pool of 2,069 MiB, and 185
  MiB of 32-bit graphics memory. None of them could be one buffer with its pages touched.
- Reserved and committed at once: nine calls, 4,601 MiB together (largest 1,172 MiB).
- Committed at an address: none, for any kind. Decommits: none. Releases: 4.
- So the 220 "commits" the host wraps are these nine cut into steps of 32 MiB, and the
  steps of its own streamed arena. 629 more small buffers (39 MiB) are memory the host
  allocates itself for resources.
- Of the 25 buffers over runs: 10 are steps of one cut commit and go with the cut. 13
  are runs of 64 KiB slices of sections, 3 to 576 pages each, whose pages do not lie in
  one piece in their section: D4's hard case, about 13 objects of the game. One is 174
  MiB in 3 wraps inside the 185 MiB of 32-bit memory, first used at the first sync of
  the view heap: taken for the memory the game places its heaps in (not proved; its
  commits do not come through `XMemVirtualAlloc`).
- Which backend holds for a commit over an earlier one: the one our runs use
  (`metal/memory.rs`) removes the wraps a new commit overlaps after the GPU has finished,
  and its hook of `VirtualFree` does the same at a decommit and a release. On this road
  neither happens.

**The choice: B**, for commits (decided 24 Dec). For the few that may remain the answer is not a third buffer over
both, as the host has: a range that crosses is refused by the layer and its pass left
to the game, counted, until it is known what they are. No mixture is planned.
The physical sections go by their page table; the texture pool stays out.
**One road after loading**: all numbers here are from one drive of about 2,000 frames.

### D in steps (decided: one buffer a commit, the layer's)

A fact of the host that shapes the steps (its `docs/metal/DECISIONS.md`, D6 and D7, by a
test in its bridge): two buffers over the same pages lose updates when they meet in one
command buffer, whatever barrier is used; one buffer at several offsets is exact. So a
buffer of ours cannot stand beside the host's over the same commit while the host still
draws passes. **The buffer changes its owner first, and both sides use the one buffer.**
That also makes the comparison exact: the same address must give the same GPU address.

| step | what is ours | compared or counted | of the host, out of our path | README |
|---|---|---|---|---|
| D1. the buffer of a commit, and its life (**replaced 26 Dec by the book in `src/memory`, README "The memory of the game for the GPU: the book"; the files and the switch named in this row and below are gone**; built 24 Dec: `metal4/src/commit_buffers.rs`, `native/metal4_commit_buffers.{h,m}`, `live/commit_buffers_of_the_layer.rs`, WinMac patch 0072, ABI 62; not yet in a run) | the layer's book makes one buffer over a commit when the host tells the commit, and holds it until the game has released the memory and the last list recorded before that has run; where the host wrapped a commit it takes ours, whole, with no cut | counted (report row `commit_buffers_of_the_layer`): commits with a buffer and their MiB, refusals by reason, released by the game, let go, standing; errors that must be 0 (a release of no buffer, let go before the release); buffers the host made itself over a run with one of ours. Beside seams146: the host's line "memory at ..." (device allocated, residency set, and since this patch the system's wired memory). Pictures by the gate: the whole game then runs on our buffers | the cut of lazy residency for the game's commits (not asked for them; the switch itself stays on for the host's streamed arena) and with it the buffers over runs at step edges | row 117: "its mapping" becomes "the notices of commit and release, residency, and the word that the last list has run" |
| D2. addresses of commits | an address inside a commit resolved by the layer when it records: the buffer's address plus the offset | exact: the host still resolves the same address late; both must be equal, counted equal, different, and not in a commit by kind (section, streamed arena, the host's own, across two commits) | late addresses for memory in commits, after a run with 0 different | row 580 in part |
| (D3, the life of a buffer: folded into D1, 24 Dec.) | | what is left of it for D2: the layer's own lists hold the commits they name by their number in the order of submission, and the host's word "released my handle" is no longer what lets a buffer go | `keep_for_a_list` for commits (the host's pins) | row 630 in part |
| D4. physical sections | one buffer a section, made by the layer; the layer's own table of mapped pages from the host's notices of map and unmap; an address resolved through it when the range lies in one section in one piece | exact, as D2, against the host's late address; counted: ranges not in one piece (refused, the pass left to the game) | late addresses and `keep_for_a_list` whole; `LateAddress`, `pass/late_addresses.rs` | rows 117, 580, 630 go |
| D5. the page table programs read | waits for E: its entries are numbers of views in the heap, which is the host's until then | with E | the host's page table | row 2765 in part |

**D1 as built, and its conditions (the coordinator's, 24 Dec):**
- The switch `commit_buffers_of_the_layer=answer`. Without it the host asks nothing of the
  book and wraps as before: today's path, unchanged.
- The life. The book holds a buffer from the commit. The host tells the game's release
  (where its own wrap leaves its table) and, later, that the last list has run (where it
  releases its handle: after its pins of recorded lists and its wait of frames). That
  second word is the host's because the order of submission is; it becomes the layer's
  with D2. Tested without the GPU (`metal4/tests/gpu_commit_buffers.rs`: no queue is
  made): statuses, a commit over a released one, the counts. That the GPU goes on reading
  the old pages through a standing buffer after the memory is mapped anew was measured
  once (below).
- A commit over one that stands and was not released: the book refuses, the host says so
  loudly in its log ("SEAMS COMMIT BUFFERS: ... REFUSED") and wraps that commit itself as
  it does today. Counted in the report. No code handles the case further: nobody has
  seen it (seams146: no commit at an address, no decommit).
- The 4 releases of seams146: the report's "released by the game" counts those that hit
  a buffer of the book, so the next drive says how many of the nine they were; the rest
  were of memory that was no commit (a reservation, or the host's own).
- The set: all commits enter the host's residency set when made, the nine of seams146
  among them (4,601 MiB). Measured first so; if the peak rises, a commit enters the set
  at the first address resolved in it (D2 gives that moment). No steps, no cut. The set
  is still the host's one set: the layer has no queue to attach its own to, and gets one
  with its own order of submission (the last step of the order in docs/goal.md).
- A 16 GB M4: not measured, and nothing here is. What reading says: pages the game never
  touched cost nothing wired (measured below); the pages it touched and the GPU used are
  wired today too, in steps of 32 MiB, of which 47 of 217 were used in seams146 (1,504 of
  6,898 MiB, the host's streamed arena included). One buffer a commit wires what of the
  commit was touched, whether a list reads that part or not. So the cost on a small
  machine is the touched part of commits no list reads. If the drive shows it, the
  answer is the rule above (into the set at the first address), not smaller buffers.
- Ranges across commits made apart: the host still makes its own buffer over the run
  (the game must run), which beside ours can lose updates as its buffers do today (D6).
  Counted in the report; with `WINMAC_MEMORY_KINDS` the host's line "a buffer over a run
  of wraps" names each, now with how many of its wraps are slices of a section. D2
  refuses them for lists of ours.

**The 14 runs the host still spans (seams150, with D1 on; read 24 Dec).** The 10 buffers at
step edges are gone with the cut. All 14 that remain are runs of slices of sections, none
of commits: B carries every commit. Each was asked as one range from the run's start.
- **The 174 MiB at 0xb10000 is not the heap of views.** It lies in the game's reservation of
  185 MiB of 32-bit graphics memory, which the host keeps as a placeholder; the game maps
  physical pages into it, three mappings side by side so far. What asks for the whole run
  is one buffer view in a slot of the heap, built at the heap's first sync
  (`buffer_view_made` in the host): the game shows programs its whole 32-bit arena as one
  buffer, to be read at offsets they compute. So table addresses do not lie there, and D2
  is not judged by it. Read in the host and its log; which object of the game the view
  belongs to is not read.
- **The 13 others**: 3 to 576 slices of 64 KiB each, made in one burst of 8 ms: seven of
  11.3 or 11.4 MiB, two of 24 MiB, one each of 36, 10.5, 3.25 and 3 MiB and of 192 KiB.
  Their pages do not lie in one piece in their section, and each is asked whole: blocks
  the game's allocator of physical pages put together from single pages and mapped as
  one view. What the game makes each for (which buffer or texture) is not read; a line
  of the layer's report that names the resource whose memory is such a run would say it
  in one drive.
- What the finished layer does with them: "D4, the page" below. (The first proposal, one
  buffer a mapping, fell: seams152 counted 89,341 pairs of mappings over the same pages,
  3,276 of them with both named by lists or views.)
- **The 32-bit arena is the one case neither rule carries**: three mappings, one view over
  all. One buffer over the whole reservation cannot be made (pages without access are
  refused, measured below). One buffer over the mapped run, made anew when the game
  maps more, stands beside the old one for the lists between, which D6 forbids in one
  command buffer. In two drives the run was made once and never grew, so: one buffer over
  the mapped run as the named exception, a growth counted and refused loudly until one
  is seen.

Memory with D1 (seams150 against seams146, same road, late in the drive): the device's
allocated bytes 14.0 to 14.4 GiB (before 14.5 to 14.8); the residency set 12.0 GiB in 1,267
allocations (before 9.6 to 9.7 in about 1,175): 2.3 GiB more named, since whole commits are
in the set; the system's wired memory 19.4 to 19.8 GiB, with no number from before. Wired
with the switch off, same road and recorder (seams151): 16.4 to 16.7 GiB, 16.8 at most;
with D1 19.3 to 19.6, 19.9 at most. **About 3.1 GiB more: D1 is not accepted as free**
(one drive each, and other processes count into the number). It stays behind its switch.

**The remedy is chosen by a count** (with D2's first half, patch 0075): for each commit, how
many addresses of the layer's lists were resolved in it and when the first, and whether
any work of the host's for the GPU ever named it (its lists, a view in a heap). A commit
that nothing names does not enter the set, by the rule "at the first address resolved in
it". If all nine are read, 3.1 GiB is the price of whole commits and is looked at again
with an M4 of 16 GB in mind before the host's lazy cut is deleted. **An open cost on a
16 GB M4 until then.**
- Programs also reach memory by addresses they read from data. How a commit left out
  would be known never to be reached so: the host's lazy residency is the proof by
  running. In seams146, 170 of its 217 steps of 32 MiB were never made resident, and a
  program reading one would have met a buffer outside the set; the drive had no GPU error
  and no difference. The host makes a step resident when a list's address, a view in a
  heap or a range it names for the page table falls in it, and the count above reads the
  same mark. So "never named by the host's work" is the same test the game already runs
  under. It is evidence from the roads driven, not a proof by reading: a commit that is
  left out is counted, and the first address in it lets it in.
- **In seams152 (one drive): 0 different of 1,093,735**, every error row 0. 1,317,924
  addresses got none from the layer: all in mappings of physical pages, so more than half
  of the addresses wait for D4. Commit 1 (1,172 MiB) had 6,806 addresses, commit 2 (2,199
  MiB) 1,086,929; commits 3 to 9 (1,230 MiB together) none, and no work of the host's ever
  named them.
- **D2, second half, as built** (patch 0076, ABI 64, switch
  `addresses_in_commits_by_the_layer=answer`): a run asks the layer for the address of each
  vertex and index buffer; where the bytes lie in a commit the address is written into the
  list and the host is neither given an open address nor asked to keep the memory. The
  buffer's life needs no pin: it stands until the host says the last list recorded before
  a release has run, which is the wait its own lists rely on for addresses they take when
  recorded. A commit released after lists of ours read it is counted ("LOOK"), none seen.
- **The set, as built in the same patch**: a commit's buffer is in no residency set until
  the first address a list of ours gets in it (the layer tells the host before the address
  reaches the list) or the first naming by the host's work (a lookup, a page named for
  the page table). Each entering is a loud line in the host's log. By seams152 this keeps
  commits 3 to 9 out: at most about 1.2 of the 3.1 GiB. **It does not solve the cost:**
  the rest lies in commits 1 and 2, which are read in part and wired whole where touched.
  One road is the evidence.
- D2 as built, first half: the layer keeps the commits with their buffers' addresses
  (`pass/games_memory_for_the_gpu.rs`, then named `commits_of_the_game.rs`); the host asks the layer's address for every address a
  list of ours leaves open, at the list's insertion, and counts equal, different, none
  given by kind (a mapping of physical pages, a buffer of the host's own, across the end
  of a buffer) and two errors. The records the GPU reads counts from are not in this:
  they go through the host's bounded copy. Also counted, for D4's condition: pairs of
  mappings over the same pages of a section at two addresses, and those with both used.

### D4, the page (24 Dec, before code)

**Two forms, and what each fails at.**
- One buffer a mapping (the addresses the game mapped): carries the 13 runs and the pieces
  of the 32-bit arena. Fails where the same pages stand at two addresses and both are
  used: two buffers over the same pages (D6).
- One buffer a section (the host's D7): carries every alias, since one buffer at several
  offsets is exact. Fails at the 14 runs: their pages lie side by side in the game's
  addresses only, and a buffer bound as one range must be one piece.

**What the host does with that conflict today.** It has both, side by side: an address
that lies in one slice goes to the section's buffer; a range across slices gets a third
buffer over the addresses of the run, over pages the section's buffer also holds. That is
D6's case and the host knows it: its switch `WINMAC_METAL_CANONICAL_SPANS` routes every
address inside such a run through the run's buffer instead ("avoiding Apple Silicon cache
incoherency across aliased buffers over the same physical pages", its source). The switch
is off in our runs (not in the log of seams150), so today the two buffers stand together,
and a pass that reads one part of a run through the section and writes another through
the run's buffer can lose the write. Nothing we compared shows it; nothing proves it
absent.

**What the counts say so far (seams152).**
- Of 2,411,659 addresses our lists left open, none crossed the end of a wrap of the
  host's. So every vertex and index buffer we name lies whole in one commit or in one
  slice, and for the lists **one buffer a section carries all of it**.
- The 14 runs are therefore no matter of the lists' addresses. One is a buffer view in a
  heap slot (the 32-bit arena); what asks for the other 13 is not read, but it is not a
  buffer bound by a draw of ours.
- "3,276 pairs with both used" means both were named at some time since they were
  mapped, not in one command buffer, and it does not say that the GPU writes through
  either. Patch 0077 counts closer: how many of them lie in the pool where the game's
  render targets share pages (textures, which no buffer of ours stands over), how many
  were last named in one frame or the next, and of those how many outside that pool.
  **Not counted: a GPU write through either.** The host keeps no mark of writes for a
  wrap; they come from views for unordered access and from copies, at several places of
  its code. With the form below the count is not needed to choose; it would only say
  whether the host's present conflict is live.

**The form that carries both: one buffer for a page, found through the page.**
The game names memory by address; the GPU's hazard is by physical page. So the layer's
table is kept by page of a section, and an address is resolved in two steps: the mapping
it lies in gives the section and the offset in it (told by the host's notices of map and
unmap, as D4 already says); the page of the section gives the one buffer that stands for
it.
- By default that buffer is the section's: aliases are exact (D7), and this is all the
  lists need.
- Where an object must be bound as one range over pages that are not in one piece in
  their section (the 13, the arena), a buffer over the addresses of that run is made,
  and it **takes the pages**: from then on every address that leads to one of those
  pages, through whatever mapping, resolves into the run's buffer. One page, one buffer,
  at any time. That is what the host's switch does for lookups; here it is the rule, and
  it holds for aliases too because the table is by page.
- Programs that reach memory by an address they compute go through the table the shader
  translation reads, one entry a 64 KiB page: it names a buffer for each page, so it
  takes the same owner and needs no run.
- The moment a run's buffer takes pages that lists already on their way read through the
  section's buffer is the one place two buffers meet. The host has the same moment. The
  layer counts it (a run made over pages a list recorded in the last frames named) and
  for the arena refuses a growth loudly, as decided.
- A run over pages that already belong to another run's buffer in part: refused and
  counted; not seen.

(Weighed again below, "D2 and D4 after seams157 and seams159": the simpler form, one
buffer a map call, is taken for D4a.)

**In steps.** D4a: the sections' buffers and the table by page, addresses of the lists
exact against the host's late addresses (the 1.3 million of seams152); deletes the late
address and `keep_for_a_list` whole. D4b, with E, since the runs are asked by views in
the heap: the run's buffer that takes its pages, and the page table programs read (D5).
Until D4b the host's third buffers stay as they are, beside its section buffers.

**Open, said plainly:** what asks for the 13 runs; whether the game maps over a standing
run; the cost of a section's buffer in wired memory when the layer makes it (the host's
D7 measured 7 GB wired for 7 GB of sections once used).

### D2 and D4 after seams157 and seams159 (24 Dec; one road, one drive each)

**The set, as it ran (seams157).** Commits resident 2 of 9, 3,371 MiB, both entering by
"a page of it is named in the page tables" (frames 0 and 58); seven stay out. Wired late
in the drive 17.9 to 18.3 GiB, against 16.4 to 16.7 with the switch off and 19.2 to 19.7
with all nine in: about 1.4 GiB came back, about 1.6 remain. The 16 GB M4 stays open.

**The kinds of addresses a list of ours takes of the game's memory are three**, and the
forecast above counted only two. Read in the code: an address is left open at the
vertices of a draw, at its indices, and at the record a step of ours reads before the
pass (the twelve bytes of threadgroup counts of a mesh draw, in a buffer of the game's:
`mesh_draw` with `copied_by_a_step`). The third kind was not given the layer's address
in patch 0076, and it is most of them: in seams157 the layer resolved 978,960 addresses
in commits, wrote 233,235 itself (vertices and indices) and the host was still asked
for 745,725; in seams159 1,222,487 = 291,966 + 930,521. So the 745,725 were records of
steps, and of the 1,273,061 in mappings all but the 6,673 vertices and indices were too.
Not counted by kind in those drives; from now on the report has the three kinds apart,
written and left open.
- **Carried now** (no patch of the host's, no ABI): the step's read takes the layer's
  address where the record lies in a commit. The host's "equal" count must go to 0 in the
  next drive; what stays for the host is in mappings only.
- **Not addresses in a list, and not in these counts:** the records of counts the host
  bounds (draws and dispatches from a record where no step of ours copies it: the list's
  word gets the address of the host's copy), and the addresses the host writes into the
  argument bytes it stages. The first ends when those draws and dispatches are made by a
  step of ours, the second with B. **So D4a deletes the open address of buffers and
  `keep_for_a_list` for buffers, not `keep_for_a_list` whole and not `Address::Late`:
  both stay for the host's bounded records until that step.**
- The sentence above, "every vertex and index buffer lies whole in one slice", holds for
  the third kind too (0 of 2.4 and 2.3 million across the end of a buffer of the host's),
  but D4a is measured by records of steps: they are 99 in 100 of what stays late.

**Aliases (seams159, patch 0077).** 89,341 pairs of mappings over the same pages; 3,276
with both named at some time, all 3,276 with one in the pool where the game's render
targets share pages; 3,158 last named in one frame or the next, of those outside the
pool 0. On this road no page outside that pool is reached through two mappings.

**The form, weighed again.** The table by page and the takeover were there for two
cases: pages at two addresses, and ranges over pages not in one piece of their section.
- The first is the targets' pool alone, and what stands there are textures, which are the
  layer's already. Taken out by name: no buffer of ours over the pool; an address of a
  list into it, and a page outside it that two mappings show with both named, are
  counted loudly and the list left to the host while there is one. How the layer knows
  the pool without the host's word (from the memory its own target textures stand at)
  is to be agreed with C.
- The second comes from the word "section", and a section is the host's, not the game's.
  The game knows page numbers and addresses: it asks for pages and maps n of them at an
  address with one call. Sections are how the host backs page numbers (with its lazy
  pool, sections of a few pages), so "not in one piece of its section" says nothing of
  the game. In the game's terms the simple form is **one buffer a map call**: the range
  one call mapped, standing until the game unmaps it or maps over it and the last list
  from before has run. That is the book of commits with a second source, with no
  section, no table by page and no takeover.
- For the lists it is enough whatever the runs are: a view of the host's is a piece of
  one call, and no address crossed the end of a view, so none crosses the end of a call.
- For the 13 runs it is enough only if each run was mapped by one call. **Not known.**
  The host's log shows wraps of one page each, which says nothing: its small sections cut
  one call into many views. Reading the game for its callers did not give it quickly.
  Patch 0079 (a count, with `WINMAC_MEMORY_KINDS=1`) makes the host's line for each run
  say in how many calls the game mapped it.
- The 32-bit arena is three calls and one view by what was seen: the named exception
  stays (one buffer over the mapped run, a growth counted and refused loudly).

**So:** D4a is one buffer a map call, for the lists' addresses, in either case. D4b's form
follows the count: if each run is one call, the same buffers carry the views and there
is no takeover at all; a view asking a range across calls is then counted loudly and
left out, and the page form is not built. If runs are many calls, a range over several
calls' buffers needs one more buffer over the same pages, and then the rule below is
needed.

**The rule of a takeover in queue order (only if runs are many calls).** D6 bites inside
one command buffer. An address is written into a list when the list is recorded, and
recording order is not queue order, so "from now on the run's buffer" cannot be a rule
by the clock. The rule: a run's buffer is made when it is first asked, and it takes its
pages at the frame's boundary that follows; the present is the one point every list of
the frame stands before in the queue. In the frame of the asking the range itself reads
through the run's buffer and every other address through the calls' buffers: that frame
is the hazard, and a list of it that names a page of the run through a call's buffer is
counted loudly, with a GPU write through either apart. If that count is not 0 on the
roads driven, the layer cuts the command buffer between the two, which it can only do
with its own order of submission. No code before the count of 0079.

### The blocks, read in the game (24 Dec, after seams162)

**seams162 (one drive).** D2 is done: nothing in a commit is asked of the host any more
(equal 0; written by the layer: vertices 49,317, indices 214,744, records of steps
1,045,776). Left open, not in a commit: vertices 7,811, indices 0, records 1,592,749.
Every one of the 13 runs was mapped page by page (182 calls for 11.4 MiB, 384 for 24,
576 for 36); the arena in 3 calls. **So one buffer a map call is withdrawn**: the call is
one level too low. Wired 18.1 GiB, set 10.4 GiB.

**Who calls the map (read; addresses of this build, for the reader only, none in code).**
The game reaches `XMemMapPhysicalPages` from five functions:
- `+0x1e6c110`: start-up. Asks for all pages of a pool at once and maps them with one
  call. Not page by page.
- `+0x2473e20`, through a wrapper that maps one page: **the one that makes the runs.**
  It is given a list of entries of 24 bytes (a resource, its size, and where its address
  is written back) and a step of first and last use for each. For each entry of 64 KiB
  or more it takes free pages from one shared stock, maps them one by one at addresses
  side by side, then places the resource at (address, size) by one call (`+0x131a270`,
  called from nowhere else), and when the entry's last step is passed gives its pages
  back to the stock for the entries that follow. That is the game's allocator of the
  resources that live for a part of a frame: the pool where its render targets share
  pages, and buffers lie in it as well as textures.
- **All 13 runs lie inside that pool** (seams162: the pool's 2,069 MiB from 0x8f25810000,
  the runs from 0x8f4e530000 to 0x8f929a0000; the same in seams150). So the runs are not
  a matter outside the pool: they are the pool's buffers, each placed whole by the
  function above, and pages shown twice are its sharing by time of use.
- `+0x2216940`, called from `+0x4c030`: one page at an address, counted by use. A
  reservation of items of one size where a page is mapped when the first item in it is
  taken (a count of 16 bits a page). **These grow and shrink by pages while they stand**;
  the count is how the game tells it. Whether the GPU reads them is not known.
- `+0x1e86440` (five calls, with ask and free) and `+0x2473090` (unmaps four ranges and
  frees: the end) are not read.

**What follows for the form.**
- In the pool the block is the game's own: an entry, placed at an address with a size by
  one function, after every page stands. No run, no takeover, no table by page: one
  buffer an entry that is a buffer, as the textures there are the layer's already. The
  seam is in the game (the place call, by discovery), and no patch of the host's is
  needed for it.
- A buffer there need not stand over the game's pages at all if only the GPU reads and
  writes it: it lives for a part of a frame. Whether the CPU touches these buffers is to
  be read before the buffer is made over the pages or apart from them.
- **Not known, and it decides D4a:** where the 1.59 million open records and the 7,811
  vertices lie. Records of mesh threadgroup counts are what a compute pass writes, so
  the pool's buffers are the likely place; then nearly every open address is into the
  pool and "the pool taken out by name" would take out D4a itself. One count says it:
  the host's "none given: in a mapping" split by in the pool and outside it, with the
  map calls standing, in all and outside the pool (patch 0082).
- When the entries are placed (once, at every change of resolution, every frame) is not
  read; the runs' buffers were made once in each drive.

### The block is the buffer of sga (24 Dec, read after the above)

The place call `+0x131a270` is no new function to discover. It asks what the resource is
and goes on to one of two functions the description has had from the start:
`texture_create(texture, data)` or `buffer_create(buffer, data)`, sga's own makers, with
`data` naming the memory (an address and a size) where the caller has it already. The
allocator of the pool is a caller of sga, above it; the layer stands at sga.
- (Corrected below, "D4a as built": the records of mesh draws are not of a buffer of
  sga.) So at the layer's level the block has a name already: **the buffer of sga**. It says
  where it begins and how long it is, from `buffer_create` to `buffer_release` (both
  located, the second by its shape), and whether its memory was given to it or is its own
  (`resources::resource::WhoseMemory`). Every address a list takes of the game's memory is
  of such a buffer: the vertices and indices a draw has bound, the buffer a record lies
  in. No map call, no run, no page: a buffer of the pool mapped by 182 calls is one buffer
  of sga.
- Why commits came first and still stand: one commit holds very many buffers of sga (a
  million addresses in commit 2), and one Metal buffer a commit carries them all. Outside
  the commits the open question is only how many buffers of sga the open addresses are
  of, and how large.
- **Counted now, in the layer alone, no patch:** for every address left open, the buffer
  it is of (start and length as sga has them). Report rows "open addresses: ...":
  distinct buffers, new and named since the last report (whether the same ones come
  every frame), by kind, the smallest, middle and largest, the lowest start and highest
  end in MiB of the game's addresses (to hold against the pool's range in the host's
  log), and buffers that begin inside another.
- Not built, waits for that count: hearing `buffer_create` and `buffer_release` for the
  buffers whose memory was given (how many stand, which overlap while both stand); the
  first and last step of an entry, which only the allocator above sga knows.
- Not read: when the allocator places its entries; whether the CPU touches the pool's
  buffers. If only the GPU does, a buffer of sga in the pool could be memory of our own
  (a placement heap of Metal, shared by the game's own steps) instead of a buffer over the
  game's pages. Not built before the count.

### D4a as built: the layer hears the mappings (24 Dec, after seams166)

**seams166 (one drive), and a correction.** Open: vertices 7,022, records 1,702,616,
indices 0. All between 11 and 121 MiB of the game's addresses: inside the game's
reservation of 32-bit graphics memory (the arena, from 0xb10000, three map calls), and
none in the pool (from 0x9a36300000 in that drive). The count said 247,974 "buffers", the
middle one of 12 bytes: **those are no buffers of sga.** The section above says every
address a list takes is of a buffer of sga; that is wrong for the records. A mesh draw's
record is given to the game's function as an address in memory the game fills itself
(`RecordLies::AtAnAddress`), and the count took the record's own twelve bytes for the
buffer. So for the lists the pool, its blocks and the book of sga's buffers do not
matter (the book is kept on the branch `book-of-sga-buffers`, not merged), and what the
views of the heap need of the pool belongs to E. The count of 7535227e is deleted.

**Why no buffer of the layer's over the arena.** The game's physical pages are given by
the host's memory (`XMemAllocatePhysicalPages`), which stays the host's (docs/goal.md), and in
our runs they are the memory of a Metal buffer from the moment the game gets them (the
host's sections, its D7). A buffer of the layer's over the addresses the game maps them at
would be a second buffer over the same pages, D6's case made by us. Commits are another
matter: their pages are plain memory until somebody makes a buffer over them, and that is
the layer's (D1). So for mappings the layer makes nothing; it hears.
- **Heard** (WinMac patch 0083, no ABI): every view of physical pages that comes to stand,
  with where its section's buffer has it, and every view that goes. Kept by address in a
  second book of the kind the commits have (`MAPPINGS` in
  `live/commit_buffers_of_the_layer.rs`). That is thousands of entries (the pool's pages
  among them) and no buffer.
- **Compared first:** the host's check of the addresses of our lists asks the layer as
  before, and the layer now answers for mappings too. "The layer gave none: in a mapping"
  must go to 0 and "equal" take its place, none DIFFERENT.
- **Then answering,** with the switch `addresses_in_mappings_by_the_layer=answer`: a run
  writes the address itself where one mapping holds the bytes whole. Each time it tells
  the host which mapping the list reads, by the word it has for commits, because the
  host waits for the GPU at an unmap only for a view it knows was read, and makes a lazy
  section resident by the same word. The switch is deleted after a clean drive, with the
  check.
- **What then goes:** the open address of vertices, indices and records of steps, and
  `keep_for_a_list` for them, once a drive shows none left open. `Address::Late` and
  `keep_for_a_list` stay for the records the host bounds.
- **Not touched:** the host's third buffer over the run of the arena's three views, which
  its view in the heap asks for. Our lists do not read through it (they read through the
  sections' buffer, as the host's late address did). It is D6's case inside the host
  where a program writes through that view, and it is E's to end, with the heap's views.
- The host's notice is of its views, one for each run of pages of a section, not of the
  game's map calls. The game's own word would be the call; the views are what has an
  address for the GPU. It is replaced when the layer has the memory's border itself.

Not ours in any of these steps: the streamed arena (the host's own allocator while
`WINMAC_MIPS_ON_CARD` is on) and the texture pool. D2 counts how many addresses of our
lists fall there; if any do, late addresses stay for those until the streamed textures are
ours, and the page says so then.

New from the host for D (small, its side only answers): the notice of a commit and of a
free, and of a section made, mapped and unmapped. They stay: the loader is the host's.

## D2 and D4a finished: the open address of buffers is gone

Runs of 24 Dec, both with every seam of the drive:

| run | what | result |
|---|---|---|
| seams167 | mappings heard, addresses compared with the host's | equal 1,436,306, different 0, "the layer gave none: in a mapping" 0, every ERROR row 0; mappings standing 33,169, of them read by lists 2 (127 MiB); 18,009 passes compared, 0 judged |
| seams168 | the layer writes addresses in mappings too | left open 0 for vertices, indices and records; written in commits 50,660 / 221,980 / 1,103,959, in mappings 9,986 / 0 / 1,609,980; no GPU error; 17,209 compared, 2 different at +0x5215856 (the known noise: ours beside ours differ too), 0 judged; picture clean; wired 18.0 GiB, residency set 10.6 |

Deleted after them (layer and WinMac patch 0084):

- the open address of a buffer and of the record a step reads: `MemoryOfTheGame::Buffer`,
  the host's `keep_for_a_list` for bytes, the host's late words and their fix at every
  submission (`LateWord`, `fix_seams_words`, `Fix::SeamsWord`);
- the compare of addresses (`address_by_the_layer`, `AddressesAgainstTheHosts`, the
  host's `an_address_of_a_list`) and its rows;
- two of the three switches. `commit_buffers_of_the_layer=answer` is the one left: it
  turns on the buffers over commits, the hearing of mappings and the writing of addresses
  together. None was not possible: with no switch the host would take buffers of the
  layer's in every run, also where every seam passes, and the plain run would no longer
  be WinMac alone. The switch goes when no list of the host reads the game's memory.

What stays late is only what the host bounds: the address of its bounded copy of a record
of counts (`RecordOfTheGame`, `LateAddress`, `keep_for_a_list`). It goes when draws and
dispatches from a record are bounded by a step of ours.

Bytes in neither book: the draw is refused (`DrawRefused::InNoMemoryTheLayerHasAnAddressFor`),
counted by kind in the report of the switch ("REFUSED, in no commit and no mapping the
layer keeps"). seams168 had none; a run that shows one is read before anything is added.

The book of mappings holds every view the host tells (33,169 standing) though lists read
2. No rule was found that keeps it to what lists can name without a size or an address of
the game in code: the views lists read are told apart from the pool's only by where they
lie. It is an ordered map, a look-up is one step down it, and it goes with the host's
memory of physical pages; left as it is.

The book was renamed: `pass/games_memory_for_the_gpu.rs`, `GamesMemoryForTheGpu`, a range
that stands or is gone; two books of it, commits and mappings.

## Step B: the argument bytes (a page before code, 24 Dec 2026, after D)

Read for it, all in WinMac at recorder 7cd7b99: `list/metal/bindings.rs` (`arguments_into`,
`user_value`, `root_view_value`), `list/metal/seams_pass.rs` (`stage_arguments`), the
constants of `winmac-shader/src/emit`. In the layer: `reading/argument_fields.rs`,
`metal4/src/arguments.rs`, `live/watching_draw.rs`. Not read: `descriptor/metal.rs` (the
heap's twin: pairs, strides, marks), `metal/pages.rs`.

### B.1 What one call of `stage_arguments` does today

The layer hands over what is bound (table word, buffer address or constants, by parameter)
and gets back bytes, two heap addresses and an opaque thing (`StagedBytes`). Inside, the
host does five things, of which only the first is "the bytes":

1. **Writes the bytes**: the parameters the stage sees, in the order of the root signature,
   constants at 4 bytes a word, every other parameter 8 bytes at a multiple of 8, the
   static samplers' table last.
2. **Notes late fills** for words that hold where memory of the game is (three kinds, B.2),
   and fixes them again at every submission.
3. **Pins** the memory those words name into the list's open segment, and names its pages
   for the page table the programs read memory through.
4. **Makes heap entries** for every slot of every table the stage reads that has none yet
   (the lazy mirror of section 3), and notes depth textures and textures read back.
5. **Keeps for the checks** what the stage reads (`resources_read`).

B is about 1 and 2. 3 goes with D5 and E, 4 is E, 5 goes with the checks. So **B does not
end the call**: the host still stages for every draw until E, for its side effects. B
changes who writes the bytes and makes the rest of them a list with names.

### B.2 Every word, who writes it, and whether the layer knows it

A stage's bytes have two kinds of place. **A word of the constants** (4 bytes), which the
translated program lists one by one (its "user data": which word, of which parameter,
which piece). **An address** (8 bytes), one for every parameter that is no block of
constants.

| word | what stands there | written by | the layer knows it | late fill today |
|---|---|---|---|---|
| constant | a root constant of the game | the game's value, copied | yes: `FieldSource::Constant`, equal field by field in 1,260,546 draws (seams168, `draw_argument_fields`) | none |
| table place | byte offset of the table in its heap: the game's table word less the word the heap starts at | the game's value less a number of the host's (the heap's start, the same for a run) | yes: `FieldSource::TablePlace`, same count; the heap's start is asked of the host until E | none |
| address half | low or high half of a root buffer's address in the game's memory, for a program that reads the game's memory through the page table | the game's value | yes: `FieldSource::BufferAddressHalf` | none |
| thread count (corrected after reading, see B.7: a hole, with ray tracing) | the threads of the dispatch in one dimension | the host, from the dispatch | the counts yes, the layer records the dispatch. Not read: how the host's staging for a list of ours comes by them (its bindings are made new for every stage), so whether today's bytes hold them at all is the first thing the compare shows | none |
| root view, index | heap index of the raw view of the mapping that holds a root buffer's address (and +1 for a written one) | the host: its pairs in the heap's twin | no: an entry of the heap, E | `PairIndex`, at every submission |
| root view, offset | the address's offset in that mapping | the host: its mappings | the offset in a commit or a mapping is in our books since D; it must be the offset in the same buffer the index names, so it goes with the index | `WrapOffset` |
| frame seconds | time between the last two presents, f32 | the host, its own addition in place of a word of the game's | no; belongs to present (A) | none |
| quad mask | the game's mask of a 2x2 quad, set by a list method | the host, from a call of the game it hears | the value yes: the layer reads the game's quad mask as state (`translation/not_expressed.rs`); it does not write it into bytes | none |
| words of replaced programs | the host's own numbers for programs it replaced | the host | no, and not ours: a stage with one stays the host's | none |
| address: root constant buffer, root buffer | GPU address of the game's address | the host's mapping; a stand-in buffer of its own where nothing is mapped or the address is 0 | the address yes, since D (the two books); the stand-in no | `Gpu`, at every submission |
| address: strides by slot | the table beside the heap of views | the host | no: E | none |
| address: page table, bitmap of written pages, view addresses by slot | how programs read the game's memory by address | the host | no: D5 and E | none |
| address: marks by slot, bitmap of writes | the host's tracking of writes | the host | no; whether a heap of ours needs them at all is a question of E | none |
| address: ray structures, their positions | Metal structures | the host | no: with ray tracing, last | none |
| address: static samplers | the table of the stage's fixed samplers | the host, once for a pipeline | no: C | none |

Beside the bytes: the addresses of the two heaps (`Heaps`): the host's until C and E.

So of the kinds of word the layer can write four today: constants, table places, address
halves, and the address of a root buffer. The first three are already proved equal for
draws; the fourth is D's result applied to one more reader. (The first version of this
page counted the thread counts too; B.7 says why they are a hole.) Everything else is a word the host owns until the step named in the row.

### B.3 The form

**A layout, asked once for a pipeline's stage, in our words.** An ordered list of the
parameters the stage sees; each is constants (a word count, and for each word that carries
something its source) or one address (its source). Sources are the rows of B.2, as an
enum of ours: the five the layer writes, and one `OfTheHost(kind)` for each of the others,
so that a report can count them by name. Where the layout comes from: the translated
program and the root signature, which are the shader translation's, the one part of WinMac
that stays (GOAL). So this question to the host does not end; it moves to wherever
pipelines come from. The rule of placing (4 bytes, 8 at a multiple of 8, samplers last) is
already in `metal4/src/arguments.rs` (`ArgumentLayout`), unused in the running layer; B
uses it and deletes what of it B does not need.

**The layer writes its own bytes** from the layout and what is bound. Words of the host
are holes.

**Exact first, as decided.** At the same call, against the bytes the host made: every byte
that is no hole must be equal; holes are counted by kind; the bytes' length must be equal;
a root buffer's address is compared too and "the host put a stand-in" is counted apart
(address 0, or nothing mapped). No timing between the two: both are made at one moment
from one state. Dispatches and draws both.

**Then answering:** the layer's bytes go into the list, and the holes are filled from the
host's bytes of the same call (copied by offset; the host has staged anyway, B.1). The late
fills of the host that fall on words the layer wrote are dropped by the layer when it
gives the staged thing back; those on holes stay. For that the opaque `StagedBytes` gets
one question of ours: its late fills by byte offset, which the checks ask already
(`late_fills_of`).

What stays open after B, each with its end: the holes (C: static samplers; E: root views,
strides, view addresses, marks, the heap's start, `Heaps`; D5: the page table; A: frame
seconds; rays), the host's call itself (E), the stand-in for unmapped memory (E: what a
program reads where the game bound nothing is a null entry of ours).

### B.4 What B deletes, honestly

- `StagedBytes` as opaque bytes: after B the bytes are the layer's and the host's part is a
  list of named holes.
- The late fill `Gpu` for the layer's lists (a root buffer's address is written once, as
  every other address since D).
- `reading/argument_fields.rs` as a check and the two reports `draw_bound_arguments` and
  `draw_argument_fields`: their work becomes the writing itself, compared whole.
- Not deleted: the host's staging call, pinning, lazy entries. B is small because of that,
  and it is the frame C and E write into: C fills the samplers' hole, E the rest.

### B.5 Size, and the WinMac patch

- Layer: the layout type and the writer about 250 lines (the placing rule exists), the
  thread counts and root buffer addresses about 50, holes and answering about 80.
  Check, apart and deleted with its proof: about 150. Against that go
  `argument_fields.rs` and the parts of `watching_draw` that judge fields (about 300, to
  be counted when they go).
- WinMac: one patch (0085; 0084 was the deletion of late words), about 130 lines: the
  layout of a stage in the host's `seams_pass` types and its pass-through in the app. No
  bridge change, so no ABI number.
- Runs: one comparing, one answering.

### B.6 Open, to settle while building, by reading

- The length the host resolves a root buffer with (the rest of the game's buffer that
  holds the address, bounded) decides only whether it finds a mapping; ours needs the
  bytes the program may read to lie in one buffer. Commits are one buffer whole. For a
  view of a section the range can cross its end; the compare counts it ("ours none: the
  range crosses a view"), and those stay holes until E.
- Whether any program of the drive reads the quad mask or frame seconds: counted by the
  layout's sources in the comparing run, not guessed.
- A choice for the coordinator: B could also be folded into E (write bytes and entries
  together). Against it: B's compare is cheap and exact today, at one moment, and E's
  compare is of pictures; proving the bytes first keeps E's failures to the entries.

### B.7 As built (24 Dec 2026; WinMac patch 0085, no ABI number)

- **The layout** is `seams_metal4::arguments::StageLayout`: the parameters a stage sees in
  order, each a block of words or one address, each word with its source; or "of a replaced
  program". It lives in the Metal crate beside the placing rule because it is the
  contract of the translated programs and names nothing of the game image, of the host's
  lists or of its descriptors. The host makes it from its translated program when first
  asked and keeps it in its pipeline (`PassHost::layout_of_stage` gives an `Arc`). When
  pipelines are ours the same type is filled by whoever asks the shader translation.
- **The writer** is `pass/argument_bytes.rs`: `write` (layout, what is bound) gives the
  bytes and every word with who wrote it; `staged_arguments` is the one door both
  recorders stage through (`render_run`, `live/compute_pass`). The host stages first, as
  before; then the layer writes; in `answer` the list gets the layer's bytes with the
  holes copied from the host's, and the host forgets its late fills on the addresses the
  layer wrote (`PassHost::forget_late_fills_at`).
- **Holes** (`Hole`): each has a name and the step that ends it (`ended_by`): E (root view
  index and offset, a root buffer the game bound nothing for or that lies in no memory of
  ours, strides, view addresses, marks, writes), D5 (page table, written pages), C (fixed
  samplers), present (frame seconds), draws under a quad mask (the quad mask), ray tracing
  (thread count, ray structure).
- **The check** is `checking/argument_bytes_compare.rs`: every word the layer wrote against
  the host's word at the same call; the first difference names the kind, the byte, the
  source and both numbers. A hole is not compared, and a word whose value could change
  between two moments (frame seconds) is a hole.
- **The switch** `argument_bytes_of_the_layer` (`compare` or `answer`,
  `live/argument_bytes_of_the_layer.rs`). Its report is the to-do list: words the layer
  wrote by kind, holes by kind with their step (words in all, and stages that have one),
  stages without a hole, stages of replaced programs left whole to the host, equal and
  different by kind. Goes when `answer` is proved; then the compare goes together with
  `draw_bound_arguments` and `draw_argument_fields`.
- **Asked of the host besides, each with its end:** `start_of_the_heap_holding` (the word
  a heap starts at, for the place of a table; ends with E).
- **The thread counts** (read in WinMac, not measured): a program reads them only in a
  second "thread form" of its translation, which only the structure builder's pipelines
  have, and the host swaps to that form only for a dispatch that arrives counted in
  threads. A list of ours always gets the normal pipeline, whose program has no such
  word. So today's bytes of ours hold no thread count and need none. In the layout it
  is a hole of ray tracing.
  **Open point of the ray step:** with rays on and the builder running, a builder dispatch
  counted in threads that passed sga's `dispatch` and was not kept by a rule of the host
  would have been recorded by the layer with the game's thread numbers as groups. The
  layer reads no such flag. seams165 (rays on) had no GPU error and 0 differing record
  dispatches, which does not prove it. Until the ray step, patch 0085 makes the host keep
  every dispatch of a pipeline that has a thread form (its rule
  `HasAFormCountedInThreads`, counted with its other kept dispatches).
- **Root buffers:** the layer asks its books for the first byte of the buffer; how far a
  program reads is not told to it (nor does the host's length change the address it
  writes). The books count these as a fourth kind (`ReadAs::ARootBuffer`), also in
  `compare`, where asking already makes a commit resident and counts as a read of it.
- **Not tested but by the run:** that the host's layout says exactly what its
  `arguments_into` writes: that is what the compare is for. Tested here: the writer, the
  filling of holes, the compare, and through `render_run` that a list gets the layer's
  bytes in `answer` and the host's in `compare`.

### B.8 Proved, and what was taken out (24 Dec)

**seams172 (`compare`):** 10,601,467 stages, every word of the layer's equal to the host's,
0 different of each kind, 0 of another length, both ERROR rows 0; 1,567,093 stages without
a hole. Words of ours: zero 93,023,823, constants 11,549,218, places of tables 22,423,736.
**seams173 (`answer`):** 9,796,688 stages of ours read the layer's bytes, every word still
equal, no GPU error, 17,538 passes compared, 0 judged different. Tag
`seams-own-argument-bytes`.

The holes of seams172, the to-do list of the next steps (stages with one):

| ends with | hole | stages |
|---|---|---|
| E | the strides by slot | 6,112,985 |
| C | the table of fixed samplers | 5,241,658 |
| E | the heap index of a root buffer's raw view, and its offset in it | 3,186,136 |
| E | the view addresses by slot | 33,642 |
| D5 | the page table of the game's memory, and the bitmap of written pages | 19,659 |
| present | the seconds between two frames | 935 |
| E, ray tracing, quad mask | marks, written views, ray structures, thread counts, quad mask | 0 |

Taken out with the proof, in one delivery (patch 0090):

- The check (`checking/argument_bytes_compare.rs`) and **the switch**: the layer writes
  the bytes of every stage it stages. `argument_bytes_of_the_layer` is now only the name
  of the report of holes, which goes with the last hole.
- The reports `draw_bound_arguments` and `draw_argument_fields`, `reading/argument_fields.rs`,
  `render/draw_arguments.rs`, the two fields of the description, and in the host what it
  kept for them (root arguments and bytes of the last draw, the note of the title's words).
- **Two kinds of word that never ran** (0 words in seams172), read in the translation:
  - *half of a root buffer's address*: only in a program that uses the game's memory by
    address **and** has a root buffer (winmac-shader `lower.rs`, `root_address`). Programs
    with the game's memory exist (the 19,659 stages above) but none has a root buffer; the
    askers are the ray programs (`image_bvh`). Now a hole, ends with ray tracing.
  - *where a root buffer is for the GPU*: only for a root parameter a program reads as a
    constant buffer (`root_cbv_handle`). Root buffers of this game are raw views (the
    3,186,136 stages, E). Now a hole that keeps the host's word and is counted, "ends with
    the first program that has one"; E does not need it. After E a draw with one is
    refused and counted, and the code comes then, compared.
  With them went the resolver in the writer, `ReadAs::ARootBuffer`, the root buffers' rows
  of `commit_buffers_of_the_layer` (and the residency at first read they brought), and
  `PassHost::forget_late_fills_at` with the host's function.
- **Replaced programs:** the row could count only in a launch with WINMAC_SHADER_REPLACE,
  which ours never set. `StageLayout` is gone: a layout is a `LaidOutStage`, and the host
  has none for a stage of a replaced program, which then shows in the ERROR row "the host
  staged and has no layout for" and keeps the host's bytes.

A stage whose host bytes are of another length than the layout says keeps the host's bytes
and counts in a third ERROR row.

## Step C: samplers (a page before code, 24 Dec)

Read: the game (`rage::sga`'s sampler table and its one function that makes a sampler),
WinMac `crates/winmac-gpu/src/sampler.rs`, `descriptor/metal.rs` (the sampler part),
`pipeline/layout.rs`, `winmac-shader/src/emit/sampler.rs` and `emit/mod.rs`, the bridge's
`make_sampler`; the kept draws and dispatches of `local/code-analysis/draws8` and `local/code-analysis/keep7`.
Not read: whether the game ever makes a sampler again at an index it used, and how many
it makes in a drive (not measured; C's first report says both).

### C.1 Which samplers the game has, and when

Two sorts, and no third.

1. **Fixed in a program.** The program carries four words for each (the console GPU's
   own sampler words). The translation lists them for the stage in the program's order.
   Nothing of sga's state names them. seams172: 5,241,658 of 10,601,467 stages have some.
   In 189 kept draws: 112 such samplers, 15 different.
2. **In sga's table of samplers, taken by index.** sga keeps one table of samplers by
   description (36 bytes, found again by a hash of them): a description not yet there gets
   the next index, is written into the table and made once, by one function (description,
   index) that turns it into the console's 27 words and gives them to the device with the
   place `start of the heap of samplers + index x 16`. At start one loop makes the
   predefined ones from a table in the image, at most 128, each at its own position. A
   program reaches one by an index that comes as data: in a root constant (the UI draws)
   or in a buffer. Kept draws: 162 uses, indices 0 to 105 (57 of them index 0), 12
   different descriptions.

**No tables of samplers.** sga's bound tables hold read views, written views and constant
buffers only (SGA-LAYER-SPEC, section on the table layout); no kept draw has a sampler in
a table. The layout rule knows the place of such a table (slot x 16); if a program ever
has one, the word is already ours (B writes places of tables) and the entry is in the
heap of 2.

### C.2 What the host does to a sampler on its way to Metal

Each a fact with its place. "Says it" = the game's own words already say it; "host" = a
decision of WinMac's that the layer has to take over or decide again.

| what | place | where it comes from |
|---|---|---|
| filters: point or linear for near and far; anisotropic makes both linear | `sampler.rs::console`, `descriptor/metal.rs::sampler_args` | says it (words 1, 2) |
| mip filter: nearest or linear, never "no mips"; with no mip filter the range of levels is cut to its first level instead | `console` (max = min), `sampler_args` (`1 + linear`) | says it (word 3); the cut is the console's rule |
| anisotropy 1 to 16, 1 when not anisotropic; anisotropic with point mips kept as it is | `console` (called with `true` on the Metal path) | says it (word 13) |
| a comparison sampler only for a real test (less to greater-or-equal) and only without minimum or maximum | `console` (`compares`) | **host**: the console compares by the instruction, with the sampler's function; Metal needs it in the sampler |
| minimum and maximum (reduction); the mip filter is made linear when near and far are linear, because Metal ignores the reduction otherwise | `sampler_args` (`promoted_mip`); set only from macOS 26 in the bridge | says it (word 5); the promotion is **host** |
| address modes; anything unknown is clamp | `console::address_mode`, `sampler_args` | says it (words 6 to 8) |
| border colour: Metal has three; white when red is at least a half and (alpha is, or green and blue are not), black when alpha is, else transparent black | `sampler_args` | **host**: the game says four floats, a custom colour is lost |
| range of levels: not-a-number is 0, negative is 0, the end not below the start | `console::finite_lod`, bridge `make_sampler` | says it (words 9, 10); the repairs are **host** |
| LOD bias, not-a-number is 0, kept between -16 and 15.98 | `console`, `quantize_lod_bias_s4_6`, bridge | says it (word 11) |
| where the bias goes: into the sampler in steps of 1/64 when the GPU has a sampler bias, else out of the sampler and into the third word of the entry, for the program to add | `descriptor/metal.rs::sampler_entry`; the bridge decides by GPU family and gives the translation a flag so programs do not add it twice | **host**, and it binds the translation: see C.4 |
| equal descriptions are one Metal sampler, kept for ever | `SAMPLERS`, `RecentSamplers` | host; the game already makes each of its own once |
| a slot never written: a linear, clamped sampler, never id 0 | `unwritten` | **host** |
| fixed samplers: the four words decoded (address modes by a table of eight, anisotropy 2^n at most 16, range in 1/256, bias signed in 1/256, border 0 to 2 and a custom one becomes transparent black); a comparison sampler only when the program samples with comparison through it | `emit/sampler.rs::from_words`, `emit/mod.rs` (`cmp_samplers`) | the program says the words; **which samplers compare is the translation's knowledge** |

### C.3 How a translated program expects them

- **The heap:** at table index 1 of every stage a buffer of entries of 24 bytes, entry n
  for sga's index n: (the sampler's resource id, 0, the bias as float bits or 0). 2,048
  entries; a program clamps its index to 2,047.
- **Fixed:** the last 8 bytes of the stage's argument bytes (B's hole "ends with C") are
  the GPU address of a table of the same entries, one for each fixed sampler of the stage
  in the program's order.

### C.4 The form

- **One description of a sampler in Metal's own terms** (`seams_metal4`): filters, mip
  filter, three address modes, comparison, reduction, anisotropy, range of levels, bias,
  border colour. Two translations into it in `translation/`, pure and tested: from the
  console's 27 words (the rule of `prototypes/first-layer/mtl4_entries.rs`, equal to WinMac's on 400,000
  random descriptions, written again here) and from a program's four words. They hold
  every row of C.2 marked host, each as a named rule.
- **A book of samplers** (`resources/`): description -> the Metal sampler and its id, made
  once, kept for ever (dozens). **The heap of samplers** is one buffer of ours, 2,048
  entries, all first set to the linear clamped sampler; entry n is written when sampler n
  is told. **Tables of fixed samplers:** one small table for each different list of fixed
  samplers, in a buffer of ours that only grows; its address is what the layer writes
  into the hole. Both buffers and the samplers are made by our native code with the
  device it has; the host keeps the two buffers resident as it does the buffers of
  commits.
- **Asked of the host, three things, each small:**
  1. the samplers the game made: (index, the 27 words), all made so far when the layer
     turns on (the predefined ones are made before it) and each later one as it is made.
     This is "resources and views" of GOAL point 3. What replaces it: a seam of ours at
     sga's own function (description, index), when WinMac's device goes; not built now.
  2. the fixed samplers of a stage, in the layout the translation already gives:
     `fixed_samplers: bool` becomes the list of (four words, compares).
  3. one word about the translated programs: whether they add the bias of an entry's
     third word themselves. The layer asks the GPU itself whether it has a sampler bias
     and minimum and maximum (`supportsFamily`, checked in the headers first:
     `docs/graphics-layer/hardware.md` says Apple10, and M4 is Apple9); where the GPU's answer and the
     translation's word do not fit, the layer does not answer and says so.
- **Size:** about 280 lines (description and two translations 110, book, heap and tables
  110, live part and report 60), 70 native, 120 of check; host patch about 60.
- **What the host loses for our lists:** the heap of samplers it gives (`Heaps.samplers`:
  half of `Heaps`), the table address at the end of the bytes (the hole closes, and of
  seams172's stages those with no hole grow from 1,567,093). At the end, with its
  graphics: `sampler.rs::console`, the sampler part of `descriptor/metal.rs` (about 330
  lines), `MetalPipeline::static_samplers`, the bridge's `make_sampler`.
- **How it is compared:** resource ids cannot be equal, descriptions can. For checks the
  host tells the Metal numbers it made a sampler with (its `kept_sampler` and
  `kept_samplers` exist). (a) every sampler told and every fixed sampler of every stage
  staged: our description against the host's, number by number, first difference as both;
  (b) `answer`: our heap and our tables in our lists, judged by the passes' pictures as
  every step. Rows: samplers told, different descriptions, entries written, an index told
  twice (and whether with the same words), an index past the heap, tables made, and the
  DIFFERENT rows by field. One switch in two modes; it goes with the proof.

### C.5 What waits for E

Nothing of a sampler depends on the heap of views: entry, table and bias are whole in C.
Left for E: `Heaps` itself and the host's staging call (C takes one of the two
addresses), and the lowest level a texture may show, which is in the view's entry and
not in the sampler.

### C.6 After the reading of the game's own code (24 Dec): what changes above, and two findings about the host

**What changes in C.1 and C.4.** The source of the table samplers is a seam of ours at sga's
own function (description, index), `sampler_make`, from the start; nothing is asked of the
host for them. Its three callers are the two branches of the lookup (a named sampler at its
own index, a new description at the next index of a counter) and a loop over the whole table
that makes every named sampler again when the bias they share changes. That loop is not
start-up: nothing makes a sampler before a thread of the title runs, and the seams go in
before any does. An index is therefore told more than once (the loop, and the lookup's path
for a named sampler whose description changed). Discovery finds `sampler_make` and the loop
(`samplers_make_again`) by shape and reads from them the places of the description's fields
and the table's entry count (128). Our translation is from sga's description; the console's
27 words and what the host made of them are the check's side only.

- The description, as `sampler_make` reads it: the filter word; three address modes; the
  bias; the anisotropy (five bits of its byte); the comparison function; four floats of border
  colour; first and last level. Written down, not derived: that the filter word is
  D3D12_FILTER's published number (the function uses the bits for anisotropic, linear when
  magnified, linear when minified and the shift to the reduction exactly so; the mip bit and
  the reduction go through two small tables in data). Not read by the function: byte 0 (the
  name of a named sampler, the lookup's) and one more bit of the anisotropy byte (the bias
  rule's: "takes the shared bias").
- Sizes: sga's 128 bounds the book (an index past it is refused and counted). The heap is as
  long as the translated programs' clamp of an index says, because the index reaches the GPU
  as data; entries sga has not named hold one plain sampler. The clamp and "programs add the
  entry's bias themselves" are one question to the translation, asked once.
- Minimum and maximum: the host logs each such sampler it makes, of either sort; seams173 and
  seams177 have no such line. No code: refused and counted, from sga's description and from
  the programs' words.
- The bias on a GPU without a sampler bias (M4): the translated programs add the third word
  of the entry; the sampler has none. With one (M5, M6): in the sampler. Never refused.
- The proof, in three steps: (a) compare, numbers against numbers, the two findings below in
  rows of their own, every other field equal; (b) answer with the host's descriptions fed to
  our book by the check, so pictures must be equal: proves heap, indices, fixed tables and
  the bias word; (c) answer with ours, bias and filter each turned on apart, pictures kept
  side by side. The words of the switch for (b) and (c) leave with the check.

**Finding 1: every point sampler of the game's table is bilinear in the host.**
sga's filter word says point or linear for each direction. `sampler_make` writes into the
console's words 1 and 2: 1 for linear, 2 for point, 3 for anisotropic.
`crates/winmac-gpu/src/sampler.rs::console` reads these words as "point 0, bilinear 1,
anisotropic point 2, anisotropic bilinear 3" and makes everything from 2 up an anisotropic
D3D12 filter (`let aniso = mag >= 2 || min >= 2`, filter `0x54`), which
`descriptor/metal.rs::sampler_args` turns into linear for both, with the description's
anisotropy. The game never writes 0. All 16 kept table samplers are linear, as this says.
To prove before step (c): that 2 is point on the console (a second witness from the game,
and what the console's hardware does with "anisotropic point" at a ratio of 1).

**Finding 2: the host drops the bias of every table sampler.**
The description's bias (the float between the address modes and the anisotropy, D3D12's
order) is written by `sampler_make` into word 12 of the 27 and word 11 is left 0.
`sampler.rs::console` takes the bias from word 11 (`let bias = f(11)`) and calls word 12
the "secondary bias", which it does not read. So the host's bias is 0 for every table
sampler (the kept ones all show 0). The game sets this bias on named samplers from one
global (the rule in front of `sampler_make`: a named sampler, the global not 0, and either
a flag not 1 or the sampler's own "takes it" bit). To prove before step (c): who writes the
global and with what value in a drive (logged once in compare), and that word 12 is the bias.

### C.7 Each claim of C.6 from the game, before step c (24 Dec; the numbers of a run are still to come)

**Is the game's "point" really point?** Three witnesses, none of them the host's decoder.

1. sga's description is written in the filter numbers of the API the game was made for, and
   the game's own function shows it: it tests bit 0x40 first (anisotropic), then 0x4 for the
   magnifying filter, 0x10 for the minifying one, 0x1 for the levels, and takes the reduction
   from the bits above through a table of eight entries whose values are 0, 0, 1, 2 for
   "none, comparison, minimum, maximum". The static initialiser of sga's table writes 0x15
   into all 128 entries, with anisotropy 1 and a last level of 12: in those numbers that is
   "linear, linear, linear", the plain default. A description with bit 0x4 clear is therefore
   a request for a nearest read by the meaning of the description itself. Our translation
   reads this description and never the console's word.
2. What the console's word 2 is: the function writes 1 where the bit is set, 2 where it is
   clear and 3 where the sampler is anisotropic. Read by another project (facts only), these
   are the GPU's own filter numbers: 0 point, 1 bilinear, 2 anisotropic point, 3 anisotropic
   bilinear; it makes a linear filter only of 1 and 3. The open driver for the same GPU
   family chooses "anisotropic point" for a nearest filter exactly when the ratio is above 1
   and plain point otherwise.
3. What hardware does with "anisotropic point" at a ratio of 1: one sample along the line of
   anisotropy, each sample a nearest read, so it is the nearest read. With a ratio above 1 it
   would be several nearest reads along the line, which is not Metal's nearest and not its
   linear either. So: nearest is right where the description's anisotropy is 1 (or the bit
   0x40 is clear, where the game's function passes the ratio on all the same: this is the
   open point). The report's row "told with a nearest filter / of them, with an anisotropy
   above 1 in the description" counts exactly these; if it is above 0 those samplers need a
   decision before c, and the translation's refusal `AnisotropicPoints` covers the case where
   the bit 0x40 is set too.

A fixed sampler that must be point (a read of numbers, of depth) is the fourth witness and
comes from the run: the rows "fixed samplers with filter when magnified nearest, the host's linear (expected)" and
"... DIFFERENT" of
`samplers_against_the_host` show whether the host turns those into linear as well. For the
fixed ones the words are the GPU's own, with bit 0 of each filter field as "linear".

**The bias.** The field is the float at +4 of sga's description (`sampler_level_bias`), in
the place the API's description has its level bias, between the address modes and the
anisotropy. Our translation takes that field, so which of the console's words it lands in
does not touch us; it matters only for the finding about the host: the game's function puts
it into word 12 and leaves word 11 zero; the host reads word 11. The other project reads word
11 as the bias and word 12 as a second bias of the hardware with 6 bits (two whole, four
fraction: -2 to 1.9375 in steps of 1/16).

Who writes it: one global float beside a flag byte, written only by one setter (flag, bias).
The setter is called from a small state object's method (state 0 gives a bias of 0) with four
callers, and from one more function with a constant 0. On a change the setter runs
`samplers_make_again`, which walks sga's table and has every named entry made again; before
making, the game's code puts the global into a copy of the description when the description
is a named one, the global is not zero, and the flag is not 1 or bit 0x20 of the anisotropy
byte is set. The seam hears these calls with the bias already in the description, so the
values of a run stand in the report's rows "told with the bias X" (up to eight different
ones). A value near -0.8 fits an upscale of our factor; another order of size would mean a
wrong field.

**Open, for the coordinator:** if word 12 is the hardware's second bias, the console clamps
it to -2 to 1.9375 and steps of 1/16. Ours clamps to -16 to 15.98 and rounds to 1/64 where
the sampler carries it (exact where the program adds it). For a value near -0.8 the
difference is below 1/60 of a level. Taking the hardware's range would be copying the
console; I left ours as the description says and name it here.

### C.8 What the runs said (24 Dec)

seams187 (`sampler_make=compare`): 86 samplers of the table told, 32 of them at an index
told before; 683 fixed in programs; every field equal to the host's numbers but for the two
findings: 8 nearest where the host is linear, none of them with an anisotropy above 1 (so
the open point of C.7 does not arise), and 32 with a bias of -1.7776 the host has not.
log2(1344/2304) - 1 = -1.7776: the level bias that goes with an upscale between those two sizes,
which proves the field and its meaning. Nothing refused, no minimum or maximum, every ERROR
row 0. Decided by the coordinator: our rounding to 1/64 stays, no clamp to the console's
sixteenths.
seams188 (`answer`, the book fed with the host's numbers): 4,969,217 stages read a table
of the layer's, the hole `FixedSamplers` 0, 16,587 passes compared, none different.
seams189 (three still runs: the host's numbers, the bias alone, the filters alone): no GPU
error, nothing refused, no visible fault at 900 wide. Bias and filters together, and
pictures at full size for the user, are the coordinator's next drive.

## Step E: the heap of views (a page before code, 24 Dec 2026, after C)

**[R]** read in source or in a report, **[I]** inferred, **[N]** not read yet.
Read for it: WinMac at recorder 58278f3 (`list/metal/seams_pass.rs::stage_arguments`,
`list/metal/bindings.rs::arguments_into`, `descriptor/metal.rs` as far as `entry`,
`unwritten`, `null_view`, `null_texture`, `buffer_view_made`, `needs_mirror`, `scan`;
`descriptor/host.rs::view_stride`, `view_kind`; the contract in
`winmac-shader/src/emit/mod.rs`, module notes "Heap indices" to "Write marks"). In the
layer: `reading/tables.rs`, `reading/bound_in_tables.rs`, `resources/view.rs`, `buffer.rs`,
`live/watching_table_fill.rs`, `live/games_context.rs`, sections 2 and 3 above, and
`docs/textures/texture-loading.md` 7.3 and 7.15. Not read: the host's `texture_entry_of` (how it comes by
a texture's view), its eviction of textures, `metal/pages.rs`; in the game: the build of a
table object, the two view makers, the allocator of the heap (all three are found, none
is described by discovery yet).

### E.1 What the host does for a draw of ours: today, and after E

Today, for every stage of every draw and dispatch of ours, one call of `stage_arguments`
[R]. The layer already writes the bytes (B) and names its own samplers (C); the host's call
is still made for what it does beside:

| what the host does in the call | why | ends with |
|---|---|---|
| writes the bytes a second time | the layer copies the holes out of them | the last hole of a stage (below) |
| for every slot of every table the stage reads: compares the game's record at the slot with what it mirrored, and makes the entry again where it changed (locks by stripe, the map of views, the texture's views, lists of which slot uses which mapping and texture) | its heap is a mirror filled at first use | E: our fill writes the entry when the game fills the table |
| resolves every root buffer to one of its mappings, notes three kinds of late fill, pins the mapping into the list's segment | its mappings come and go | E: a root buffer is a pair of entries of a commit buffer of ours |
| names pages for its page table | programs that read memory by address | D5 |
| notes depth textures read in the other form, textures to read back | its depth textures in two forms | C's depth textures as textures of ours |
| keeps what the stage reads for the checks | the check of passes | the check of passes (step f) |

**After E, at a draw of ours, the host is asked** (the list that should be near empty):

1. the pipeline of the game's pipeline object, and the layout of its stages. Both are the
   shader translation's and stay; both are kept with the pipeline, so the cost is a look-up.
2. for a draw or dispatch from a record of counts: its bounded copy of the record and the
   late address of it (`keep_for_a_list`, `LateAddress`). Not E's: goes when a step of ours
   bounds the record (README, "What stays late").
3. nothing else. No staging, no heap, no pin, no late fill.

And once for a pass, not for a draw: the place of the list in the order (`insert`,
`insert_pass`), and the texture of a target that is not ours (`texture_of_target`). Both
have their own rows in the README.

**What keeps a stage with the host's staging after each step of E** is exactly the list of
what stands behind its tables that is not ours yet (E.4), and the holes that are not E's:
the page table (D5; 19,659 stages in seams172), frame seconds (present; 935), ray
structures. So the measure of E is one row: *stages staged without the host*, with the
others counted by what stopped them.

### E.2 What a translated program reads (the translation's contract, fixed)

[R] One heap of entries of 24 bytes, indexed by the game's own slot number, every index
clamped below 2^21 (`HEAP_VIEWS`). Beside it, by the same index:

| table | a slot holds | read by | stages in seams172 |
|---|---|---|---|
| strides | one word: the byte stride of a buffer view there (not 0 for any buffer view: 0 means "no buffer here", and a program that took the index from data then reads the null buffer view instead), two bits for a typed view of whole numbers, eight bits of a gap | every stage that reads a buffer by element through the heap | 6,112,985 |
| view addresses | four words: for a buffer view where it is in the game's memory; for a texture view its width, height, levels and kind | programs that read a descriptor as numbers | 33,642 |
| marks, and the bitmap of writes | where a write through a view is noted, for the host's copying back | programs that write buffers through the heap | 0 |

Two fixed indices at the top: a null raw buffer view for reading at 2^21 - 2 and one for
writing below it. A root buffer of a program is read as a raw view too: the bytes carry
the heap index of a view of the memory that holds the buffer (the next index is the same
memory for writing) and the buffer's offset in it (the holes `RootViewIndex`,
`RootViewOffset`: 3,186,136 stages).

An entry: a buffer is (GPU address, the id of a texture buffer, byte count); a texture is
(0, the id of a Metal texture view, the least level as float bits). **The id may never be
0 where a program can make a typed read**: Metal faults or hangs there [R, the host's
notes at `null_view`]. So "nothing" is an entry too: a texture of 1 by 1 of the right type
and kind of number, or a texture buffer over zeros. The host makes these lazily by the
view's description; ours are made once, at start, for the kinds the game has (E.4).

The one question to the translation of C (`ProgramsReadSamplers`) grows by these numbers:
the clamp of the heap of views and the two null indices. Asked once, with the samplers'.

### E.3 Who writes a slot in the game, and what the layer hears there

[R, section 3 above and 7.15] The heap has two parts, and three writers:

| slots | writer in the game | the layer today | for E |
|---|---|---|---|
| a table made for a draw or a dispatch | the two fills (`table_fill`, `async_table_fill`: context, layout, where the records go), from what the context has bound | both are seams already (`live/watching_table_fill.rs`); the walk of a layout with what is bound in each slot exists (`reading/tables.rs`, `bound_in_tables.rs`); compute passes of ours call the game's fill themselves (`games_context.rs`) | after the game's fill has run, the same walk writes our entries at the table's slots. One writing for one fill of the game (161,609 in seams140), not one for a draw |
| a table object (a prepared table) | one function, into the copy of a pair that is not in use; two setters put it into a context | counted, not read (`tables_prepared_by_other_code`; 67,665 draws in seams140) | one more seam at the build; the walk is the fill's. The count at the second setter (is every object of a pair) comes with it [N] |
| a view's own slot in the pool | the first build of a view, its rewrite with a new first level, the record for "nothing" | C hears the three moments of streamed textures; the view makers in general are not seams [N] | written at the view's making; read only by programs that take views by number (E5) |

The CPU writes a table's slots while its list is recorded, and the slots were handed out
for that list by the game's own allocator; lists committed earlier read other slots. That
is the game's own order on the console and needs nothing of ours. A pool slot is rewritten
in place: for a texture whose bytes come by a blit of ours the change goes behind the blit
in the order of the queue (7.15 point 3), for everything else the CPU writes it at the
game's moment, as on the console.

### E.4 An entry, by what stands behind the slot

"An entry belongs to the view" (section 2) stays the rule: it is made from what the game
says of the bound thing, by whoever owns the Metal object, and the fill only puts it down.

| behind the slot | from the game (read today unless said) | the Metal object | whose it is today | step |
|---|---|---|---|---|
| constants: a buffer, or raw memory with a count | address and byte count (`BufferFacts`; the count's unit for raw memory, and a buffer whose address stands in the game's table of constant buffers, are to be settled by the compare [N]) | none: a place in a commit buffer or a mapping of ours (`GamesMemoryForTheGpu`, D) | ours | E1 |
| a buffer view without a format | the same, the view's range and its stride [N: the range of a buffer view is not read yet; `resources/view.rs` reads the parts of a texture view] | none | ours | E1 |
| nothing bound | which of the game's empty records the layout names (`empty_kind`) | one texture of 1 by 1 for each empty kind, of the layer's making, at start; type and kind of number from the game's ready records [N] | ours | E1 |
| a root buffer | its address (bound argument) | none: the pair of entries of the commit or mapping that holds it, above the game's slots | ours | E2 |
| a buffer view with a format | the same and the format | a texture buffer over our buffer, starting where the view does. The host copies such memory into buffers of its own and widens three-part formats [R, `fill_shadow_typed`]: which formats the game has, and whether Metal takes each as a texture buffer, is counted in E1 and checked in Apple's header before any is made | ours | E3 |
| a read view of a texture | resource, parts, format | a texture view | ours for the 119 colour targets (`target_textures_of_the_layer=answer`) and, with C's steps, streamed textures and depth; the host's for the rest | E3 for ours; E4 for the host's |
| a written view of a texture | the same (`resources/written_view.rs`) | a texture view that is written | as above | E3, E4 |
| a depth plane as numbers | which plane | a view of one plane | the host's two forms until C's depth textures | with C |
| a view taken by a number the program computes | nothing at the draw: the number is data | whatever the pool slot holds | every view the game has made | E5 |

**How the layer knows whose a thing is**: it asks its own books first, each in one place
and without a lock held long (C's point 3): the streamed textures (`entry_of`), the target
textures, the books of memory. "Not mine" from all of them means the host's. Nothing is
kept about the host's things.

### E.5 The form

- **Metal side** (`metal4/src/heap.rs` grows; knows nothing of the game): `ViewHeap`: the
  entries, the strides, later the view addresses, each one buffer of shared memory sized
  by the translation's clamp, zero at start, the two null buffer views and the "nothing"
  textures written once. It gives: `write(slot, entry, stride)` for the CPU; the buffer's
  handle and `byte_place_of(slot)` so that a list of ours can copy 24 bytes into a slot in
  queue order (C's point 1); the GPU addresses for `Heaps` and for the strides' word.
  Pairs for memory: `pair_of(buffer)` hands out two slots above the game's count for a
  commit buffer or a mapping when it is made, and takes them back when the range is gone
  and the last list that could name it has run.
- **Reading** (`reading/`, `resources/`; knows nothing of Metal): the walk of a layout
  exists. New: the pool (first slot and count where the game keeps them, a view's slot
  from the view object; C's point 2), the heap's start as the game's allocator holds it
  (today asked of the host, `start_of_the_heap_holding`, because the word the flush reads
  is 0x10000 off the host's [R, seams13]; which of the two the game's slot number counts
  from is the first thing to read), the range of a buffer view, the empty records.
- **Translation** (`translation/view_entries.rs`): from what stands behind a slot to an
  entry and a stride word, or "not the layer's" with the reason as a name. Pure, tested
  without the game.
- **Live** (`live/heap_of_views.rs`): hears the fills (and the build of a table object),
  asks the books, writes. One bit for a table, kept by the table's first slot: *something
  in it is not the layer's*. `pass/argument_bytes.rs` then knows at a stage, from the
  tables it names, whether the stage is free of the host: all tables clean, no hole left
  that is another step's. Such a stage is staged without `stage_arguments`; its `Heaps`
  are ours and the strides' word is ours. Every other stage is staged as today and reads
  the host's heap. One list of ours may hold both kinds: the heap is named per stage.
- **Two heaps stand while both sides draw**, as with the samplers: ours for stages that
  are free, the host's for the rest and for the host's own lists. Ours costs 48 MiB of
  entries and 8 MiB of strides. (Corrected in E.13: the entries are all touched at the
  start, since every slot is written with the entry of nothing.)
- **Switch**: `heap_of_views` with `compare` and `answer`; deleted when no list of the
  host reads a view (then this is how the layer has its heap). No second switch: the
  kinds of E.4 come in by steps of code, and what is not the layer's falls to the host
  by the bit, not by a word in a launcher.

**What C asked of E** (7.15, "What E must give for the rest"), each with its place:

| C's point | in this form |
|---|---|
| 1. the heap as a buffer a list of ours copies into, with the byte place of a slot | `ViewHeap`: handle and `byte_place_of`; from E1 |
| 2. the pool's first slot and count, a view's slot from the view object | `resources/view_pool.rs`, from discovery; built in E1 because the compare needs slot numbers, used by C from then |
| 3. at fills and table objects, the view of each record, and "the entry for this view now" | the walk gives the view object; `live/heap_of_views.rs` asks C's `entry_of` first. From E3 |
| 4. which lists must name a texture of ours in use | none. Metal 4 has no use lists; a texture must be in a residency set of the queue or the command buffer [R, `MTL4CommandQueue.h`, `addResidencySet`], and ours are made resident when made. What a list needs is that the texture is not let go before it has run: that is point 6 |
| 5. the host's entry at the same slot while both stand | `HostChecks`: the host's entry at a slot after its own staging, with the range of memory it named. Code of the check, leaves with it |
| 6. the number of the last list committed before a moment, for lists of every kind | not E's to make: it is the order of submission's (`finished_up_to` exists for lists of their own). E uses the same number for giving back pairs. One question to the host, named in the README's row of `insert` |
| 7. does the host hear of the record for "nothing" | not by a call. It reads the record when a stage names the slot through a table, and where a stage takes views by number it reads the whole heap again, at most once a frame [R, `descriptor.rs`, `needs_mirror`, `scan`] |

### E.6 What is compared exactly, and what only by pictures

- **Exactly, numbers against numbers (E1's first run):** at every stage the host still
  stages, for every slot of its tables: our entry against the host's at the same slot.
  A buffer: the address in the game's memory the entry stands for and the byte count (the
  GPU addresses are of two different buffers by design, as since D), the stride word.
  "Nothing": that both are a null of the same type. A texture, while it is the host's
  object on both sides (E4): the id and the least level, bit for bit. Rows by kind, a
  difference in capitals with the slot and both values.
- **Exactly:** the row of E.1, stages by what stopped them, in every run.
- **By pictures only:** root buffers (our pair names another buffer than the host's, so
  index and offset differ by design; what must be equal is what the program reads);
  textures of ours (another object than the host's; C holds them by class); typed buffer
  views (ours is a view of the memory, the host's a copy); and every step's answer run,
  through the gate by pictures as it stands.

### E.7 Steps, each driven and tagged

| step | what becomes ours | run a (compare) | run b (answer) | deletes |
|---|---|---|---|---|
| **E1** tables of buffers | the heap and the strides; the fill at the two seams and in our compute passes; entries for constants, buffer views without a format, and "nothing"; the pool's and the heap's places from the game. A stage whose tables hold only these, with no root buffer and no other hole, is staged without the host | every such entry against the host's; the row "stages by what stopped them", which is the to-do list of E2 to E5 with numbers | stages free of the host read our heap; pictures by the gate | for those stages: the host's staging. `start_of_the_heap_holding`, if the game's own word proves to be the one |
| **E2** root buffers | pairs for commit buffers and mappings; the holes `RootViewIndex`, `RootViewOffset` | the count of pairs standing and the most at once against the room above the game's slots | pictures | the two holes; the late fills `PairIndex` and `WrapOffset` for our lists |
| **E3** what is ours behind a view | entries from the books: colour targets, C's streamed textures (with the copy into the pool slot behind the blit) and depth; typed buffer views as texture buffers; table objects | C's proof by class (7.15 point 6); formats of typed views met | pictures | C's check 1 and patch 0087 (C's list); `a_depth_texture_awaits_a_copy`, `bring_depth_textures_up_to_date` with C's depth |
| **E4** the rest, or not at all | decided by E1's numbers after E3: if textures of the host's still stop a share of stages worth it, one question "your entry for this view, kept for this list" at the fill; if not, those stages wait for their textures to be ours and no word is added to the host | the id bit for bit | pictures | with or without it, at the end: `stage_arguments`, `StagedBytes`, the host's half of `Heaps`, the report of holes for E's kinds |
| **E5** views by number | entries at pool slots for every view at its making; the view addresses; programs that take views by number | the pass at +0x5215856 against its own second run (the known noise) | pictures | `ReadsNotKnown::PicksViewsByNumber` as a reason to leave a pass |

E1 is the smallest step that lets a draw go without the host: nothing in it needs an
object the layer has not got since D. **How many draws that is, is not known**: seams172
counts holes, not what stands behind a table. If run a of E1 says "few", E2 is folded into
it before run b, since a root buffer is the same kind of entry; that is a decision for the
numbers, not for now.

### E.8 Size, and the host

- Layer: Metal side about 200 lines, reading 150, translation 150, live 250; the check
  apart, about 200, deleted after E1's and E4's proofs.
- WinMac patch 0099: for the check, the entry at a slot as the host made it; in
  `LaidOutStage`, whether a stage takes views by number (the translation knows; the layer
  must not stage such a stage alone before E5); the three numbers of E.2 in the one
  answer of the translation; the handle beside the memory it gives for entries. No bridge
  entry is needed for E1 and E2, so no ABI number; 72 is taken if E3's texture buffers
  need native code of ours.
- New dependency on WinMac: none that stays. The memory for the heap comes through
  `SamplerMaker::memory_for_entries` (to be renamed for both heaps), replaced by our own
  device as its README row says.

### E.9 Open, to settle by reading before code

1. The heap's start: which word of the game a slot number counts from, so that it is read
   and not asked.
2. The build of a table object and the two view makers as seams (found, not described).
3. A buffer view's range and stride in sga's view; the unit of the count of raw constants.
4. The game's ready records for "nothing": how many kinds, read and written, and the
   type and kind of number of each.
5. Whether a fill can run for a context whose list is another than the one the draws go
   into (it decides nothing in E1, where nothing is kept for a list; it matters for E4).
6. For the coordinator: E4's question is the one place where E could extend the host for
   a while. The page leaves it to E1's numbers; say if it should be ruled out now.

### E.10 Accepted, with conditions for E1 (the coordinator, 24 Dec)

1. **The bit "clean" is never left over.** Slots are handed out again, and a writer the
   layer does not hear could fill a slot whose bit is still set from an earlier table. So
   unknown means not clean, and a clean table is tied to the fill that made it. In run a,
   at every stage with a clean table, the game's records now at its slots are held against
   those the fill saw: row "records changed after the fill that was heard", an ERROR above
   0, and 0 before run b.
2. **A buffer whose range runs over the end of one commit buffer, or into memory committed
   after the fill**: if the entry cannot be one address with that byte count, the table is
   not clean, with the reason as a row.
3. **No entry with the id 0 is reachable** in a table a free stage reads, also at slots
   the layout has and the game left unbound or wrote in part. Checked in the tests of the
   pure translation and counted in run a.
4. **The rows of "stages by what stopped them" also by draw** (draws all of whose stages
   are free), every reason of a stage counted and "the only reason" beside it, so that the
   numbers say what E2 and E3 would each free.
- E2 goes into E1 if run a says few. **E4 is ruled out for now**: no new question to the
  host for its textures; if after E3 a large share is stuck there, the number goes to the
  coordinator with what making those textures ours would take.
- **C's point 6, in one line, so that C and E mean the same number:** *the count of lists
  committed to the one queue so far, read at the moment asked; a list has run when the
  queue's "finished up to" has reached the number it was committed with.* It is the order
  of submission's (`ListOfItsOwnHost::finished_up_to` gives the second half today).
- Patch 0099. Seen by C (seams190): no streamed texture is bound through
  `bind_read_only_view_second`; whether they are named only through tables is C's reading,
  and what the fills show of it is to be written here.

### E.11 The reading of E.9 (24 Dec; addresses are of the one build, for notes only)

1. **The heap's start: half read.** The word of a table is the address of its records
   plus one global word, added by the flush (the place `table_heap_start`, witnessed). The
   records are memory of the game: `table_allocate` (0x142484AA0) multiplies the slot
   count by a global record size and takes the bytes from a chunk the context holds
   (cursor and end in its list block); a new chunk comes from a list of chunk records made
   at start-up over one range (base, count of chunks, bytes of a chunk: three globals,
   0x1475DF1B8 and beside it, copied from three more that the start-up code which reserves
   the game's ranges of memory writes). So a slot is (address of the record less the base
   of the heap's memory) by the record size, all the game's words. **Not finished:** whether
   that base is the heap's first record or the first table above the pool, and that the
   host's start is that base plus the flush's word (seams13: the flush's word alone was
   0x10000 off). It is settled by a row in run a (the slot from the game's words against
   the slot from the host's start), not by more reading; until then the start is asked
   (`start_of_the_heap_holding`).
2. **Table objects, the two view makers:** not read further. E1 does not need them: a
   prepared table is not clean, and E1 writes no pool slot.
3. **A buffer view's range and stride:** not read. The maker of a read view on a resource
   (0x140164EE0) passes on to a method of a device object; what sga keeps of the range in
   its own view is not found yet. In E1 a slot that holds a view of a buffer is not clean,
   with its own reason, so the row says what this reading would free.
4. **The ready records for "nothing":** not read. In E1 an unbound slot of views is not
   clean, counted by the empty kind the layout names.
5. Not needed in E1 (nothing is kept for a list).

**A finding that changes E.8.** The host puts into every buffer entry, also of constants,
the id of a stand-in texture buffer over zeros [R, `buffer`, `buffer_view_made`,
`stand_in`]: its note says programs may make a typed read through a view described as raw,
and the id 0 faults there. With condition 3 our buffer entries need such an id too, so
**E1 needs one native call of ours** (a texture buffer over a buffer of the layer's; the
same call E3 uses for typed views), and with it a bridge entry: ABI 72, in E1 and not in
E3. Whether a program of this game ever makes such a read is not known and not to be
tried on the GPU.

**So E1's first cut is narrower than E.7 says:** clean is a table whose every slot holds
bound constants (a buffer, or raw memory with a count). Everything else is a named reason:
a view of a buffer, a view of a texture, an unbound slot by empty kind, a prepared table.
Run a then says, with numbers, which reading frees most.

### E.12 A reading that overturns the walk of E.3 and E.5 (24 Dec; stopped here for a decision)

**What was read.** The fill (0x144D9EFC0), first loop: a slot whose count word is not 0
holds raw memory; the fill calls a helper (0x144D9F1F0: context, slot, memory, count)
which takes that many **bytes** (so the count's unit is bytes) from the context's own
transient memory, copies the raw bytes there, and has a view of that copy made by a method
of the device object (the one at 0x230 of its table), into a view object the context owns
for the slot. **The address of the copy is given to the device and kept nowhere in sga**:
the context's view object keeps the place of its record, not what the record shows. The
same holds for constants: a buffer of constants keeps the place of its entry, and its
address is in that entry (`BufferAddress::OfItsConstantsEntry`: "the host's to read").
And in the host [R, `descriptor.rs`] every record of the heap is written by one of six
methods of the device (constants; a view on a resource, read and written; a view of placed
memory, read and written; a sampler), plus two that copy records.

**So "what the context has bound" does not say what a buffer entry is.** The walk of E.3
(layout, slot, bound object, entry) works for a texture view (sga keeps resource and
parts) and fails for exactly the kind E1 begins with. What a view shows is said once: in
the arguments of the call that makes its record.

**What follows for the form, and it is simpler than E.5:**
- An entry is made **where the record is made** and kept **at the record's own slot** of
  our heap (the pool slot of the view; E5's content comes first, not last).
- The fill then does what the game's fill does: for every record it copies, copy our
  entry and stride word from the source record's slot to the table's slot. The layer has
  both places already (`reading/tables.rs::descriptor_record_of`, and the table). No
  question to any book at the fill; C's "the entry for this view now" becomes "what our
  heap holds at the view's slot" (with C's mirror in front for its own textures).
- "Clean" is then a property of an entry, copied with it: a slot whose record the layer
  did not hear, or could not express, holds "not the layer's" (kept beside the heap by
  slot, with the reason), and a table is clean when no slot of it does.
- A record that lies outside the heap (if a context's own view objects do; not read) is
  kept by its address in a small book.

**The decision needed: where the layer hears a record being made.**
- **A. At the device's methods, told by the host** in our words (one notice: the record's
  place, and what it shows: constants at an address with a byte count; a view of a
  resource or of placed memory with its range, stride and format; nothing). Complete by
  construction: every record passes there (the two inline stores of "nothing" excepted,
  heard at the one function C found). Small: about eight places in the host that only
  pass on what the game said. It is scaffolding: it goes when the layer answers sga's own
  view makers. It is not the wrong path of GOAL (nothing of ours runs behind WinMac's
  translation), but it does hear the game one layer below sga.
- **B. At sga's own functions that make a view**, as seams, some answered whole (the
  fill's helper for raw memory would be ours: take the bytes from the context's memory
  with the game's own function, copy, write the entry, and still tell the device while
  the host needs its record). It is the end state. It needs the reading first: every
  caller of the device's six methods in the image, which is not done; the makers of
  views on resources pass through further objects.
- My proposal: **A now for hearing, B as the listed end of it**, because A's completeness
  is what conditions 1 and 3 ask for (nothing reachable that we did not hear), and B can
  replace it maker by maker with a row that counts records heard by A and not by B.
  With A the first cut is no longer "constants only": every buffer view the device was
  told of is expressible from the first run, and so is "nothing" by its own kind.

### E.13 Decided and built: A now, B as its listed end (24 Dec)

**The decision (the coordinator).** The layer hears a record being made at the device's
methods, told by the host (A). The end of it is listed: seams at sga's own functions that
make views (B), maker by maker. Conditions, and where each is met:

| condition | where |
|---|---|
| 1. The host passes on neutral words only, what the game said and nothing it worked out | `translation::view_entries::RecordSaid`: constants (address, byte count); elements of placed memory (address, byte count of the memory, first element, count, bytes of a structure, raw, the format's number as said, written); a buffer of a resource; a texture; nothing of a buffer, of a texture; something else. The host decodes the call's words into these and looks nothing up: a view on a resource is passed on as "of a resource", not as the memory the host knows behind it |
| 2. The address the game's code called from | built and taken out again: under arm64ec the walk of the stack gives the address of a thunk for nearly every call (seams198). The makers are counted by B's seams instead: each seam counts what it heard, against what the host passed on |
| 3. Nothing written behind A's back | `live/views_against_the_host.rs`: the record's bytes are folded into a word when heard; a fill holds each source record against it ("ERROR: a record changed and not heard"), a stage holds each record of a table against what its fill left ("ERROR: records changed after the fill that was heard"). Both 0 before run b |
| 4. The two copying methods heard as copies | `records_were_copied`: entry, stride word and mark go from slot to slot; the second method passes through the first in the host |
| 5. One call without a lock or an allocation | see "What it costs a frame" |
| E.10, 1: clean is never left over | the note of a table stands at its first slot and is taken back by every write to that slot; a table is clean only by a fill heard after the last record heard there |
| E.10, 2: a range over the end of its memory | `NotTheLayers::PastTheEndOfItsMemory`, `InNoMemoryOfTheLayers`: the bytes are looked up when the record is heard, in a commit first, then a mapping. Memory committed later than the record leaves the slot not the layer's until the record is made again |
| E.10, 3: no id 0 | `ViewHeap::write` refuses an entry without a texture; a slot not the layer's holds the texture of nothing; counted at every slot checked ("ERROR: an entry of the layer's with the texture id 0") |
| E.10, 4: by stage and by draw | every reason, each alone, pairs alone, for stages and for draws and dispatches |
| C: the mark carries "a streamed texture's: take the mirror" and "a written view on a plane of depth" | `Mark::OfAStreamedTexture`, `Mark::OfAWrittenPlaneOfDepth`; nothing makes them before E3, and a table with one is not clean |

**Correction of E.5.** The heap is not "memory only where a slot is written": every slot
is written at the start with the entry of nothing, so all 48 MiB of entries are touched,
and the 8 MiB of strides are zero pages until written. Accepted as it is.

**The form as built.**
- `RecordSaid` -> `of_said` -> `BufferShown { address, byte_count, stride_word }` or a
  reason. Expressed in E1: constants; raw and structured views of placed memory; nothing
  of a buffer. Not yet: typed views of a buffer (they need a texture buffer in their
  format), buffers of a resource (the layer does not know the memory behind sga's
  resource yet), textures, nothing of a texture (the host gives a texture of the view's
  type there; ours has one flat texture of nothing).
- The entry of a buffer: the GPU address of its first byte in the layer's buffer over the
  commit or the mapping, the byte count, and the texture buffer over zeros.
- A slot is `(word of the record - start of the heap) / bytes of a record`. The word of a
  record is its address plus the word the game adds for a table (`table_heap_start`); the
  start is asked of the host once, with the first record heard
  (`start_of_the_heap_holding`). **The row "slot from the game's own words" of E.11 is not
  built**: the three globals of the allocator have no witness yet. Until then the start is
  the host's, said in the README's row of `ViewsOfTheHost`.
- Records that lie in no heap are kept by address in a table without a lock (room for
  65,536, an ERROR row when full). Whether a context's own view objects have their records
  outside the heap is not read; the row "records that lie in no heap" says.

**What it costs a frame, by count.** For every record made: one call through a function
pointer from the host's method, the translation (a few compares), one look-up of the
bytes in the book of the game's memory, three stores into the heap and two beside it. No
allocation. The look-up takes no lock where the bytes lie in the commit or mapping the
thread found last (`gpu_address_for_a_view`: the range is kept by the thread and holds
while no commit or mapping came or went; mended after seams198, which had 18 million
records); otherwise it takes the book's lock once, counts the range as read by a list and
keeps it. For every fill:
one read of the layout and, for each of its entries, two reads of the context, one read
and one write of a slot. For every stage: one load for each table it names. With
`compare` each of these also folds 32 bytes: run a is not a measure of speed. The counts of a frame come with run a (records made by kind, fills,
slots copied).

**B, the end of the hearing.** Known makers so far: the fill's helper for raw memory
(E.12), the makers of views on a resource, the makers of constants buffers, the build of
a table object. Each becomes a seam whose answer writes the entry
itself; a row "heard by the host and not by a seam" then counts what is left, and the
notice goes when it reads 0.

**Tables by who wrote them, and views by number (asked after seams196: 3 of 11,164
streamed textures were ever in a slot of read views at a fill).** A table a stage names is
counted by who wrote its first slot last: a fill, a call that makes or copies a record (a
table the game prepared), nobody heard. The last two are reasons of their own in the rows
by stage and by draw (`ATableWrittenByCalls`, `NoFillHeard`). A stage whose program takes
views from the heap by numbers it computes is never free, with its own reason: the
layout says so (`LaidOutStage::takes_views_by_number`, the translation's word). If
prepared tables carry most draws they come into E1: their records are heard already, what
is missing is how many slots such a table has. If numbers do, E5 comes before E3.

**What seams198 said (d51623c7 + 0099, compare, the whole road; 18,204 passes compared, none
different, no GPU error).** The heap stands. Records of tables changed after their fill: 0
of 105,448,589. Sources of fills nobody told the layer of: 0 of 72,349,108. Texture id 0:
0. Against the host: 61,834,505 slots equal, 14,906,868 with another address or byte count,
1,647,263 with another stride word, and 1,731 sources of fills changed and not heard. One
first difference was printed, a buffer of nothing with our stride 4 against the host's 0.
So the check was rebuilt before anything else: every verdict by the kind of record the
game made, address, byte count and stride apart, each with its own first difference; and
an address that is not the same number is held as the game's on both sides (the host is
asked where it has the same bytes of the game: it may keep them in a buffer of its own
beside the layer's commit). Draws and dispatches: 6,569,706 told, 49,219 free (0.7%);
what stops the rest, and alone: a table no fill was heard of 5,267,948 / 293,889; root
buffers 3,454,088 / 432,369; a texture 2,568,228 / 345,741; a buffer of a resource
2,460,120 / 336,204; nothing of a texture 861,167 / 528; a typed view 157,028 / 4,068.
**Order from it:** the errors to 0; the seam at the build of a table object (C's reading:
one function copies the records of what the context has bound into the object, from the
same slots the fills read); root buffers (E2); a buffer of a resource; run b; then E5
with E3, which for material textures are one thing.

**What seams200 said (126c1580 + 0104; 21,003 passes compared, none different).** Tables
named by stages: written by a fill 18,829,141, by calls 11,197,444, by nobody 0. Of
9,103,949 draws told, a table written by calls stops 7,303,780 and a program that takes
views by number 7,462,256; free 65,587. So table objects are certain (the game copies
their records by the device's method here), and numbers stand in the way of 82% of
draws. Against the host no address was "the host's own of the same bytes": that question
is taken out again. The differences left read as the host's entry being of another
record: it makes its entry of a slot only when a stage of its own names the slot, and
slots of tables are handed out again. So the check now asks the host whether its entry
was made of the record that stands at the slot (the host holds the key of the record it
made the entry from) and judges only then; the rest is counted "not judged: the host's
entry is of another record". Two things decided from it: nothing of a buffer, and
constants of no bytes, have the stride word 0 as the host's, which a translated program
reads as "no buffer here" (ours of 4 was the wrong one); and where neither side has
bytes the addresses are not held (the host keeps an address for a count of 0, ours has
none), counted apart as equal. Sampling: seams198 judged every stage because one
difference stood in the one comparison; the rebuilt check kept differences elsewhere and
so went to one stage in 64 after 20,000 slots, which was not meant: now every stage is
judged while anything differs. "A record changed and not heard", 2,384, all nothing of a
texture: not looked into yet; a kind the layer does not express before E3. New row for
E5: "slots a record was last made at, standing now, marked: ...", the views' own slots a
number can reach, by whose their entry is.

**The build of a table object (built after seams198, not yet driven).** Read in the game:
one function (context, table object) walks the object's layout and, for each entry, takes
what the context has bound in the entry's slot (making the view of raw memory first, as
the fill does) and has its record copied to the entry's place in the object's records. The
object names its layout in a word whose low bits are other things, and its records by a
pointer; both are read from the build's own instructions (`table_object_layout`,
`table_object_layout_mask`, `table_object_records`). The copy of one record is a store of
32 bytes by the game, or, where a byte of a global object is set, a call of the device's
method that copies records: the host hears the second and not the first, which is why
seams198 could say "written by calls" or "nobody heard" for the same tables. The seam
(`table_object_build`) lets the game build and then copies entry, stride and mark for
every entry of the layout from the source's slot, as after a fill, and notes the table:
one seam, both ways of copying, and no word of the host. A second function writes one
read view into an object that stands (`table_object_write_one`; one call site, reached by
a jump into the same store): after it the table is noted as not clean, and its row says
whether copying that one slot is worth building. The functions are found by their shapes
(nothing located calls them). So that a patched image that does not show them cannot take
other fields down, they witness only their own fields
(`Structure::witnesses_of_their_own_fields_only`). Rows: "builds of table objects heard",
"... that left a clean table", "... whose records lie outside the heap", "writes of one
view into a table object after its build". To hold against the run: "tables of views
named by stages, first slot last written by: calls / nobody" should fall to near 0, and
"a table nobody was heard writing" with them.

**E2 as built (not yet driven): root buffers** (`live/root_buffers_in_the_heap.rs`,
`ViewsForLists::root_buffer`, `RootBufferInTheHeap`). A program reads a root buffer as a
raw view of the heap: its bytes carry a slot (another for writing) and an offset. For the
address the game bound, the layer finds the commit or mapping that holds it (counted as
read by a list, so resident) and gives that memory a pair of slots: both hold the entry
of the whole range, stride 4; the offset is the address in the range. Pairs are handed
out from below the two null buffers downward and never given back; the key of a pair is
where its memory is for the GPU, and other memory of another length at the same place
has the pair written again. Nothing bound: the two null buffers, offset 0. A buffer in no
memory of the layer's, or no pair to be had: the two holes stay and the stage is the
host's. No pair is handed out at or below the highest slot the game was heard writing,
and the report says if the game's slots ever reach the pairs (ERROR row). Our slot and
offset differ from the host's by design (another buffer), so nothing compares them: by
pictures. **Listed, not built:** giving pairs back (needs the number of the last list
committed; room is 65,536 pairs in the table and the slots between the game's and the
top); the heap's true slot count from the game instead of "the highest slot heard".

**A buffer of a resource (host patch 0108).** A view on a resource that is a buffer is now
said by the host as the memory the resource has (address, byte count) with the elements
of the view's description: the same words as a view of placed memory, so the layer's
translation and book are the ones that stand. `BufferOfAResource` is left only for a
buffer's description on a resource that has no buffer's memory.

**Not done in E1, and listed:** the views' addresses by slot; typed views, textures (E3); the base of
the heap from the game's words; a test of `live/heap_of_views.rs` without the game.

**Seen at the fills for C** (whether streamed textures are named only through tables):
nothing yet; the hearing counts textures as one kind. With run a the row "slots copied by
fills, marked: a texture" against "records heard being made: a texture" gives the share
that reaches a table.

### E.14 The module whole (24 Dec, after the user's word "massive modules first, then test")

Nothing runs before WinMac is out of rendering, so E is built to its end in one piece and
everything that existed for a build that runs at every step goes: the modes, the check
against the host (`live/views_against_the_host.rs`), the rows of what stopped a stage, the
holes filled from the host's bytes, `PassHost::stage_arguments`, `StagedBytes`. **This
section is the plan; whoever takes over continues from the first line not marked done.**

**The rule of the end.** A stage of a list of ours is written by the layer whole and reads
only the layer's heaps, or its command is refused with a named reason (`NotStaged`). No
byte comes from the host.

1. **What the host tells of a record** (hearing A of E.12 stays; its end is B there):
   `RecordSaid` says also the elements of "nothing of a buffer" (the stride word is of the
   description alone: `docs/graphics-layer/host-left.md`, point 4), a typed view by the kind of its numbers,
   and of a texture: the memory the game placed it at, the view's shape, kind of numbers,
   levels, layers, plane. Host patch 0111.
2. **Who gives a texture's entry** (`live/textures_in_the_heap.rs`): the heap asks the
   owners of textures (C: streamed, depth; A: targets, textures programs write) with what
   the game said of the view; each answers the id of its texture view and the numbers a
   program reads of it, or "not mine". Not anybody's: the slot holds nothing of the view's
   shape and is marked `ATexture`, and what reads it is refused. An owner says
   `a_texture_changed(memory)` when it makes the texture anew, changes its levels or lets
   it go: every slot that shows it, the view's own and the copies fills made, is written
   again before the call returns. **No adoption of the host's entries is built** (the
   coordinator, 24 Dec: only for a texture with no owner, and there is none).
3. **Nothing, by shape**: one texture of one texel for every shape and kind of numbers a
   view can have, made at start by the layer's own native code. Never the id 0.
4. **Views by number (E5)**: such a program is free while no view's own slot standing
   holds an entry that is not the layer's (one count, kept at every write of a slot).
5. **Root buffers and memory by address (E2, D5)**: the pairs lie above the slots the game
   has (the count the host was told at the heap's making). A pair's pages are named in the
   page table programs read (`metal4/src/memory_by_address.rs`, the translation's numbers
   asked once). When the range goes, its pair shows the null buffers and its pages name
   nothing, at the game's release. The bitmap of written pages is scratch nobody reads.
6. **View addresses by slot**: four words beside every slot, written with the entry.
7. **Typed views**: a texture buffer in the view's format over the layer's own buffer of
   a commit, kept by the native book of commits and let go with the buffer. Over a mapping
   of physical pages or a buffer the host allocated the buffer is the host's until the
   base: marked `ATypedBufferNotInACommit`, refused. A format Metal has no layout of, or
   bytes that begin where no texture buffer can: `ATypedBufferWithoutATextureBuffer`,
   refused; no copy is made to widen or to align.
8. **Words**: the quad mask from the game's mask (one bit a pixel); the seconds between
   two frames from the layer's own clock at present (`platform/frame_seconds.rs`). **Ray
   tracing (B) asks here:** `pass/argument_bytes.rs`, the arms `ThreadCount`,
   `AddressHalf`, `RayStructure` of `word` and `address` (refused today with
   `NotStaged::OfRayTracing`), and for the entry of an acceleration structure
   `live/heap_of_views.rs::Book::a_record_is_made` with a new kind of `RecordSaid`.
9. **What protects the Mac, in our own code**: `ViewHeap::write` takes no entry with the
   id 0; a texture that goes is taken out of every slot in the owner's call; a range that
   goes is taken out of its pair and the page table; a stage that would read a slot not
   the layer's is refused. Bounded GPU cases: `metal4/tests` (listed in the README).
10. **Deleted with it**, both trees: the host's staging for lists of ours and its late
    fills, `StagedBytes`, the holes and their report, the samplers' and the views' checks,
    `start_of_the_heap_holding` once the base of the heap is the game's own words.

**Where it stands (24 Dec).** Points 1 to 9 are in code, and 10 but its last clause: the
layer's commit of that day and WinMac patch 0111 (bridge ABI 78). Target and depth textures
are no owner yet (point 2: C's line in `OWNERS`). Nothing ran: the GPU case
`metal4/tests/gpu_view_heap.rs` is built and waits for the coordinator. What is open is
listed in the README, "The heap of views of the layer".

## 5. Steps, each compared exactly, and what each deletes

No step only compares: the comparison of an entry comes with the step that writes entries
and goes with its proof. The order is D, B, C, E.

| step | what is ours | compared against | deletes |
|---|---|---|---|
| D. the mapping | one buffer a commit, made at the commit; the page table of the sections | addresses against the host's | `keep_for_a_list`, late addresses, rows 117 and 629 of the README |
| B. the bytes | the argument bytes, from a layout the host gives once for a pipeline's stage in our words (after D: look again whether the layout is still needed from the host) | the bytes of `stage_arguments`, byte for byte | `StagedBytes` as opaque bytes; the three comparisons of `watching_draw` that exist only because the bytes are the host's; most of README row "ArgumentTableIndex ... layout rule" |
| C. samplers | sampler entries, the heap of samplers, the fixed samplers' tables | description of each sampler; pictures | half of `Heaps`; the first whole heap of ours |
| E. the heap of views | entries written by our fill, compared with the host's entries at the same slots while both stand; texture ids from C; the count at the setter of table objects that are not of a pair | pictures by the gate | `a_depth_texture_awaits_a_copy`, `bring_depth_textures_up_to_date`, the rest of `Heaps`; C's 316 depth textures no longer wait |

The row of E is the plan of 24 Dec before D; the page "Step E" above replaces it.

D stands before E on purpose: a heap of ours on the host's mappings would need its pairs and
page table rebuilt in ours and thrown away again.

## 6. Lines, and what the host is asked meanwhile

Guesses, not counts: B 500 and 150 in the host, C 300 and 150 native,
E 600 and 200 native; D is the README's plan. Asked of the host meanwhile, each with its
end: the entries of a range of slots (E, while both heaps stand); the layout of a stage (B; ends when
pipelines are ours, the contract itself stays); the addresses of its tables by slot and its
page table (B to D); the GPU address of an address (until D); the id and facts of its
texture view for an sga view (until E, shrinking as C's textures come).

## Measured: one buffer over much plain memory (this Mac, 24 Dec 2026)

By a trial in the test host (`gpu_memory_mapping`, commits 450edab1 and bac0a62f of main),
deleted since. Without GPU work:
- Longest buffer 19,169 MiB, recommended working set 25,559 MiB. A range with one page without access is refused; access taken and given back after the buffer was made leaves the same pages.
- 64 MiB to 8 GiB: made each time; making it and asking for residency adds nothing to the footprint or to wired memory, only touched pages count.
- Pages given back with MADV_FREE_REUSABLE did not leave the footprint while the buffer stood.

With four copies of one page each on the GPU, out of one buffer over 1 GiB, each waited for:
- A page the CPU wrote: the GPU read it. A page nobody touched: zeros; footprint +8 MiB after the first copy and no more; wired in the whole system +0 at every reading (read after each copy, none while one ran).
- Written, then given back with MADV_FREE_REUSABLE: the GPU still saw what was written. One page, no pressure on memory: it does not say such pages can never be taken.
- Fresh pages mapped over a written page and written anew: the GPU saw the OLD page.
- Not asked: what the device counts as allocated for such a buffer (`currentAllocatedSize`).
