# What a direct sga -> Metal 4 layer has to implement

Build e95020b2. Working document, started 2026-12-23. [C] read in code or seen in captures, [L] likely, [?] open.
Companions: docs/graphics-interface/map.md (functions), docs/graphics-interface/interface.md (slot bodies), docs/engine/render-pipeline.md (passes).

## 1. Resource state tracking
Request: 0x144DBCE00(context, flag, resource, subresource range, ..., state). Only active when context +0x1220C == 1 [C].

### The tracking record, one per resource [C]
Table pointer at 0x14A943AC0, indexed by (resource +0x12) - 1. Count at 0x14A943AB8.
| Offset | Meaning |
|---|---|
| +0x00 + 8 * contextIndex | this context's first-use note, see below. contextIndex = context +0x12300 |
| +0x28 + 8 * contextIndex | last-state note of this context (section 36), cleared together with the first |
| +0x50 + 4 * slot | stamp telling if those pointers belong to the current recording. slot = context +0x12190 |
| +0x80 | u16 number of subresources |
| +0x84 + 8 * (slot * count + subresource) | { u32 state, u32 stamp } per recording slot |
A state is valid only if its stamp equals context +0x12194, so nothing has to be cleared between recordings.

### State word [C]
- Low 6 bits: the state, 0 to 0x22 (table 0x1461E0760 maps it to itself). Before the lookup, states 3 and 4 become 2 on a graphics context (type 0) and 1 on any other, 0xC becomes 8, 0xD becomes 9 (0x144DBE1A0).
- Top bits: from request flags. Flag 0x40 alone -> 0, 0x40 + 0x100 -> 0x20000000, 0x100 alone -> 0x10000000, 0x80 -> 0x30000000. Callers pick 0x40 on a graphics context and 0x100 on a compute context (context +0x12295), so the bits say which queue may use the resource: graphics, both, compute, other [L]

### First use in a recording: a note, not a barrier [C]
Contexts record in parallel and cannot know the state another list leaves behind. So on first use 0x144DBD700 does not emit a barrier.
It writes a note in the context's upload memory: { next, resource, 10 bits per subresource = state | flag << 9 } (writer 0x144DBD9E0),
and links it into the context's list (tail pointer at context +0x12760). Later uses in the same recording compare against the stored state (0x144DBD6C0 -> 0x144DBDA30) and give real barriers.
The notes have to be joined with the end state of the lists before them when lists are put in order. Done by the resolver 0x1402A42D0, see below.

### The real barrier call [C]
0x1400320E0: opens the list if needed, calls list method +0x490 with count = context +0x2D920 and groups = context +0x12820, then clears four counters.

## 2. Resource states: the full table [C]
Read from the jump tables with `reverse-engineering/code-analysis/states.js` (sync 0x144E3A780, access 0x144E3A820, layout 0x144DBFFB0). "plane" is 1 for stencil. Names are ours, from the D3D12 enum values.
| State | Name | Sync | Access | Layout |
|---|---|---|---|---|
| 0x1 | read in any shader | all shading | shader resource | shader resource |
| 0x2 | read in compute only | compute (+ vertex when context +0x12295 is set) | shader resource | shader resource |
| 0x5 | unordered access | all shading | unordered access | unordered access |
| 0x6 | indirect arguments | execute indirect | indirect argument | - |
| 0x7 | constant buffer | all shading | constant buffer | - |
| 0x8 | index buffer | index input | index | - |
| 0x9 | vertex buffer | vertex shading | vertex | - |
| 0xA | index buffer + shader read | index input, all shading | index, shader resource | - |
| 0xB | vertex buffer + shader read | all shading | vertex, shader resource | - |
| 0xE, 0x1D | colour target | render target | render target | render target |
| 0xF, 0x1E | depth and stencil write | depth stencil | depth write | depth write |
| 0x10 | depth and stencil test only | depth stencil | depth read | depth read |
| 0x11 | depth test only, stencil write | depth stencil | depth read / stencil write | read / write |
| 0x12 | depth write, stencil test only | depth stencil | depth write / stencil read | write / read |
| 0x13 | depth test + shader read | depth stencil, all shading | depth read, shader resource | 0x13 (combined read) |
| 0x14 | as 0x13 for depth, stencil write | per plane | per plane | per plane |
| 0x15 | depth write, stencil shader read | per plane | per plane | per plane |
| 0x16 | no access, layout 0x1F [?] | none | no access | 0x1F |
| 0x17 | shading rate image | pixel shading | shading rate | shading rate |
| 0x18, 0x1A | copy source (texture, buffer) | copy | copy source | copy source, - |
| 0x19, 0x1B | copy destination (texture, buffer) | copy | copy destination | copy destination, - |
| 0x1C | contents undefined / not in use | none | no access | undefined |
| 0x20, 0x21 | resolve source, destination | resolve | resolve source, dest | resolve source, dest |
| other | common | all | common | common |

### How one barrier is built: 0x144DBF3C0(list object, resource, before, after, range) [C]
1. before == after: no barrier, except state 5 (unordered access), where it orders two writers.
2. Coming from 0x1C on a resource whose flag 4 at +0x10 is **clear** and that has an overlap list at +0x30: every resource in that list is first moved to 0x1C (flag 0x100). This is the hand-over of shared temporary memory. The list: count at +0x14, pointers from +0x18.
3. Kind (resource +0x10 & 0x1F80) == 0x980 is a texture and gets a layout; everything else goes to 0x144DBFF70 without one.
4. Depth formats (0x14, 0x76 at +0x3F) with flag 0x40 at +0x0E are split into two planes when the planes need different values.

### What a Metal 4 layer gains from this
- State 5 says "all shading" for every unordered access, so stage information is lost before D3D12 sees it. The sga call site knows it: the next command is a draw or a dispatch. A direct layer can wait on the compute stage only. [L, to be measured]
- State 0x1C marks the exact end of life of temporary memory, which D3D12 shows only as an "undefined" layout. [C for the state, L for the use]

### Where the first-use notes go (section 1)
0x140057300 (finish list) hands two note chains (+0x50 and +0x58 of the list record, linked records at +0x70) to 0x141533190, which only refreshes stamps, then calls 0x1402A42D0. So the joining of notes with earlier lists happens there or later [L]. Next to read.

### Resolving first use between lists [C]
0x1402A42D0 walks the finished lists in submission order. For each one, before it enters the queue ring, 0x142474F80 takes its note chain (+0x50) and:
1. switches to a private fix-up context (global 0x1475DEFE8),
2. for each noted subresource (0x144E3B090) runs the normal transition code against that context, whose stored states are the real states after everything submitted so far,
3. if a barrier is needed, records it in the fix-up context, then 0x144E9E100 closes that small list, which goes in just before the noted one.
So: workers record in parallel, order is decided once, and cross-list barriers exist only in these small fix-up lists.
**For Metal 4:** keep the notes as they are. In place of a fix-up list, open the next encoder with a barrier against earlier stages, so no extra command buffer is needed. [L]

## 3. Binding model
### Slot ids [C]
Every bind call takes a u16 slot id: bits 0-1 = bank (0 to 3), bits 2 and up = index into a shadow array. Id 0 means "this program has no such parameter": the call returns at once.
| Shadow array (context) | Holds | Extra array | Dirty bit in context +0x20 |
|---|---|---|---|
| +0x0040, 8 bytes each | view, category A | +0x6200, u16 | 0x1 << bank |
| +0x39C0 | category B, no extra data (slot 18) | - | 0x10 << bank |
| +0x5540 | view, category C | +0x70C0, u16 | 0x1000 << bank |
A bind that does not change the array value does nothing. Dynamic data also keeps a GPU buffer in +0xE800 (category A) and +0xDB40 (category C); replacing one may kick the list when upload memory is short (0x140004430, 0x140006B10).
**A = read-only views** (descriptor pointer at view +0x18), **B = writable views** (descriptor at view +0x18) [L, by elimination], **C = constant buffers** (descriptor at buffer +0x38) [C]. No samplers in these tables: they are likely static in the root signature [L].

### Table layout object and filler 0x144D9EFC0 [C]
Counts at +0x0B (A), +0x0D (B), +0x0F (C); total u16 at +0x08; then u32 entries from +0x18 in the order A, B, C.
Entry: bits 0-10 = shadow array index; bits 16-25 = place in the table (32-byte descriptors); bits 12-13 = kind of empty descriptor to use when nothing is bound (bit 15 set = kind 4; tables of pointers: read 0x1475E7540, write 0x1475E7570, constants always the one at 0x1475E7598).
If the extra u16 is not 0, the bound pointer is raw GPU memory and the view is made on first use (0x144D9F1F0 raw read view, format R32 typeless; 0x144D9F500 constant buffer), then cached in the shadow array.

### Compute program object, as used by the flush 0x14248C2A0 [C]
| Offset | Meaning |
|---|---|
| +0x50 | flags; bits 56-57 == 2 means no compute pipeline to set |
| +0xE8 | 4 pointers: layout of the descriptor table for each bank; u16 at +8 = number of descriptors |
| +0x108 | 4 bytes: root parameter index of each bank's table, 0xFF = none |
| +0x10E, +0x10F | root constants: parameter index, count |
| +0x110, +0x111 | root buffers to **read**: first parameter, count. Addresses from context +0xDAC0 (list method 0x158; an earlier version said constant buffers: wrong) |
| +0x112, +0x113 | root buffers to **write**: first parameter, count. Addresses from context +0xDB00 (list method 0x168; an earlier version said read: wrong) |
| +0x118 | root signature |
| +0x120 | pipeline state |

### What happens at a dispatch [C]
1. Set pipeline and root signature only if they differ from the last ones (context +0x32148, +0x32150). A new root signature marks the root buffers and constants dirty (bits 36 to 38), not the tables.
2. For each bank with dirty bits (mask 0x1011 << bank): take that many descriptors from the global heap (0x142484AA0), fill them from the shadow arrays (0x144D9EFC0), set the table to heap base (0x1475E73B0) + offset. Tables are never edited in place: each change makes a new one.
3. Dirty bits 36, 37, 38: root buffers to read, root buffers to write, root constants (compute constants at context +0x475A0, graphics at +0x47A48; graphics root buffers at +0xDA40 and +0xDA80).

### Switching programs (slot 12, 0x145161CF0) [C]
Compares the two programs' four table layouts. A bank is marked dirty only when its layout differs, so tables survive a program change when layouts match.
**For Metal 4:** one argument buffer per bank, written fresh on change, matches this one to one. The shadow arrays give the real resources directly, with no need to decode D3D12 descriptors. [L]

## 4. The 95 interface slots, named
Read from the code of the graphics table (0x1461ED2C0) with `reverse-engineering/code-analysis/ifdump.js`; the async table (0x1461ECFC0) has the same order. Names are ours. [C] unless marked.
| Slot | What it does |
|---|---|
| 0 | destructor |
| 1 | try to allocate (size, alignment) from the current upload page only (0x144D9D9A0); null when it does not fit [C] |
| 2, 3, 4 | upload memory: 0x144D9F400, 0x144D9F3E0, 0x144D9F420 (three variants of allocate) |
| 5 | tie an upload block to this context by address (0x144DA9F50) |
| 6 | "is this list big enough to split?" (0x144E88F60) |
| 7 | split: wait for open locks, then submit what is recorded and go on in a new list (0x140056CB0) |
| 8 | turn automatic splitting off or on (counter in bits 26-27 of the word at context +0x12198). Off while a pass must stay in one list |
| 9 | state tracking on or off (context +0x1220C) |
| 10, 11 | bind or clear a ready-made descriptor table for one bank: heap base 0x1475E73B0 + offset at object +0x10, kept at context +0x32160 (0x144FA8620). The draw then skips filling that bank |
| 12 | bind program |
| 13 to 17 | root constants: any number, 4, 3, 2, 1 values. Compared first; unchanged values cost nothing |
| 18 | bind a writable view (category B, shadow array +0x39C0), only when it changes [C] |
| 19, 20, 39, 40 and 21 | bind or clear buffers and views in one bank. 19 to 21: category C; 39, 40: category A (from an object with the view inside) |
| 22, 23, 24 | constants from memory: copy the data to upload memory and bind it. 22 fills through a callback, 24 defers the descriptor |
| 25, 26, 41 | bind or clear a read-only view |
| 27 to 36 | read-only data from memory (upload + view), with element size or format: 27 to 29 general, 30, 31, 34 structured, 32, 35 raw (format 0x27), 33, 36 with a format |
| 37, 38 | bind raw GPU memory with an element count; the view is made at the draw (37 constants, 38 read-only) |
| 42, 43 | not a dispatch, and **never called in 23 recorded runs** (section 65). If the object given has no ready flag (0x142490CF0: byte at +8 of the object at +8): mark the list as used and split it if it is big. If it is ready, 42 does nothing, 43 makes sure the interface object of the context exists (0x144E6B090) and then calls method 1 of the *given object* (0x142490CE0) [C, corrects "returns the interface wrapper"] |
| 44, 45 | Dispatch, indirect dispatch |
| 46, 51, 56, 61 | barrier on the one shared GPU buffer (global object 0x1475DF0E8): from state, to state. The caller names no resource. Merged by OR into one pending record (section 26) |
| 47 to 50 | change state, with queue option: by read view, by target view, whole resource, explicit part |
| 52 to 55 | the same four, for the current queue |
| 57 to 60, 62 to 65 | the same eight, but **always emit**: orders two writers even if the state does not change |
| 66 | the same shared-buffer barrier (section 26): old state and new state, no resource given; queue flags from the object's queue type at +0x49 (0x140036550, state words from the table of section 2) [C]. Skipped when an object is missing or the states are equal |
| 67 to 70 | hand a resource to another queue (the other context's type at +0x49), 0x141F78090 |
| 71, 72 | **signal for another queue** [C]: writes a 64-bit value from the GPU (0x145378BF0 -> 0x1406C6630), object linked into the list's chain at context +0x12770 |
| 73, 74 | **wait for another queue** [C]: GPU wait on that value (0x144E39E60 -> 0x140035D60 -> 0x142484AD0), same chain. The object's +0x20 is swapped atomically: 1 = signal recorded, 2 = wait recorded; whoever comes second resets it |
| 75 | nothing |
| 76 to 79 | take over a resource from another queue [C]: 0x144DA9B00 sets the wanted state (flags given + 0x100, + 0x40 when the last argument asks) on the resource's record, then 0x144DBE2F0 links it. 76, 77 take it from a view (parts at +0x12, +0x18), 78 whole resource, 79 given parts |
| 80 to 85 | "make readable in shaders": state 1 for the compute queue |
| 86 to 89 | "make writable": state 5, always emit |
| 90 | copy a whole resource (first argument is the target [L]): fills two "everything" ranges and calls the copy function 0x1452DD400 |
| 91 | pass marker |
| 92, 93, 94 | acceleration structure build, copy, rehydrate |

### Consequences for the layer
1. Only slots 44, 45 (dispatch), 90 (copy), 92 to 94 (ray structures) and the direct functions of section 10 produce GPU work. Everything else edits context memory, so it can stay as it is.
2. The game states plainly which writes need ordering (57 to 65, 86 to 89) and which do not (47 to 55 on a state 5 resource).
3. Slot 8 marks passes that must not be split: these are natural Metal encoder boundaries.

## 5. Graphics state at a draw: the full flush 0x140032520(context, dirty mask) [C]
Runs only for dirty bits. The light flush 0x140032130 does root arguments only. Order:
1. Open a list if none. Primitive type (+0x1237D), stencil or depth settings through list method +0x3F0 (+0x12380) [L for its name].
2. Pipeline: a ready one at context +0x12330, or a lookup by the state at +0x12320..+0x1237D and the target formats at +0x12410 (0x140B5A5D0). If another thread is still building it, the draw waits for it when +0x126E2 is set.
3. Root signature (+0x80 of the program), index buffer (+0x12638), vertex buffers (+0x12420, count +0x12530), stencil reference (+0x12368).
4. **Targets** (dirty bits 0x500000): every colour view in +0x12640 is moved to state 0xE, and the depth view at +0x12680 to one of these, with no call from the pass:
   - view flag 0x40 and "read only" (+0x12688) set: 0x13, depth test while shaders read it
   - otherwise by the view byte +0x12 (0x20 = depth is read only, 0x40 = stencil is read only) and the "read only" byte [C, 0x140033BBA]:
     | view flags | "read only" off | "read only" set |
     |---|---|---|
     | none | 0xF write both | 0x14 |
     | 0x20 | 0x11 depth test, stencil write | 0x14 |
     | 0x40 | 0x12 depth write, stencil test | 0x13 |
     | 0x60 | 0x10 test both | 0x13 |
     In Metal this gives the store action too: a read-only plane never needs storing.
5. Pending barriers are sent, then OMSetRenderTargets (+0x190). So the barrier batch always sits right before the target change.
6. Depth bias (+0x12370), scissors, viewports, blend factor.
7. Root constants, tables and root buffers as in section 3.

**For Metal 4:** steps 4 and 5 are the exact start of a render encoder. Targets stay in context memory, so the layer can compare them with the open encoder and keep it when nothing changed.

## 6. Where today's translation loses information (being checked)
- The Metal bridge already merges barriers: it keeps pending flags per stage and sends one only before the next command that needs it (winmac `tools/metal/bridge/mtl4-cmd-submit.h`, M4_PREP_DISPATCH and K_BARRIER) [C]. So "724 barrier calls a frame" is not 724 Metal barriers.
- A barrier whose before and after flags both contain "render" (bits 8 and 128) splits an open render pass, or makes the next pass wait on all stages [C].
- State 5 (writable) gives sync "all shading" in sga whatever the queue or shader. **Idea to test:** those barriers reach Metal as render + compute, although the game used them between two dispatches [?]. sga knows the real user: the bank of the bind (compute or graphics) and the flag 0x40/0x100.
- **Already on in the user's play setup** (play-main-mac.sh:389-392): scoped barriers, read-to-read filter, overlapping dispatches. `WINMAC_METAL_BARRIER_REACH=1` (only wait when memory is really shared) exists and is off: to measure. [C]
- Every barrier group call ends the open render pass (list/metal.rs, barrier_groups, ends_pass true). Its comment says that keeping the pass open gave no fewer passes; section 5 explains why: the game sends barriers right before a target change [L].
- Busy street, moving: about 800 to 1,000 barrier calls and 4,000 records a frame, 2% skipped as no-ops (run move1) [C].
- **Next idea:** state 0x1C (content is dead) tells which targets need no load or store. Check whether the layer uses it.
- **Loads and stores, counted** (`reverse-engineering/live-game/deadpass.js`, 9 captures of run move1) [C]: 93 render passes and 186 attachments a frame; 827 MB loaded and 827 MB stored if nothing is compressed. The layer never uses "don't care" and ignores DiscardResource. Useless by the game's own barriers: 58 MB of loads, 28 MB of stores, about 5%. Small win. (A first count of 132 passes was wrong: indirect dispatches were taken as draws.)
- **Same targets opened again** (`reverse-engineering/live-game/passgaps.js`) [C]: about 14 of the 93 passes use exactly the targets of the pass before. Between them: dispatches and barriers on other things (8), barriers on other things only (4), nothing (2). Mostly the G-buffer, split by meshlet culling. The 1344x840 depth target is in 31 passes a frame.
- Merging those needs the culling of the second half to run before the first half draws: possible only when that culling does not read depth made by the first half [?].
- **Why the G-buffer is split** (`reverse-engineering/live-game/cullcuts.js`, both frames of frame-004056) [C]: not because a batch is full. Each G-buffer pass (67, 76, 69 and 77, 70, 73, 71, 75) starts with its own meshlet culling in two rounds, into two buffer sets that every pass uses again (lists 2 MB, arguments 32 KB), then draws into the same targets. So the next pass can only cull after this pass has drawn. (An earlier note here blamed a full batch: wrong. Making the buffers bigger would not help.)
- Limits in the culling code 0x14325B4F0 [C]: 0x80000 list entries, 0x400 draws, 0x1000 commands. Not reached in these frames, except perhaps one extra round in pass 76 [?].
- On a console a cut costs nothing. On a tile GPU each one stores and loads all targets again: 1344x840 x 29 bytes = 33 MB out and 33 MB in, before compression.
- **What the layer can do:** give every pass its own culling buffers (about 4 MB each). Then all culling can go before the first draw and the passes join into one. D3D12 shows only "buffer barrier + dispatch"; the ring is visible only in the engine code.
- **Cost of reopening the same targets** (`reverse-engineering/live-game/gbuf.js`, moving captures) [C for the counts, uncompressed bytes]: 630 to 960 MB a frame, about half of all target loads and stores. G-buffer split by culling only: 4 to 6 times a frame, 220 to 375 MB. G-buffer with nothing or only a barrier between: 2 to 3 times, 125 to 190 MB. Sun shadow map 2048x8192 split by culling: 3 times by day, 190 MB.
- **What a reopening really costs** (`reverse-engineering/live-game/passus.js move1`) [C for the measured pass times, L for the ceiling]: a whole G-buffer pass that begins with alpha-clip draws takes 143 us on average, its drawing included. So the byte counts above overstate it (Apple GPUs compress targets), and removing about 9 reopenings a frame saves at most about 1.3 ms of 54. Good to have in our own layer, where it is nearly free; not worth forcing into the D3D12 translation.
- Compute is 72% of GPU time. Order between dispatches matters more than render passes.

## 7. Resources
### Buffer object, created by 0x14006DC20(buffer, initial data or memory) [C unless marked]
| Offset | Meaning |
|---|---|
| +0x08 | element count |
| +0x0C | u16: bits 0-11 stride. Size = count x stride |
| +0x0E | u16 usage: 0x4 constant buffer (size rounded to 16, gets a view descriptor), 0x1, 0x2: only effect at creation is rounding the size to 16 [C], 0x10 -> resource flag 0x20000 (console only, indirect arguments [L]), 0x80 -> allow writes in shaders (flag 0x4) |
| +0x10 | byte: bits 0-1 and 3-4 memory kind for the allocator 0x142474690, bit 2 = this object owns the memory |
| +0x12 | tracking id + 1 (section 1) |
| +0x18 | address of the data. CPU and GPU share it |
| +0x20 | D3D12 resource, only made when needed (0x1455AC2B0 says so); device method +0x428, placed at an address |
| +0x38 | GPU address, or the constant buffer descriptor when usage has 0x4 |

- Addresses inside one special range are shifted by a fixed amount for the GPU (range start 0x149E1DAC0, size +8, target +0x10; address corrected 23 Dec, 41 functions use it) [C].
- The memory comes first and the resource object is placed on it. **For Metal:** one MTLBuffer per memory block and an address table are enough. Most buffers never need an object of their own.

### Texture description 0x144ECC940(out D3D12 description, in, creation flags, ...) [C]
Input: +0 width, +2 height, +4 depth or layers (u16 each), +6 kind (0 = 1D, 3 = 3D, other = 2D), +7 format (u16), +9 sample mode, +0xA mips, +0xB bit 0 readable in shaders [L], +0xD bits 0, 1 -> resource flags 0x400000, 0x800000.
- Samples = 1 << table[mode - 1], table 0x1461EDB14 = 1 2 3 4 0 0 1 1 2 0 1 2 3 1 2 3 4 for modes 1 to 17; mode 0 = 1 sample. So modes 1 to 4 = **2, 4, 8, 16** samples [C, table bytes read]. (An earlier version of this line said 1, 2, 4, 8: wrong.)
- Creation flags bits 5 to 7 become D3D12 resource flags 1, 2, 4 = render target, depth, shader writes (bit extract 0x305) [C]. Flag 0x8 without 0x20 = readable in shaders: this is what makes depth formats typeless [C].
- Depth formats are made as their typeless versions when they must be readable (D32S8 0x14 -> 0x13, D16 0x37 -> 0x35, D32 0x28 -> 0x27).
- Block compressed sizes are rounded up to 4.
- Resource flags 0x100000, 0x300000, 0x4000000 and 0x80300000 are console-only choices about depth and colour compression. Metal picks compression itself: ignore them.

### Textures that are really buffers [C, 0x14193E314]
When the creation flags are exactly 0x100, or have bit 0x200, **and** the memory kind (+0x10 bits 3-4) is 1 or 2, no texture is made. The game computes the linear size of all mips and makes a committed **buffer** in object field +0x20: kind 1 on the upload heap (type 2), kind 2 on the readback heap (type 3). For Metal: a shared MTLBuffer, and copies with it are buffer <-> texture copies. The copy call already hides the difference: both sides use the same record (section 14).

### Texture object, created by 0x14193DE10(texture, initial data or memory) [C unless marked]
| Offset | Meaning |
|---|---|
| +0x0E | u16 creation flags: 0x8 readable in shaders, 0x20 render target, 0x40 depth target, 0x80 shader writes; 0x100 (alone) or 0x200 = CPU copy, see below [C] |
| +0x10 | bits 0-1, 3-4 memory kind; bit 2 owns the memory; bit 4 memory was given by the caller |
| +0x12 | tracking id + 1 |
| +0x18 | memory address |
| +0x20 | D3D12 resource |
| +0x30 | list of textures that share the memory (low 3 bits of each link are a kind; kind 2 = shares) |
| +0x38 | the 16-byte description of section 7 |
| +0x44, +0x45 | flags: 0x8 own allocation (device method +0x3F8 with the clear value), 0x10 placed at once in given memory (+0x428) |

- **The best clear value sits in the tracking record**, right after the per-list states: at record +0x84 + 0x60 x subresources, four floats for colour, or depth + stencil byte. So the layer knows the clear value before the first clear: useful for load actions.
- A texture with no tracking id, no shared memory and no owner can be given only an address: the D3D12 resource is then made later (+0x20 stays 0).

### Views [C]
All views are small objects: +0x08 the resource, +0x12 or +0x18 the 6-byte range (first part, count: section 1), then the descriptor address.
- Colour target view 0x140CC2960(view, {mip, first layer, layers, u8 format at +0xC}): format 0 means the texture's own. Descriptor at +0x20, from the pool 0x140CC2A60. Kinds: 2D, 2D array, multisampled, multisampled array, 3D, 1D.
- Depth view 0x1414A6940(view, {mip, first layer, layers, read-only depth +0x10, read-only stencil +0x11}): the stencil bit is used only for formats with stencil (0x14, 0x76). Descriptor at +0x20.
- Read view 0x140164EE0(resource, description, descriptor): a thin call to CreateShaderResourceView (+0x90). Write view 0x1416475F0 the same with +0x98.
- **For Metal:** the range (mip, layer) and format are all a texture view needs. The descriptor address can hold the 8-byte texture id instead.

## 8. Pipelines
| Function | Device method | What |
|---|---|---|
| 0x142479760 | +0x2B0 CreatePipelineState (stream) | full graphics pipeline: vertex or mesh form. Program parts at +0x08 to +0x43 of the program |
| 0x142479F40 | +0x1B8 CreateDerivedGraphicsPipelineStateX | a variant of an existing pipeline: gives only the parts that differ |
| 0x14247FD30 | +0x1F0 CreateComputePipelineStateX | compute, result at program +0x120, root signature at +0x118 |
| 0x142480050 | +0x218 console method for compute, "deserialize" in WinMac | loads a prebuilt compute pipeline from the program at +0x138, +0x150 [L] |
| 0x140FA09F0 | +0x80 CreateRootSignature | root signature, cached by content |

[C for the methods, called at these offsets]
- **Metal 4 match:** a base pipeline plus derived variants is what Metal 4 calls an unspecialised pipeline that is specialised later (blend, write mask, target formats). So the layer can compile the shader once and specialise per state, as the game does.
- Variant records are described in section 15.
- In WinMac this method answers "not implemented" (device.rs:240, 0x1B8), so the game takes its error path and full pipelines are made instead [C for the answer, L for the path]. Our layer can do better: fewer shader compilations, so less stutter the first time a variant appears. Frequency not measured.

## 9. Optimisations tried from these findings (M6, busy downtown street, Series X profile, rays on)
| Idea | Result |
|---|---|
| Dispatches that share no memory may pass a barrier (`WINMAC_METAL_BARRIER_REACH=1`) | **No gain** [C]. One run, sides swapped every 20 s: day 46.5 ms GPU without, 45.6 with; night 51.6 and 52.1. Spread is 1 to 2 ms, so no difference shown. Of the dispatches behind a barrier 18% could go ahead, 69% really depend on something, 13% cannot be told |
| Clears wait for their own pass until the tracking releases the target (`WINMAC_METAL_CLEARS_WAIT=1`, section 37) | **No gain** [C]: about 5 fewer passes a frame, day GPU 44.9 ms without, 45.1 with |
| Skip useless loads and stores | not built: about 5% of target bytes |
| Join the G-buffer passes | not built: at most about 1.3 ms, needs own culling buffers per pass |

- So the game's barriers are mostly needed. Removing them is not where time can be won.
- The layer makes about 113 render passes a frame by day (131 at night) where the game asks for about 93: about 20 come from the translation itself (clears as own passes and similar [L]). An sga layer would not have them.
- At night the frame took about 80 ms but the GPU only 52. The rest is waiting or CPU work. This recorder build is compiled with little optimisation and traces every call, so do not take that as the play build's number [C for the numbers, no cause known].

## 10. How to put our layer in
- **The interface is a 16-byte object** made once per context by 0x144E6B090(context): method table, then the context. Kept in 0x1475E7EC0[context +0x12190]. The type at context +0x12295 picks the table: 1 or 2 graphics (0x1461ED2C0), 0 async (0x1461ECFC0), 3 stops the game [C].
- So there are two tables of 95 pointers to replace. But draws, clears, copies and queries are **direct calls**, not in the tables. They need their own hooks:

| Function | What |
|---|---|
| 0x140032520, 0x140032130 | state before a draw (section 5); draw entry points call them |
| 0x14248D000 / D1B0, 0x14248D350 / D500 | indirect draw, indirect indexed draw |
| 0x144E33E10, 0x14555E800 | indirect mesh draw |
| 0x1450A5EB0 | clear colour and depth |
| 0x1452DD400 -> 0x1404F4210 | all copies |
| 0x142482AE0, 0x142484330 | timestamps and queries, resolve |
| 0x140094360, 0x14248CD20 | indirect dispatch of the async queue, type 0x69 (section 51) |

- **Clear 0x1450A5EB0** [C]: works on the bound targets, not on a texture given by the caller. Colour: state 0x1D, ClearRenderTargetView (+0x1A0), then directly state 0xE (target). Depth: state 0x1E, then its target state again. In Metal the clear becomes the load action of the pass that follows, no barrier needed: the pass always follows on the same targets.
- Lowest level to cut: the list object at context +0x127C8. Everything above it (tracking, tables, splitting) could stay, but then the D3D12 shape stays too. Best cut for Metal 4: keep the shadow state of section 3, replace the flushes, the barrier builder (0x144DBF3C0), the resolver, the copies and the creation functions.

### Proof that the hook list is complete
`reverse-engineering/live-game/entries.js` takes the function behind each command from its return address. Over 145 captures (day, night, streets, driving, moving; about 2.3 million commands) [C]:

| Command | The only functions that record it |
|---|---|
| draw, indexed draw | 0x1400BFA70, 0x140274750, 0x14248CE00 |
| mesh draw | 0x14555E640 (jumps at its end, so its caller 0x14325B4F0 shows) |
| indirect | draws 0x14248D000, D1B0, D350, D500, mesh 0x144E33E10, 0x14555E800, dispatch 0x14248CA90, 0x14248CBE0 |
| dispatch | 0x140056A20, async 0x14013E340, 0x140094360, 0x14248CD20 (jumps at its end) |
| targets, graphics program | 0x140032520. Compute program: 0x14248C2A0 (async 0x14248C6B0) |
| root arguments | 0x140032130, 0x14248C2A0 |
| clears | 0x1450A5EB0 |
| buffer, texture, resource copies | 0x1404F4210; and 0x142490110 for ray structure data |
| barriers | 0x1400320E0; and 0x142490110, 0x1424908F0, 0x142490A20 around ray structures |
| memory write, wait | 0x144ED4670, 0x142484AD0 |
| list reset | 0x142474CC0 |

From the code side [C]: the draw flush 0x140032520 has 12 callers in 9 functions, the light one 0x140032130 the same 9 plus the full flush itself; the compute flush has 3 callers, the async one 3. All are in the table. So **about 25 functions carry everything the GPU does**. Not seen in captures, so not proven: queries and MetalFX-like extras added by WinMac.

## 11. Design: sga on Metal 4
What each engine part becomes. Facts are in the sections named; the choices here are ours, not tested.

| Engine | Metal 4 | Why |
|---|---|---|
| Context (one per recording thread and list, section 1, 3) | one MTL4CommandBuffer + allocator per list | lists are recorded in parallel and submitted in a fixed order |
| Finish list 0x140057300, ring packets, submission thread 0x142481E90 | keep the rings and the thread. Replace the two submit calls (queue +0x118) by one commit of up to 256 command buffers | it is the only place that submits (docs/graphics-interface/map.md 6) |
| Resolver 0x1402A42D0 (first-use notes) | keep it, but emit its result as a barrier at the start of the noted command buffer, not as an extra list | an extra list per fix-up costs a command buffer |
| Fence value, "write the value" of a work item | MTLSharedEvent per queue ring; the CPU value write stays in the submission thread | same order: submit, signal, write |
| 1 graphics and 4 async queues | 2 MTL4CommandQueues: graphics and one compute | Apple GPUs run compute beside render on their own; more queues only add events |
| Transition call 0x144DBCE00 and pending list | keep the state record; at the flush turn the pending records into one stage barrier (before stages OR, after stages OR) | Metal barriers are per stage, not per resource |
| State 5 (writable), "all shading" | take the stage from the bank of the bind and the queue flag (0x40, 0x100), so compute writes wait only for compute | D3D12 loses this (section 6). Measured gain of looser barriers in today's build: none, so correctness first |
| State 0x1C (end of life) and the overlap list at texture +0x30 | store action "don't care"; placement heap with alias barrier only when a new owner starts | exact lifetimes are known |
| Targets and clear (section 5, 10) | open the render encoder at the first draw after a target change; a clear with nothing drawn since becomes the load action | clear always works on bound targets |
| Tables A, B, C and prepared tables (section 3) | one argument buffer per bank in the upload ring; the 32-byte descriptor slot holds texture id, buffer address and size | the copy code 0x144D9EFC0 stays the same with 32-byte entries |
| Root constants, root buffers | MTL4ArgumentTable: addresses set directly | dirty bits already say what changed |
| Base pipeline + derived variants (section 8) | unspecialised pipeline, specialised per blend and format | one shader compile per program |
| Buffers placed at addresses (section 7) | one MTLBuffer per memory block, GPU address = block + offset | the CPU and GPU share addresses in the engine |
| Slot 8 (hold: do not split) | never end the command buffer inside; good places to keep one encoder | the engine marks them |
| Indirect draws and dispatches | mesh draws and dispatch read their arguments straight from the buffer; loops of many draws stay CPU loops with one indirect draw each | the game already records one call per draw (max 1) |

### Order to build it
1. A stand-in table that forwards all 95 slots and the 25 functions to the original code and counts them (proves the hooks; no graphics change).
2. Resources, views, uploads. 3. Compute only: dispatch flush, tables, barriers; compare results against the current layer. 4. Draws and targets. 5. Present, MetalFX. 6. Ray structures.

### Expected win, honestly
- Measured so far: looser barriers 0, joined G-buffer passes at most about 1.3 ms GPU, dead loads and stores about 5% of target bytes, about 20 fewer render passes a frame.
- CPU side: on the native ARM64 build at most 2 to 3 ms of about 45 by day, about 6 late in a run (section 13). The larger numbers seen first were Rosetta.
- Async jobs on their own queue: at most 2.5 to 4 ms (sections 18, 20).
- Together that is an upper limit of roughly 6 to 8 ms of 45, and real gains are smaller, since the parts overlap.
- Shaders stay the largest GPU cost and an sga layer does not change them.

## 12. When the engine skips a barrier (0x144DBE690)
Asked by 0x144DBDA30 (called from 0x144DBD6C0 and 0x14506D4F0) for each mip and slice, or once when all parts share a state. Inputs: context type, stored state word, wanted state + queue flags. True = barrier needed [C for the branches read, L for the full list of pairs].
1. **Queue differs**: bits 28 and 29 of the stored word say which queue owned it. Wanted flags 0x40 (graphics), 0x100 (compute), 0x80 are tested against it. Any mismatch: needed.
2. **Same state**: stored word (without bits 28, 29) equals the table entry of the wanted state (0x1461E0760 + state x 4): not needed.
3. **Already covered**: for wanted states 3 to 0x1F a switch (0x14674E450) compares the stored word with about 11 combined read states (made once at first use, 0x1475E7E60 and on). If the stored one is a combination that contains the wanted read, or the depth plane is already readable: not needed.
So the engine already removes repeated read-to-read barriers. Our layer gets only real changes and should not add a second filter. The per-part loop also means mip chains (write mip N, read mip N-1) arrive as separate records.

## 13. CPU cost of today's layer (run prof1: optimised build, no tracing, downtown by day, mostly)
WinMac's own profiler, 90 s, 1,476 frames, 61 ms a frame. **The profiler itself slows the game** (it holds each thread about 1 ms a look), so use the shares, not the frame time. Thread time per frame, summed over threads:

| Where | ms a frame | Note |
|---|---|---|
| Layer (winmac.exe) | 189 | of it 52 is one thread only waiting for the GPU (`Metal::wait`) |
| Game | 71 | |
| System DLLs, Wine | 37 | |

Threads that matter [C]:
- **"metal submit" is busy 48.6 of 61 ms, alone, in series**: `submit_words` 34.0, `present` 13.5. If that is work and not hidden waiting, it is the closest thing to a second limit after the GPU. [? until split]
- Game's main thread (376): 43.5 busy. Mostly the game's own code plus some sound mixing by the layer.
- Recording threads (576, 584, 568, ...): 15 to 17 each. Descriptor heap code (`MetalHeap::cached_view, sync_changed, set_slot, write_cached`), root argument building (`arguments_into`) and hashing show at the top. An sga layer needs none of these: the engine hands over views and tables directly.

## 14. Copies, uploads, queries
### Copy 0x1404F4210(context + 0x12780, target, source)
Both sides are the same 0x40-byte record [C from the reads]:
| Offset | Meaning |
|---|---|
| +0x00 | 0 = resource, 1 = plain CPU data (source only seen) |
| +0x08 | resource object (buffer or texture) |
| +0x10, +0x18 | data pointer / offset, row bytes [L]; +0x18 = -1 means everything |
| +0x28, +0x34 | first and end row or box, target side [L] |
| +0x30, +0x34 | box end, source side [L] |
| +0x38 | subresource, -1 = all |

What it does:
1. Sends pending barriers and opens the list if there is none (0x140188430).
2. **Source is CPU data**: row bytes rounded up to 256. Smaller than 0x1475DF1CC: context upload memory (0x144DA9F50 area), else a temporary buffer. Then a buffer-to-texture copy.
3. **Buffer or texture**: decided by (flags +0x10 & 0x1F80) == 0x980, the "this is a texture" test used everywhere in sga. Different format class (+0x3F) or a depth format takes the slower footprint path.
4. **At least one subresource -1 (corrected in section 49) and both plain textures**: CopyResource (+0x88 family). Otherwise CopyTextureRegionX / CopyBufferRegion (console +0x2A8, +0x2B0; standard +0x78).
Metal: buffer to texture and texture to texture map one to one on the compute encoder's copy commands. No format conversion happens in any path read.

Real use, one day frame: three full-screen copies (1344 x 840) and ping-pong copies of small simulation textures (256 and 512 square, format 42) in both directions. The ping-pong ones could be swaps, but they are tiny.

### Upload memory
Slots 2 to 4 all end in one linear allocator of the context (0x144D9F3E0, 0x144D9F400). 0x144D9F420 turns a CPU address into the page number of the big upload block (base 0x1475DF1B8, page size 0x1475DF1CC; the same number is the limit above which a temporary buffer is made). So one persistent MTLBuffer for the block is enough: GPU address = block address + (CPU pointer - base).
The allocator goes **downwards** [C]: cursor at context +0x12810, bytes left at +0x12818, new = cursor - size rounded down to the alignment (counted from the block base). Slot 1 only tries the current page; 2 to 4 fetch a new page when it is full.
Slots 42 and 43 [C for the steps]: if the given object is not ready, mark the list as used and split it; 43 then also returns the wrapper. Likely "do not let this list wait for an unfinished object" [L].

### Queries [C]
Query set object: +0x3A type (2 = timestamp), +0x08 count, +0x40 allocator, +0x48 one used-byte per query, +0x58 query heap or, for timestamps, a GPU address, +0x60 result buffer, +0x68 D3D12 query type.
- 0x142482AE0(context, set, index): type 2 writes a 64-bit time to address + index x 8 (list +0x240, bottom of pipe). Others EndQuery (+0xE8).
- 0x142484330: resolves each run of used entries (+0xF0). Nothing to do for timestamps: they are already in memory.
Metal: counter heap for timestamps, visibility result buffer for occlusion.

## 15. Derived pipelines, in detail (0x142479F40)
State key given by the caller: blend index u16 +0x10, depth-stencil index u16 +0x12, raster index u8 +0x14. Each points into a table of prepared states. The function looks up a hash of the key in a per-program map; if missing it writes only the records that **differ from the base pipeline** (0x14C bytes each) and calls +0x1B8 [C]:
| Record kind | Content | Written when |
|---|---|---|
| 0 | depth and stencil: tests, masks, front and back stencil ops | depth-stencil index differs |
| 1 | raster: fill or cull choice and four small values | raster index differs |
| 2 | blend: 8 targets with enable, factors, ops, write mask | blend index differs |
| 5 | a second depth-stencil record: 16 zero bytes, then the same stencil read and write masks (+0x14, +0x15), then zero. Only when the state's byte +0xF is 1 [C]. What the console does with it: console stencil culling [?]. No extra state for Metal: the masks already come with kind 0 | with kind 0 |
| 4 | is a value inside the kind 2 loop, not a record kind | |
Names of the records are [L] from the shape of the data.

**So a variant never changes shaders or target formats.** In Metal, depth-stencil and raster are not part of the pipeline at all (encoder state). Only kind 2, blend, needs a specialised pipeline. Number of real Metal variants = programs x blend states used, much fewer than D3D12 pipelines.
- **When deriving fails, the game builds a full pipeline** [C, 0x142479760]: it hashes the state, calls 0x142479F40 if the library at 0x1475DDB90 exists, and when the answer is null builds the whole description (0x32000 bytes of scratch) and calls CreatePipelineState (+0x2B0, a stream of 0x2B0 bytes). WinMac answers "not implemented" to +0x1B8, so every variant is a complete pipeline today, shaders included.
- **For a direct layer:** depth, stencil and raster variants cost nothing (encoder state), blend variants are a cheap specialisation. Fewer compiles while playing, which is what causes hitches; no gain in steady frames.
- **Measured** (`reverse-engineering/live-game/variants.js`, runs move1 and cpu1): 3,380 render pipelines, 2,419 different shader sets, so 28% are repeats of shaders already built. Upper limit for what deriving saves: repeats that differ in target formats still need their own Metal pipeline.

### Split without the profiler (run cpu1, downtown by day, optimised build)
Frame 68.8 ms, GPU 50.4 to 51.1 ms. Bridge timers over 5 s and 73 frames: **submit 48.9 ms a frame, present 9.5 ms**, both on the one submit thread = 58 of 68.8 ms. Real CPU of that thread (`reverse-engineering/live-game/cputhreads.js`): about 43% of a core = 29 ms a frame [L: matched by thread order]. So about 20 ms a frame is waiting inside submit, cause open. The game's main thread is the busiest: 80% of a core, 55 ms a frame.
**In this run the GPU is not the only limit: about 18 ms a frame pass without GPU work.**

## 16. Parallel recording on Metal 4 (rules read in this Mac's SDK headers)
Why it matters: the engine records its lists on several threads. WinMac turns each list into a word stream and then **one thread encodes all of it to Metal** (section 13). A direct layer can encode on the recording threads.
- `commit:count:` takes an array of command buffers and runs them in array order: the same shape as the engine's packet ring (up to 256 lists a batch, submission thread 0x142481E90) [C].
- **A render pass may continue over several command buffers**: options Suspending and Resuming. First only suspends, last only resumes, middle ones do both, all in one commit. So a G-buffer pass recorded by several engine threads needs no reload of its targets, if the lists follow each other with the same targets and nothing else between.
- `barrierAfterQueueStages:beforeStages:` at the start of an encoder = the engine's first-use fix-up without an extra command buffer (section 1).
- **Trap:** barriers do not chain through an empty stage. "dispatch -> blit" then "blit -> dispatch" only orders the two dispatches if blit work was really encoded between them. So never forward a pair of engine barriers as two hops: join them into the direct one.
- A pipeline variant made by the compiler from an unspecialised pipeline changes only the unspecialised parts (MTL4Compiler.h): same idea as section 15.
- WinMac makes one Metal queue for all D3D12 queues, so async compute would not overlap there even when turned on. A direct layer needs a second MTL4CommandQueue and an event per wait.

### GPU timing itself costs a lot
Same street and build, only `WINMAC_METAL_GPU_TIMES` on or off [C, one run each]: day 68.8 -> 60 ms a frame, submit 48.9 -> about 36 to 40 ms. GPU time about the same (50 -> 49). So all earlier frame rates taken with per-pass timing on are about 9 ms too slow; the per-pass GPU times stay usable. Compare speed only with TIMES=off.
Bridge changes need a separate build: `sh tools/macos/metal-bridge.sh <empty dir> none`, then copy winmac_metal.so into target/metal/x86_64-unix with the game stopped. The run script does not rebuild it.

### GPU busy and idle, measured (run cpu3, no GPU timing, downtown by day) — this replaces the "CPU is the limit" reading above
| Per 5 s, about 97 frames | |
|---|---|
| Frame | 50 to 52.5 ms (19 to 20 fps) |
| GPU busy | 4,220 to 4,433 ms = **85 to 88%** |
| GPU idle | 570 to 790 ms = 12 to 15%; of it 365 to 590 ms because the next command buffer was not committed yet |
| submit | 2,700 ms = 27 to 28 ms a frame |
| waiting for a ring slot, for the lock | 0 |
| present | 1,480 to 1,740 ms, mostly waiting (CPU time tiny) |
| stream decoded by the submit thread | 24 million words = 2 MB a frame |

- **So the most a direct layer can win on the CPU side here is the idle part: about 12 to 15% of the frame, 52 -> about 45 ms.** The GPU stays the main limit.
- The 69 ms and 60 ms runs before had GPU timing on, or differ for reasons not known: runs of the same setup vary by up to 15%. Compare only inside one run (A/B).
- The "cpu" field of the new line is in the wrong unit under Rosetta (raw ticks, x 41.67): 39 to 40 means about 1,650 ms, so about 60% of submit is real work. The rest is not explained: not the ring, not the lock [?].
- **Night, same run:** frame 60 to 64 ms, GPU busy 74 to 79%, idle **1,030 to 1,290 ms per 5 s = 21 to 26%**, of it 875 to 1,035 ms from late commits = 11 to 13 ms a frame. submit about 37 ms a frame. So the CPU side costs about twice as much at night as by day.

## 17. One list class, used by both context kinds
The graphics context holds it at +0x12780, the async context at +0x12300. Offsets inside agree in both [C]:
| Offset | Meaning | graphics context | async context |
|---|---|---|---|
| +0x48 | live command list | +0x127C8 | +0x12348 |
| +0x90, +0x98 | upload cursor (downwards), bytes left | +0x12810, +0x12818 | +0x12390, +0x12398 |
| +0xA0 | pending barrier groups | +0x12820 | +0x123A0 |
| +0x1B1A0 | group count, then per-kind counts | +0x2D920 | +0x2D4A0 |

- Barrier send: 0x1400320E0 (graphics), 0x144DA61B0 (async): both open the list if needed, call method +0x490 and clear the counts.
- The copy function 0x1404F4210 takes this object, not the context: the same code serves both kinds.
- Async differs in: opening (0x142474A90), dispatch (0x14013E340, 0x140094360, 0x14248CD20), compute flush (0x14248C6B0), split test (0x144F25D00, graphics 0x144E88F60), 64-bit write, wait and 32-bit write (0x1407D2150, 0x14248FF40, 0x14248FFD0), ray structures (0x140FE4E50, 0x140BD96A0, 0x140EA6C60). No draws, no clears.
- The game turns async on itself: 0x14A943959 = 1 set in 0x1419F4DF0, read when the queues are made (0x142478440) and by 0x1443C38A0, 0x1443C4140, 0x14522DDA0. WinMac writes 0 there when it adds recording threads.
So a direct layer needs one list class and two flush functions, not two layers.

### Where the GPU runs dry (run gap1, day, per 5 s)
- encoding 970 to 1,030 ms, nothing handed over yet 40 to 110 ms, committed but not started 230 to 375 ms.
- By place in the frame: command buffers **2 to 5 after the present** hold nearly all of it (number 4 alone 460 to 570 ms). Later ones: none.
- So the GPU starves at the **start of a frame**, while the submit thread is encoding the first buffers. That thread was just inside `present` for about 16 ms with almost no CPU time. Likely chain [L]: present waits for a drawable -> the next frame's first buffers are encoded late -> the GPU has nothing. In a direct layer: never wait for a drawable on the thread that encodes.

### Whole scenes, two runs that agree (gap1 and cpu3, `reverse-engineering/live-game/abdry.js`; ± is twice the standard error)
| | frame | GPU work | GPU idle | submit | present |
|---|---|---|---|---|---|
| day | 55.5 ±2.0 / 55.9 ±1.9 ms | 47.8 / 47.4 | 18.0 / 19.8% | 32 ms | 15 ms |
| night | 65.0 ±1.2 / 65.4 ±1.1 ms | 51.1 / 52.0 | 25.8 / 24.9% | 41 ms | 12 to 13 ms |

**Upper limit for anything that only fixes the CPU side: day 56 -> 46 ms, night 65 -> 49 ms.** This replaces the "12 to 15%" above (that was a short window).
Cause of the late start [C in code]: WinMac's present_depth is 1, so the game may not record the next frame before the last present is done (crates/winmac-gpu/src/metal/queue.rs). Its comment says depth 2 lets encoding overlap the GPU. A/B with depth 2 is running (depth1, control depthctl).

### Cross-queue pairs for Metal
Signal and wait (slots 71 to 74) are recorded inside lists, at any point. Metal events work only between command buffers of a queue (`signalEvent`, `waitForEvent` on MTL4CommandQueue). So the layer must **end the command buffer at each signal and before each wait**. The engine splits its lists near them anyway (0x144E88F60). Batches of pending barriers are limited to 0x100 groups and 0x400 barriers; then the engine sends them early.

## 18. The async compute queues, seen live (run async1, `reverse-engineering/live-game/asynclists.js`) [C]
Async on: WINMAC_SUBRENDER_WORKERS=5 (WinMac then leaves the game's own switch alone). First capture ever of this half. **7 jobs a frame, one list each**, on 4 queues in turn (job 1 is on A4 in one frame and A1 in the next, so the queue number means nothing):

| Order in the frame | Job | Size |
|---|---|---|
| 1 | cull batches: props, trees, grass, imposters, then meshlets (CS_*_BatchCull, CS_BatchCullBatchCSMeshlets) | 15 dispatches, 2 indirect |
| 2 | the same cull for another view, without the meshlet step | 8 |
| 3 | hair strands: simulate, constraints, interpolate (CS_SolvePerVertConstraint, CS_InterpolateStrands) | 227 |
| 4 | skinning of all people and hair meshes, then **3 ray structure builds** (CSComputeSkinning*) | 508 |
| 5 | particles: emit, update, visibility, sort (CS_Emit_*, CS_UpdateParticles) | 70 + 93 indirect |
| 6 | light atlas for particles, distant window culling (ptfx_CS_lightAtlas_*) | 11 + 61 indirect |
| 7 | wind field: advect, pressure solve (CS_AdvectStep, CS_ProjectionIteration) | 17 to 19 |

- Jobs 1 to 3 start with the frame (lists 2 to 4 of about 195), 4 and 5 around list 38, 6 and 7 around list 83.
- Each list begins with 1 to 3 GPU waits on 64-bit values; the graphics queue waits for them later (10 waits a frame). Signals are written with the last barrier (0x1407D2150, 0x1406C6630).
- With async off, the same work runs on the graphics queue. All functions used are on the hook list of section 10: the list is complete for both halves (0x14248FFD0, async 32-bit write, not seen).
- **What a direct layer should do:** put these 7 jobs on a second MTL4CommandQueue. None of them touches a render target, so they can overlap shadow and G-buffer passes. WinMac today runs them in line on its one queue.
- **GPU cost of the 7 jobs** when run in line (`reverse-engineering/live-game/asynccost.js`, runs move1 and cpu1): together **2.5 to 4.0 ms a frame** out of about 40 ms attributed. Skinning and ray builds (job 4) 1.9 to 2.2, main cull (1) 0.4 to 1.6, the other five under 0.3 together. So overlapping them on a second queue wins at most that much.

### Where the time could come from, in order (all upper limits, none added up)
1. Frame start gap, CPU side: 10 ms by day, 16 ms at night under Rosetta; **only about 2 to 6 ms on the native build** (section 13).
2. Async jobs on a second queue: 2.5 to 4 ms.
3. Joining split G-buffer passes: 1.3 ms.
4. Useless loads and stores: about 5% of target bytes, not measurable so far.
5. Looser barriers: 0.

### Present depth 2: no effect (run depth1, 20 flips, 1 against 2)
day 53.3 ±4.1 vs 53.1 ±3.0 ms, night 65.1 ±1.6 vs 65.8 ±1.5 ms, GPU idle 14 vs 15% and 21.5 vs 21.3%. Control (run depthctl, 1 against 1): day 55.7 ±3.6 vs 56.4 ±3.2, night 66.9 ±1.7 vs 66.1 ±2.3, so differences under about 1 ms are noise. The idea was wrong: the game was not what held the start back. Left to test: the encoding thread sleeping in present (15 to 21 ms a frame) while the next frame's lists wait.
### On the native ARM64 build the CPU side is no longer a limit (run nat1, 23 Dec) [C]
All numbers above came from the x86 build under Rosetta. The user plays the native ARM64 build. Same street, day, same settings:
| | Rosetta | native ARM64 |
|---|---|---|
| frame | 53 to 56 ms | **44 to 46 ms** |
| submit thread, encoding | 26 to 29 ms | **7.6 to 7.9 ms** |
| GPU idle | 14 to 18% | **4 to 6%** |
| GPU work | 48 ms | 44 to 46 ms |

Night, same run: frame 52 to 55 ms (Rosetta 66), GPU work 50 to 51, idle 12%, submit 22 to 23 ms.
So most of the 10 to 16 ms of "frame start gap" is a Rosetta cost. Natively up to 2 to 3 ms are left by day and up to about 6 ms late in the run.
**Encoding gets slower during the run, not by scene** [C]: CPU time per command word rises steadily from 26 to 75 ns, starting while it is still day. The words per frame stay about the same, and macOS reports no heat warning. At the end the thread also spends about 10 ms a frame not running. Guess [L]: the encoding thread has default priority while the game's threads are raised, so it ends up on efficiency cores (M6: 2 super, 4 performance, 6 efficiency). Test: switch WINMAC_METAL_SUBMIT_IMPORTANCE (0 or 31), run prio1. **Day and night runs always came in this order, so earlier "night is slower" CPU numbers may partly be "later is slower".**

## 19. The header to build against: `prototypes/first-layer/sga_abi.h`
Generated by `node work/sgaheader.js` from the exe and section 4. Holds: both tables of 95 slots with their addresses and meaning, 43 direct functions, 31 context offsets, the 35 resource states as sync, access and layout values (with the second plane), and a hash of the first 32 bytes of every function. `prototypes/first-layer/check.cpp` verifies all 227 addresses against an exe: **0 wrong** on this build. A layer should run the same check in memory before it hooks anything, and give up on any mismatch.
- Only 6 of the 95 slots share code between the graphics and the async table, so both tables need their own replacements.
- The offsets are those of the graphics context. Async: section 17.

## 20. Second Metal queue for the async jobs: design, not built
From reading WinMac's submission (`crates/winmac-gpu/src/metal/queue.rs`, `tools/metal/bridge/mtl4-cmd-submit.h`) [C for what is there]:
- All D3D12 queues end in one FIFO of jobs, one encoding thread, one MTL4CommandQueue. Neighbouring batches are merged. A GPU wait on a 64-bit value counts as met as soon as an earlier batch will write it, because one queue keeps the order. "Finished" is one rising number (`event`, `serial`); freeing memory, paying fence values and reusing allocators all depend on it.
- So nothing of the 7 async jobs can overlap today, whatever the game asks for. On one queue they also cannot: Metal barriers name stages, not resources, so the next compute barrier of the graphics work waits for the async dispatches too.

What a second queue needs:
1. Keep the D3D12 queue of a batch, never merge batches of different queues.
2. Before an async batch: graphics queue signals an event, async queue waits for it. After it: async queue signals its own event.
3. The graphics queue waits for that event **only** at the list whose 64-bit wait reads the async batch's value (10 a frame), not in submission order.
4. "Finished" = the graphics number, but never past an async batch that is still open. That one rule keeps freeing, fences and allocators correct.
5. Encoder state kept between command buffers (pending queue barrier, last pass was a render pass) must be separate for each queue.

Risk: job 4 ends in 3 ray structure builds. If one dependency is missed, rays walk a half-built structure, which can hang the GPU. So start with jobs 5, 6 and 7 (no ray data), check pictures, then 3, 1, 2, and 4 last. Upper limit of the gain: 2.5 to 4 ms of about 45, most of it in job 4 (section 18). **Not started: it needs the user at the machine.**

## 21. Where native GPU time goes, by program (run natcost, day, `reverse-engineering/live-game/progcost.js`)

Native ARM64, busy street by day, TIMES=2, median of 24 windows of 5 s: compute 3,337 ms, render 926 ms, so about 78% compute.
**Read as rough shares only**: TIMES=2 gives every program its own encoder and makes the frame 77 ms instead of 44.

| ms per 5 s | programs | name |
|---|---|---|
| 667 | 187 | CS_RaytracingResolve, one program per material (see the warning) |
| 233 | 1 | CS_Gather_Classified_8 |
| 178 | 1 | MetalFX frame generation |
| 130 | 1 | WinMac: ray structure builds |
| 129 | 1 | MetalFX upscale |
| 116 | 1 | CS_ShadowRenderTiledCascades |
| 62 | 1 | CS_Gather_Classified_10 |
| 41 | 1 | CS_ReconstructRaymarchClassifiedNoAlpha |

- **Warning on the first row** [L]: many hundreds of these dispatches run per frame and most were empty in the captures looked at (docs/engine/frame-graph.md). The row works out at very roughly 18 us per dispatch (dispatch count estimated, not measured in this run), so much of it can be the extra encoder, fences and timestamps that TIMES=2 adds. (An extra encoder alone costs only about 0.3 us in `prototypes/first-layer/emptycost.m`, so this explanation is weak and the row is still open.) It does not show that material shading is the top cost. Supporting facts: with rays on, about 200 of 1,100 such dispatches in a capture had work (docs/engine/render-pipeline.md, "Rays hit"), and docs/engine/frame-graph.md found the same distortion before.
- **First row settled** [C] (`reverse-engineering/live-game/resolvecost.js`): with whole runs of dispatches in one encoder (TIMES=1, run reach1, same street, rays on), the encoders that start with CS_RaytracingResolve or CS_DummyResolve take **2.2 ms a frame, 4.6% by day and 4.4% by night**, for 565 and 525 dispatches. The one-encoder-per-program run shows 10.8 ms and 17.6% for the same work, about 17 us per dispatch instead of 4. So the row above was mostly the measuring. Shading ray hits is not a big target. (Counted by the first program of an encoder, all of them hold other programs too; about 80 dispatches a frame sit in encoders that start with something else.)
- **Same day scene without that distortion**, share by the program an encoder starts with (so "and what follows it"): CS_RaytraceVBuffer_RayBinning 14.7%, MetalFX frame generation 7.5%, ped skinning 7.3%, ray hit shading 6.9%, irradiance cache shadow rays 6.7%, MetalFX upscale 6.5%, cascade meshlet culling 6.0%, light clusters 4.0%, final gather 3.9%. These are shares of the summed rows (3,131 ms per 5 s), not of all GPU time (4,642). Render passes are 29% there, not 22%.
- Render passes are about a fifth of the GPU time, so merging passes cannot win much here.
- Medians only: the scene load gives outliers of several seconds.

### Indirect arguments: the game says when they are fresh [C for the counts]
`reverse-engineering/live-game/indneed.js` (100 captures, three sets), per frame, compute only:

| captures | indirect dispatches | runs of them (about WinMac's clamp stops) | stops the game asks for |
|---|---|---|---|
| async1 (40) | 859 | 80 | 59 |
| old (30) | 985 | 105 | 79 |
| tour (30) | 576 | 63 | 47 |

- "Asks for" = a barrier whose access after includes 0x200 (indirect argument) before the next indirect dispatch.
- Material dispatches run back to back, 21 to 92 at a time, with no barrier inside a run (`reverse-engineering/live-game/binseq.js`, one capture).
- WinMac today copies every argument through a clamp step and restarts the encoder after it (WINMAC_METAL_DIRECT_INDIRECT_COMPUTE=0). Mode 1 has no stop at all and made far scenery blink on another Mac; modes 2 to 4 stop after any barrier.
- Rule for a direct layer: read the arguments in place, and stop only where the barrier names access 0x200. Not measured yet.

**Is it safe to trust the marks? Yes in all captures [C]** (`reverse-engineering/live-game/indrule.js`, 110 captures): per frame, stops after any barrier 87.9 / 62.5 / 104.5 (async1 / tour / old), stops at 0x200 barriers 54.2 / 40.6 / 66.8. Uses whose argument buffer left a write state without a 0x200 barrier since the last stop: **0**. (These counts restart at every list; the 59 / 79 / 47 above carried a pending barrier across lists and paired differently, so use this row.) About 1.8% of async1 uses (0.9% tour) read a shared 182 MB buffer whose latest barrier named another state (`reverse-engineering/live-game/indstate.js`), but never after an unmarked write.

### Most indirect work is empty [C]
`reverse-engineering/live-game/empties.js` (41 async1 captures, rays on, sizes read back after the GPU ran), per frame:

| | total | empty |
|---|---|---|
| indirect dispatches | 1,115 | 701 (63%), of which CS_RaytracingResolve 485 of 652 |
| indirect draws | 5,220 | 2,752 (53%) |

The game records every material and every draw batch, and the GPU zeroes the counts. (The totals are higher than in the table above because captures without sizes are left out here.)
**An empty dispatch is nearly free** (`prototypes/first-layer/emptycost.m`, this M6, Metal 3 queue, tiny shader, no game running, two rounds): 0.13 to 0.23 us each, the same as one with a single group; 0.32 to 0.47 us with its own encoder. 700 a frame is then under 0.2 ms, so removing them is not worth it. Not covered: the CPU cost of recording them, and empty draws.

## 22. Priority of the encoding thread (run prio1, native, A = importance 0, B = 31, 20 s sides)

| scene | side | frame ms | GPU ms | GPU idle % | submit ms/frame |
|---|---|---|---|---|---|
| day | A | 51.2 ±4.2 | 46.9 ±1.1 | 12.5 ±5.1 | 25.2 ±6.0 |
| day | B | 51.4 ±3.3 | 47.3 ±1.8 | 12.7 ±4.2 | 14.5 ±1.9 |
| night | A | 58.8 ±2.3 | 47.8 ±2.5 | 22.5 ±0.9 | 37.9 ±1.3 |
| night | B | 58.0 ±1.5 | 50.2 ±1.6 | 19.3 ±1.0 | 20.9 ±0.5 |

- Encoding time drops by about 40 to 45% [C]. That fits the thread being placed on slower cores or being preempted at default priority [L]; cores were not recorded.
- Frame time does not change beyond the noise, so this is not a win to ship by itself.
- Caution: capture-reading scripts ran on the Mac during this run, and both sides are slower than nat1 (day 44 to 45 ms, submit 8 to 8.5 ms; night 52 to 55 ms, submit 22 to 23 ms). Extra CPU load probably made the priority matter more. Repeat on a quiet Mac before relying on the size.

## 23. First piece of a direct layer, live in the game (run standin1, `prototypes/first-layer/standin.rs`) [C]

Native ARM64 build (Wine ARM64 + FEX). All 95 slots of both tables and all 37 functions matched their hashes in memory and were hooked with counting stubs that forward unchanged. Day and night scenes ran to the end, no fault in the log, day picture correct by eye. Frame times (day 48, night 56 ms) sit between those of nat1 and prio1, so the hooks cost nothing visible; there was no same-run control.
**This proves the hooking method and the addresses, not a replacement**: nothing has been answered by our own code yet.

Median calls per frame (`node run/standin.js standin1 <from> <to>`; a frame = one call of graphics slot 37):

| | day | night | through the table |
|---|---|---|---|
| graphics dispatch | 691 | 580 | slot 44: 391 / 292 |
| graphics indirect dispatch (a + b) | 1,031 | 930 | slot 45: 68 / 68 |
| async-type dispatch | 829 | 1,079 | slot 44: 819 / 991 |
| async-type indirect dispatch (a) | 138 | 240 | slot 45: 138 / 240 |
| draws, all kinds | 4,719 | 6,058 | none: always called directly |
| barriers built / sent | 3,261 / 563 | 3,177 / 530 | |
| argument flushes before draws | 4,782 | 6,081 | |
| lists reset | 198 | 233 | |
| buffers / textures created | 18 / 3 | 10 / 1 | |

- **A layer must hook the functions, not only the two tables**: about 93% of the graphics indirect dispatches and over 40% of the direct ones bypass slots 44 and 45. So for dispatches the direct functions of section 10 are the main road, not a side case (point 1 of "Consequences for the layer").
- Busiest table entries: graphics slot 26 (3,101 a frame by day), 18 (1,139 by day, 151 at night), 44; async slot 26 (1,426), 25 and 44.
- The per-frame numbers are medians per counter, so rows need not add up exactly.

## 24. Rosetta twin of the native runs (run ros1, A/A, 23 Dec)

| scene | side | frame ms | GPU ms | GPU idle % | submit ms/frame |
|---|---|---|---|---|---|
| day | A | 51.1 ±4.5 | 47.0 ±2.0 | 13.2 ±4.6 | 24.2 ±4.8 |
| day | B | 52.8 ±3.2 | 46.8 ±1.5 | 16.1 ±3.7 | 26.5 ±3.7 |
| night | A | 60.7 ±2.0 | 50.8 ±2.0 | 20.9 ±0.9 | 34.5 ±1.6 |
| night | B | 60.3 ±1.7 | 50.1 ±1.8 | 20.9 ±1.0 | 34.1 ±1.2 |

GPU time is the same as native (nat1 day 44 to 45, night 50 to 51 ms). The frame is longer than nat1 (day 44 to 45, night 52 to 55 ms), which goes with the longer submit time. Native runs vary between themselves, though (prio1 side A: 51 and 59 ms), so the gain of native over Rosetta is roughly 0 to 8 ms, not one number.

## 25. Indirect arguments in place, measured (run inplace1, native, A = off, B = on, 20 s sides)

Switch WINMAC_METAL_ARGUMENTS_IN_PLACE (recorder only, off by default): single indirect compute dispatches read the game's own arguments, and the encoder is ended only after a barrier to access 0x200.

| scene | side | frame ms | GPU ms | GPU idle % | submit ms/frame |
|---|---|---|---|---|---|
| day | A | 48.2 ±2.5 | 46.4 ±1.2 | 9.1 ±3.9 | 14.8 ±4.3 |
| day | B | 48.3 ±2.1 | 45.1 ±1.2 | 10.6 ±3.9 | 16.3 ±3.7 |
| night | A | 56.8 ±2.4 | 49.5 ±2.4 | 17.7 ±1.0 | 27.0 ±1.0 |
| night | B | 58.2 ±2.0 | 50.5 ±1.8 | 18.9 ±1.3 | 26.4 ±1.0 |

- The switch works: on side B no dispatch was copied, and about 5,900 encoder ends replaced about 11,500 copy batches per 5 s.
- **No speed gain beyond the noise (about 2 ms).** A direct layer should still do it, because it is simpler, not because it is faster.
- No GPU error in the log; one still picture per scene looked right. **Blinking for single frames was not tested**, so do not put this in a play build on this evidence.

### What CS_Gather_Classified_N is [C for place and counts]
Cloud gather in pass 11 (docs/engine/render-pipeline.md): tiles are sorted into 32 classes (5 bits) and each class has its own program; the largest first. Together they cover about 1,280 groups of 8x4, about 40,000 pixels, the size of the 252x158 cloud target. In the async1 captures only classes 0, 1, 2 and 18 had work; in natcost class 8 took the cost (most likely another sky [L]). So its 233 ms per 5 s is tied to the clouds of that scene, not a constant.

## 26. State table checked against 1.5 million barriers, and the second barrier path

### Check [C]
`node run/statecheck.js run/frames-*/frame-*.txt`: 1,519,352 enhanced barrier records from six capture sets. Of the 3,038,704 sides (sync + access), 3,028,556 (99.67%) are exactly a state of the table in section 2. The other 10,148 are all buffers with **several states combined**, and come from the path below. No other mismatch. Layouts are not in the captures' text, so they were not checked.
Records with equal sides: state 5 (333,922), as rule 1 of the builder says; also 3,958 depth write and 1,922 colour target ones, most likely 0xF <-> 0x1E and 0xE <-> 0x1D, which are different states with the same values [L]; and 8 combined ones.

### The shared-buffer path [C, read in code]
- Slots 46, 51, 56, 61 and 66 call 0x140036550 (graphics) or 0x144E3A610 (async) with an old and a new state. Neither uses the normal builder 0x144DBF3C0.
- Before use, states 3, 4 and 0xC, 0xD are replaced: 3 and 4 by 1, 0xC by 8, 0xD by 9.
- The first call in a batch appends one buffer record for the global buffer object 0x1475DF0E8 (0x140036930 / 0x140035D70) and keeps its address at +0x1B1B0 of the barrier block (context +0x2D930 graphics, +0x2D4B0 async).
- Every later call ORs sync before, sync after, access before and access after into that record, until the batch is sent (0x1400320E0, 0x144DA61B0 clear the pointer).
- In the captures all combined records name the same 182,452,224-byte buffer, for example access 0x290 -> 0x10 (indirect + shader read + writable -> writable).
- Four functions append buffer records in all: 0x1400095E0 and 0x140009C30 (single state, normal builders), 0x140036930 and 0x140035D70 (this path).

### For a Metal 4 layer
- These calls say only "stages and kinds of access", which is what a Metal stage barrier is. Translate them directly; there is nothing to track per resource.
- Sub-allocations of the shared buffer have no states of their own here, so a finer rule needs knowledge from the callers.
- The rule of section 21 (stop where access after has 0x200) already covers this path, because OR keeps the bit.

## 27. Is the list of functions to replace complete? [C for what ran]

Question: which game code gives commands to D3D12 without passing a function in `prototypes/first-layer/sga_abi.h`? Checked over all captures of six sets with `reverse-engineering/live-game/callsites.js` (caller of every command) and `reverse-engineering/code-analysis/tailsites.js` (what is called at each such place).

- 156 functions seemed to call Dispatch themselves (54% of dispatches), and one DispatchMesh. **They do not**: in the 152 of them seen in three sets, all 251 return addresses follow a call to dispatch 0x140056A20 or async_dispatch 0x14013E340, and the mesh one a call to draw_mesh 0x14555E640. Those functions end with a jump into D3D12, so the return address is their caller's.
- Really missing were six functions, now in the header: breadcrumb_write 0x144ED4670, async_queue_wait 0x14248FF40, async_barriers_send 0x144DA61B0, async_ray_build 0x140FE4E50, async_ray_copy 0x140BD96A0, async_ray_rehydrate 0x140EA6C60. The header has 43 functions now; 233 addresses check with 0 bad, and all 43 can take a 5-byte jump.
- Ray builds, copies and rehydrates are recorded with a return address outside the image; the barriers around them come from the three async_ray functions, so those are most likely their source [L].
- **Compiler shortcuts**: many callers compare a table entry with the expected function and, if equal, call or run it directly (`reverse-engineering/code-analysis/slotguards.js` finds the functions that hold such an address; not all of them were read). Replacing the table entry makes that check fail, so the call then goes through the table. A layer that hooks both the tables and the functions gets each call on one of the two ways; it must not handle the same call twice.
- Not covered: code that never ran in these captures (menus, video, other places in the story).

## 28. First function answered by our own code (run standin2, `prototypes/first-layer/shared_barrier.rs`) [C]

The shared-buffer barrier of section 26, both entries (0x140036540 graphics, 0x144E3A600 async), native build, day and night street.

- Shadow mode: our code predicts every byte the original will write (counts, group entry, record, pending pointer, dirty byte), the original runs, the two are compared. **20,000 calls equal, 0 different.**
- Then our code answered alone: **36,235,078 calls**, 0 left to the original. 98% merge into the open record (35.65 M), 0.60 M start one. That is by far the most called sga function seen so far.
- No GPU or program fault in the log; day and night pictures look like those of runs without it.
- Frame time (no control in the same run): day 44.6 to 45.2 ms, night 50.3 to 52.7 ms, the range of nat1.
- This also proves, for the states used, the sync and access columns of section 2 in live use.
- The compared calls all come from the first seconds after loading, so states that first appear later were answered without a comparison.
- The day scene of standin1 (section 23) had another camera (the player is in the picture), so do not compare its day numbers with other runs.

Method for the next functions: predict, compare, take over only after enough exact calls, fall back to forwarding at the first difference.

## 29. The normal barrier builder, complete rules [C]

Graphics 0x144DBF3C0, async 0x144DC0070: the same code with the barrier block at context +0x12780 or +0x12300. Arguments: block, resource, state before, state after, range (3 u16). Our version: `prototypes/first-layer/barrier_builder.rs`.

**Batch** (offsets from the block): groups of 16 bytes at +0xA0 { kind u32 (1 texture, 2 buffer), count u32, first record }, group count +0x1B1A0 (at most 0x100); texture records of 64 bytes from +0x11A0, count +0x1B1A8 (at most 0x400); buffer records of 40 bytes from +0x111A0, count +0x1B1AC (at most 0x400). A record joins the last group if the kind is the same, else it opens a new one. When something is full, the batch is sent first. "Has barriers" = bit 1 of the byte at block -0x1275C (graphics), -0x122DC (async).

**Buffer record**: sync, sync, access, access; the D3D12 object (resource +0x20); offset 0; size -1. Always the whole buffer.

**Texture record**: sync, sync, access, access, layout, layout; object; range; flags.
- Range input: word 0 = first mip (4 bits) and first layer (>> 5); word 1 = mip count (4 bits) and layer count (>> 5); word 2 above 0xEFFF = everything. "Everything" with one record is written as mip 0xFFFFFFFF and zeros; if two records are needed it becomes explicit: layers = resource +0x3C (1 when +0x3E is 3), mips = +0x42.
- Depth formats 0x14 and 0x76 with bit 0x40 at +0x0E: two planes. One record for both if all six values agree, else one per plane.
- Flags = 1 (discard) when the state before is 0x1C, **except** when the state after is 0x1D or 0x1E. That is the difference between 0x1D/0x1E and 0xE/0xF: same access, but the old content is not thrown away by the barrier.

**Hand-over of shared temporary memory**: state before 0x1C, resource flag 4 at +0x10 clear, list at resource +0x30 present, byte context +0x1220C = 1. For each resource in that list (count +0x14, pointers from +0x18), per subresource:
- used in this recording already (stamp equals context +0x12194): moved to 0x1C now, through the normal request 0x144DBD6C0 with 0x11C;
- else: a first-use note with 0x11C (0x144DBD700), and its stored state becomes 0x1000001C with this stamp.
Then the resource's own barrier follows. For Metal: this is the one place where two resources share memory, so the wait has to cover all earlier users of that memory, not only the named resource.

### Live result (run standin3, native, day and night street) [C]
- Builder calls: 312,727 compared equal, **0 different**, 18,589,909 answered by our code alone, 2,710,069 left to the original, 3,643,886 with state before = after (nothing to do).
- So of the calls that need a barrier, 87.5% were compared or answered by our code and 12.5% were left. By our code's rules a call is left for the hand-over from 0x1C, a full batch or an unknown state; which of these it was is not counted separately [L: hand-over].
- Each (record shape, state before, state after) was compared 200 times before our code answered it. Combinations marked "?" in run/data/standin3.counts were seen fewer than 200 times and always went through the original.
- Shared-buffer barrier in the same run: 34,972,762 answered, 0 different.
- No GPU or program fault in the log; no visible fault in the two pictures (one still each, so flicker is not tested).
- Frame ms: day 45.1 / 44.3, as in standin2. Night 53.4 / 56.4 with submit 23.7 / 26.1 ms, against 50.3 / 52.7 and 17.5 to 19.1 in standin2. **Night was slower and the reason is not known** [?]: run-to-run change (traffic, heat) or a cost of our hooks. Needs an A/B in one run before any claim about speed. Done in section 30: not our hooks.

## 30. Memory hand-over in our own code, and what the stand-in costs (run standin4) [C]

**Hand-over (state before 0x1C with an overlap list).** We list the state requests the original should make (function, resource, range, state, in order), let it run, and compare with what it asked for, plus the barrier record at the end. 26,934 hand-overs equal, **0 different**; then 1,296,265 done by our code. The game's own note and request functions still do each single step. This confirms the hand-over rules in section 29. Correction for the async builder: it does not look at stamps itself, it calls 0x145464120 once per resource.
- Builder in the same run: 161,595 equal, 0 different, 9,090,057 answered. Left to the original: 7,407 (batch full, unknown state, or during a switch), so the 12.5% of section 29 was nearly all hand-over.

**Cost.** Every 20 s all hooks were taken out of the running game and put back (`SGA_STANDIN_AB=4`), about 160 s per scene:
| | our hooks | the game's own code |
|---|---|---|
| day, frame ms | 45.6 ±0.9 | 45.0 ±2.0 |
| night, frame ms | 54.0 ±1.8 | 54.7 ±1.9 |
| night, submit ms | 22.7 ±2.7 | 24.8 ±2.1 |

No difference that this test can see (about ±2 ms). The slower night of standin3 is also there with the game's own code, so the hooks did not cause it; the reason for the change from standin2 is still unknown [?]. No GPU or program fault in the log, pictures without visible fault.

## 31. Sending the barriers: the one exit [C for the code]

Graphics 0x1400320E0, async 0x144DA61B0, argument: the barrier block. Steps: if there is no list at block +0x48, open one (0x140188430 or 0x142474A90, argument the block); list method +0x490 (Barrier) with the group count (+0x1B1A0) and the groups (+0xA0); then clear 24 bytes: +0x1B1A0 (groups), +0x1B1A4, +0x1B1A8 (textures), +0x1B1AC (buffers), +0x1B1B0 (open shared-buffer record).
The "has barriers" bit is not cleared here, so that is the caller's job [L].
Our version: `prototypes/first-layer/barrier_send.rs`. With it a barrier is built, joined and sent by our code; a Metal 4 layer replaces only the middle call with one stage barrier made from the same records.

### Live result of the sending (run standin5) [C]
3,524,441 sends by our code, 442,512 of them opened a list first; per send 1.6 groups, 2.4 texture and 2.3 buffer records. The group counts matched the record counts in every send. Same run: builder 157,195 equal, hand-over 26,455 equal, 0 different. Frame ms with our hooks / with the game's own code: day 46.0 ±2.4 / 44.2 ±1.8, night 56.0 ±1.5 / 57.8 ±2.4: no difference shown. No error in the log, pictures without visible fault.

**Hook rule learned:** 0x144DBD6C0 returns a yes or no that callers use (section 32). Our listening hook did not declare a return value in standin4 and standin5. The built code left the register alone outside comparisons, and list resets per resolver call were the same as before (1.30 against 1.31 to 1.32), so those runs stand, but by luck. Fixed: hooks always pass the answer back.

## 32. Joining first-use notes, complete rules [C for the code]

Resolver 0x1402A42D0 calls 0x142474F80(note chain) for each finished list in submission order (skipped when byte 0x1475E6EE8 was not 0 on entry).
- **Chain 0:** if a fix-up list is open (byte 0x1475DEFF0 = 1), close it. Otherwise nothing.
- **Else:** make the fix-up context (pointer at 0x1475DEFE8) this thread's current context (thread block +0x12A8), replay each note, close the fix-up list (0x144E9E100, does nothing if none is open), put the old current context back.
- **Note:** +0 next, +8 resource, from +0x10 ten bits per part: state (9 bits, with the queue flags) and one flag. State 0 = this part was not used. Resources with one part ask with the range "everything", others per mip and layer.
- **Replay 0x144E3B090:** calls the normal state request 0x144DBD6C0(context, flag, resource, range, state, only ask). If no fix-up list is open it first asks with "only ask" = 1; only on yes does it open one (0x140036BC0) and request for real. So a list that needs nothing gets no fix-up list.
- State tracking of this context holds the state after everything submitted so far, which is why the order matters and why this runs on one thread.

**For Metal 4:** the real requests of one chain are exactly the barrier that has to stand before that list's first encoder. Our code has them as one list of (resource, range, before, after).
Our version: `prototypes/first-layer/first_use.rs`. Test: the requests the original makes must equal the ones we read from the notes.

**Thread block of the title:** the exe reads its thread data as `gs:[0x58]`, first entry. WinMac maps the exe as a DLL, so its loader rewrites each such load into a call that adds the right index. Code of ours that needs the title's thread data must use that index (`first_use.rs` reads it from the rewritten call); plain `gs:[0x58]`, first entry, is somebody else's data. Run standin6 was stopped at the hash check because of this rewrite, before anything was hooked.

### Live result of the joining (run standin7): correct so far, but the run crashed, and why [C]
- Note joining: 10,484 chains equal, 0 different, 345,504 done by our code; 9.0 million parts asked, 3.0 million (33%) needed a barrier, 249,542 fix-up lists (72% of the chains).
- **The game crashed near the end of the night scene. Cause: our on/off test, not the barrier code.** Taking the hooks out rewrote the first 8 bytes of functions that other threads were running. A thread read our jump byte with the original operand bytes behind it. Proof: 0x6F2E45E3667C, where all three crashed threads jumped to, is exactly image base 0x6F2E048A0000 + 0x32520 (draw flush) + 5 + 0x41564157 (the original bytes 1 to 4), and the log shows that base; the crash falls on the switch.
- standin4 and standin5 used the same switching and got through by luck. Their comparisons stand; the switching method does not.
- **Rule: change code once at the start, never while the game runs.** The switch now changes pointers in a data page. From standin8 on, side B still passes our counting stubs, so it measures our answers against the game's, not the stubs. The cost of the stubs themselves is covered by standin4 and standin5 (no difference shown).
- The numbers of standin7 (night, few windows) are not used.

### Clean run of the joining, and its cost (run standin8, switch by pointers) [C]
- 11,380 chains equal, 0 different, 401,937 done by us. Also 0 different: builder (154,228 compared), hand-over (25,938). 20 switches, no crash, no error in the log, pictures without visible fault.
- Frame ms ours / the game's code: day 46.1 ±1.3 / 46.4 ±2.4, night 58.8 ±1.3 / 60.1 ±1.9: no difference shown.
- Per frame, with our code, medians of 10 windows each:

| | fps | chains | parts asked | barriers | fix-up lists | CPU ms |
|---|---|---|---|---|---|---|
| day | 22 | 117 | 2,885 | 1,029 | 84 | 3.7 |
| night | 17 | 131 | 3,906 | 1,099 | 95 | 5.2 |

- CPU ms = time inside the joining, one thread, including open, record and close of the fix-up lists. **Not a saving yet:** whether that thread holds the frame up is not known, and WinMac's later work for those lists is not in it.

### Night depends on how rested the Mac is [L, being tested]
Night runs of today differ by up to 9 ms with GPU time the same (48 to 50 ms): 50.3 ms after a pause (standin2), rising over back-to-back runs to 53, 54, 56, 59 ms, while submit time goes from 17.5 to 27 ms and GPU idle from 8 to 22%. Side B (the game's code) rises the same way. Likely a warm CPU running slower; macOS reported no thermal warning. **So only compare sides within one run, never night numbers of different runs.** It also means that at night on a warm Mac the CPU side costs up to about 10 ms a frame, which is where a direct layer could help.

### Rested Mac test and what the joining is made of (run standin9, after 10 minutes of rest) [C]
| | standin8, back to back | standin9, rested |
|---|---|---|
| day, ours / game's code | 46.1 / 46.4 ms | 45.3 / 43.7 ms |
| night, ours / game's code | 58.8 / 60.1 ms | **46.6 / 48.8 ms** |
| night, GPU ms | 48.5 / 50.0 | 46.5 / 48.7 |
| night, GPU idle | 22% | 5 to 6% |
| night, submit ms | 27 to 29 | 11 to 12 |

- Predicted before the run, same build except timers: a warm Mac costs about 11 ms a frame at night, all on the CPU side. In standin9 submit time starts to rise again in the last third of the night (9 to 15 ms). One test; the exact mechanism (lower clocks, or threads moved to slower cores) is not measured [?].
- Submit time grows about 2.5 times, yet prio1 (section 22) halved submit time on a warm Mac without a faster frame. So another thread sets the pace there [L].
- Joining on the rested Mac: day 3.0 ms (open 0.28, close 0.91), night 3.8 ms (open 0.33, close 1.10). So the fix-up lists themselves are 1.2 to 1.4 ms on one thread, plus WinMac's later work; the other two thirds is asking about 2,800 to 3,950 parts. That is the ceiling for "no fix-up lists", and it only helps if this thread holds the frame up.
- 0 different in 12,139 chains, 169,263 builder calls and 27,992 hand-overs; no crash, 19 switches, no error in the log. Tool: `reverse-engineering/live-game/joincost.js`.

## 33. What limits a warm Mac at night: the whole CPU, not one thread (runs warm1, rest1, no stand-in)

| night | frame ms (A / B, A/A test) | GPU ms | GPU idle | submit ms |
|---|---|---|---|---|
| warm1, right after another run | 55.8 / 55.8 | 49.4 / 49.4 | 16 to 17% | 25 to 26 |
| rest1, after 10 min of rest | 50.2 / 51.6 | 48.6 / 50.0 | 7 to 8% | 13 |

- Second time that rest helps (first: standin9). The gain differs: 5 ms here, 11 ms there [C].
- **CPU load of the whole Mac** from WinMac's overlay in the night picture, one reading per run: 90 to 95% in nine runs (prio1, inplace1, standin1, 3, 4, 5, 7, 8, warm1), **73, 74 and 69%** in standin2, standin9 and rest1. Those three are also the fastest nights. standin2's pause before the run was not planned or timed [C for the readings].
- **No single thread is full.** Valid reading 115 s into the night: the busiest thread uses 62% (warm) and 71% (rested) of a core; the 22 busiest together 9.0 and 8.2 cores of 12 (2 super, 4 performance, 6 efficiency) [C].
- So [L]: warm, the same work takes more core time, all cores fill up, and threads wait for a core. This also explains why speeding up only the encoding thread (section 22) did not shorten the frame. Clock speeds were not measured [?].
- **Consequence for a direct layer:** at night on a warm Mac the lever is total CPU work, on any thread. By the profile of section 13 the translation layer is the largest part: about 137 ms of thread time a frame without the GPU wait, against 71 for the game itself (day, and that profiler slows things, so shares only). By day the GPU is nearly always busy and CPU savings give nothing.
- Bad readings: the 60 s samples of both runs are not used. The tool paired threads by position and showed 864% of a core for one thread. `reverse-engineering/live-game/cputhreads.js` now refuses such a reading. **Older numbers from it (section 14 onwards, "Real CPU of that thread") were taken before this check [?].**

## 34. The state request, rules [C, our version live: end of this section and section 36]

0x144DBD6C0(context, force, resource, range, state with queue flags, only ask) copies the range and calls 0x144DBDA30. Returns 1 if any part needed a barrier.
1. The wanted state goes through 0x144DBE1A0(context type +0x12295, state). New stored word = table 0x1461E0760[low 6 bits], plus the queue bits of section 1: flag 0x40 alone nothing, 0x40 with 0x100 bit 29, 0x100 alone bit 28, neither of them a third path (0x144DBE118; section 1 gives bits 28 and 29 for flag 0x80).
2. The range is written out (0x144DBE170); a mask of planes is made from its two plane bits.
3. **Whole resource** (third range word 0xF000 or more): if all parts have the same stored word, one decision and one barrier for all; then the new word is stored in every part. If the parts differ, it goes on per part.
4. **Per part** (mip, layer): own decision, own barrier (range: that mip and layer, 0x21), new word stored for that part.
5. Decision: `force`, or 0x144DBE690(context type, plane mask, stored word, wanted state) from section 12. With "only ask" nothing is recorded or stored, only the answer returned.
6. Which builder: the function at +0x10 of the context's own function table. 0x145EB2130 = graphics (block +0x12780, builder through 0x144DBE2C0); 0x145EB2170 = async (block +0x12300, through 0x144DBE480); anything else is called directly.
7. Only the state half of the 8-byte entry is written, not the stamp: the caller has already made sure the part is known in this recording.
8. Context type 2 also calls 0x144DBE2F0(context, resource, range, wanted) after each barrier: the last-state note, section 36.

For our version: predict decision and stored words, compare after the original has run, as before. The combined read states of 0x144DBE690 (built at first use) can stay a call to the game's function at first.

### Live result of the state request (run standin10, `prototypes/first-layer/state_request.rs`) [C]
- 668,650 requests equal, **0 different** (answer, barriers asked for, all stored states of the resource); 41,728,015 answered by our code, giving 10.9 million barriers. 203,014 left to the original, which fits the 50 ms pauses around each switch [L].
- 21 kinds of calls seen (shape, needed or not, only asked, forced, context type), every one compared at least 300 times. Context types seen: 1 and 2, never 0 in this run. So "states 3 and 4 become 2 on type 0" is read in code but not exercised.
- Per part and whole resource both occur, on both types. The decision itself (0x144DBE690) and the extra call for type 2 (0x144DBE2F0) are still the game's functions.
- Frame ms ours / the game's code: day 45.7 ±0.6 / 45.0 ±1.6, night 53.5 ±2.2 / 55.8 ±3.1: no difference shown. Joining took 4.2 ms by day and 6.4 at night, more than in standin9 (3.0 and 3.8). Part is a warmer Mac at night, but our request also makes small lists on the heap for each call: a real layer should not.
- No crash in 20 switches, no error in the log.

## 35. The first-use note writer 0x144DBD700(context, flag, resource, range, state) [C for the code]
1. Record of the resource (section 1). Note pointer at record +0x00 + 8 * context index; valid if not 0 and the stamp at +0x50 + 4 * slot equals the recording stamp.
2. **No valid note:** size = 16 + (10 * parts + 7) / 8 bytes. Place in the context's upload block: base +0x121B0 (u64), used +0x121C0 (u32), rounded up to 8; size +0x121B8 (u32), limit +0x121D0 (u32). The block is a ring: with end = place + size + 4 spare bytes, it fits if end is below the limit, or if used is already at or past the limit and end is within the block. Otherwise 0x14000A370 wraps or waits [L]. Header { next = 0, resource }, bits zeroed. Pointer stored in the record; if the stamp was old, the pointer at +0x28 + 8 * index is cleared and the stamp set. Linked at the tail: *(context +0x12760) = note, then the tail = note.
3. **Always:** for every part of the range (mips and layers; one part only for resources with one part) write 10 bits at bit 128 + 10 * part: state | flag << 9.
Our version: `prototypes/first-layer/note_writer.rs`; the original keeps the case "block full".

### Live result of the note writer (run standin12, after the ring fix) [C]
115,755 calls equal (109,146 new notes, 6,609 added parts), **0 different**; 6,662,551 done by our code, 37,205 (0.5%) left (block full, or a switch). Request 622,969, builder 150,740, hand-over 25,261, joining 11,248 equal, 0 different, no crash, no log error, pictures without visible fault. Frame ms ours / the game's: day 51.0 ±4.0 / 51.7 ±3.0, night 57.4 ±1.9 / 59.6 ±1.8 (warm Mac): no difference shown.

## 36. The decision, and the last-state note [C for the code]

**Decision 0x144DBE690(context type, planes, stored word, wanted + queue flags)**, a pure function:
1. Needed if the owner does not fit: wanted 0x40 and stored bit 28 set; wanted 0x100 and owner bits 0 or 3; wanted 0x80 and owner bits not 3.
2. Else not needed if the stored state already holds the wanted one:

| wanted | stored states that are enough |
|---|---|
| 3 (read in shader) | 1, 0xA, 0xB; types 1 and 2 also 0x13, 0x14 for the depth plane only, 0x15 for the stencil plane only; other types also 2 |
| 4 (read in shader) | as 3, and 2 for every type |
| 0xC (index) | 8, 0xA |
| 0xD (vertex) | 9, 0xB |
| 0x1F | 0x1F, 5 |
| any other | exactly the same state |

So asking with 3 or 4 instead of 1 or 2 means "readable is enough, do not narrow it". The 11 "combined read states made at first use" of section 12 are plain constants: 1, 2, 8, 9, 0xA, 0xB, 0x13, 0x14, 0x15, 0x1F, 5.
Ours: `needed` in `prototypes/first-layer/state_request.rs`, checked inside the running game against its function for all 470,400 inputs (4 types, 3 plane masks, 35 states with 4 owners, 35 states with 8 flag sets): **0 wrong** (run standin13). [C]

**Last-state note, context type 2 only:** 0x144DBE2F0 gets or makes a second note (0x144DBE4B0: pointer at record +0x28 + 8 * context index, chain tail at context +0x12768, same upload block and size rule as section 35) and writes the state just set for each part, 9 bits at bit 128 + 9 * part (0x144DBE440). It does nothing for type 1, or for a type 0 or 2 context while the byte at context +0x0D is not 0 [L: that test is "type 1 or +0x0D set: skip"].
So a list of type 2 carries two chains: what it needs at its start (+0x50 of the list record) and what it leaves behind (+0x58). The first is joined by section 32; the second is how lists recorded in parallel tell later ones the state.

### The whole tracking loop, closed [C for the code]
For each finished list, in submission order (resolver 0x1402A42D0):
1. 0x142474F80(chain +0x50): what the list needs at its start is requested in the fix-up context; barriers that come out go into a small list before it (section 32).
2. The list goes into the queue ring.
3. 0x144DA9930(chain +0x58): the list's last states are written into the fix-up context's stored states, part by part, no barrier (0x144DA9C70(slot, stamp, resource, range, state); state 0 = part not touched, skipped).
So the fix-up context always holds the true state after everything submitted. Before that, 0x141533190 makes the stamps of all noted resources invalid (stamp = NOT of the recording's), so the record slot can be used again.
A Metal layer needs these three steps in this order and nothing else for state between lists.

### Live result with our own decision (run standin13) [C]
Requests 635,166 equal, 0 different, 39,618,515 answered (the decision included, 470,400 inputs tried, 0 wrong); notes 117,347 equal, 6,762,802 answered; builder 148,777, hand-over 25,356, joining 11,147 equal; 0 different anywhere, no crash, no log error. Frame ms ours / the game's: day 46.5 ±1.7 / 48.0 ±3.7, night 64.4 ±2.0 / 63.9 ±2.5 (warm Mac): no difference shown.
Still the game's own: opening and closing lists, a new upload block, the last-state note writer (rules known), the async request 0x145464120.

## 37. Waiting clears: the first render pass change, built and measured (run clears1, native, A = off, B = on, 20 s sides, no stand-in) [C]
**Rule from the tracking:** a cleared target cannot be read before its own state leaves target use, or before other memory in the same place starts a new life (aliasing). Today's layer ran every waiting clear as a pass of its own at any dispatch and any other pass. With `WINMAC_METAL_CLEARS_WAIT=1` only released clears run there; the others wait and become the load action of the pass that draws. Off by default, in winmac-recorder only.

| per frame | day off | day on | night off | night on |
|---|---|---|---|---|
| merged into a pass | 11.2 | 16.5 | 14.3 | 20.5 |
| alone, at a dispatch | 17.2 | 5.7 | 18.9 | 6.0 |
| alone, at another pass | 5.0 | 4.0 | 5.0 | 4.0 |
| alone, at the list's end | 3.2 | 10.6 | 3.0 | 11.0 |
| **alone, all** | **25.4** | **20.3** | **26.9** | **21.0** |
| GPU ms | 44.9 ±1.3 | 45.1 ±1.3 | 50.5 ±1.6 | 52.6 ±2.5 |
| frame ms | 44.7 ±1.2 | 44.9 ±1.2 | 60.0 ±4.1 | 64.0 ±4.3 |

- **No gain.** By day a saving of a millisecond or more would have shown; there is none. At night the "on" side was slower by less than the spread, on a warm Mac: neither a loss nor a gain is shown.
- This settles the "about 20 passes from the translation itself" of section 9: they are clears run alone (25 a frame by day), and 5 fewer of them cost or save nothing that can be measured.
- Over half of the clears left alone sit at the end of a list: the list ends while the clear still waits, and only a layer that sees list order (ours, or a pass suspended and resumed, section 16) could merge those with draws in a later list [L].
- Day picture without visible fault, no log errors.
- Read with `reverse-engineering/live-game/clearsab.js <tag>`.

## 38. Descriptor tables and the compute flush in our own code

**Filler** (graphics queue 0x144D9EFC0, async 0x144EEC8D0; same context offsets, `prototypes/first-layer/table_filler.rs`). For each entry of the layout (section 3): object = shadow array [index]; if the element count beside it is not 0, set the count to 0 and let a maker turn the raw memory into an object (read view 0x144D9F1F0 / 0x144EECB20, constant buffer 0x144D9F500 / 0x144EECB30), stored back in the shadow array; then copy 32 bytes from the object's descriptor (or the empty one) to table + 32 * place. [C]

Live (run standin14): 732,576 tables compared entry by entry, **0 different**; 43,632,256 written by our code; 219,212 left at switches. No crash, no log error. **Not valid from that run: its frame times and pictures for our side.** WinMac learns of table writes only from the six store instructions in these two functions, which its loader patches (WINMAC_HEAP_REPORTS); our filler wrote elsewhere, so the layer was told of about 1,400 table slots a frame instead of 87,000 and may have drawn from old copies. The pictures of that run were taken on the game's side or right at a switch, so they do not tell. The byte comparison is not touched by this. Fixed: `mark` in table_filler.rs sets the layer's marks after each write. Check with `reverse-engineering/live-game/toldab.js`; the layer's own "told by nothing" count stayed 0 in the bad run and does not detect this.

**How much there is** (`reverse-engineering/live-game/tablerate.js`) [C]:
| per frame | day | night |
|---|---|---|
| tables, graphics queue / async | 13,792 / 310 | 11,882 / 505 |
| entries: read / write / constant / empty | 59,997 / 3,103 / 18,629 / 6,052 | 53,245 / 3,464 / 17,737 / 5,735 |
| views made on first use | 6,416 | 5,282 |

About 88,000 entries of 32 bytes, 2.8 MB a frame, by day. On D3D12 the layer sees only memory that changed; here each table is known when it is written, with its layout and its real resources.

**Compute flush** (0x14248C2A0, async 0x14248C6B0; `prototypes/first-layer/compute_flush.rs`), context c, program p = c+0x10 [C]:
1. Dispatch first moves the binds' dirty word c+0x20 (masked) into c+0x12528 and clears it; the async queue uses c+0x20 itself.
2. Pipeline p+0x120 if it differs from the last (c+0x32148, async +0x31CC8). Graphics only: not when p+0x50 bits 56-57 are 2; and the graphics state becomes all dirty (c+0x12520 = 0x3FFFFFDFFFF, c+0x123B0 = 0).
3. Root signature p+0x118 if it differs (c+0x32150, async +0x31CD0); sets dirty bits 36 to 38.
4. Waiting barriers are sent.
5. Banks 0 to 3 with a parameter (p+0x108+bank, 0xFF none): dirty (0x1011 << bank) or no table yet: the prepared table (c+0x32160 + 8 * bank, async +0x31CE0) or a new one (allocate, fill). Else, only if dirty bit 17 is set, the same table is set again. Kept at c+0x479E0 + 8 * bank, async +0x31D00.
6. Bits 36, 37, 38 as in section 3; constants from c+0x475A0, async +0x47120. Then dirty = 0.

### Live result, both together (run standin16, writes reported to the layer) [C]
| | equal | different | done by our code | left |
|---|---|---|---|---|
| tables, graphics / async | 704,509 / 40,503 | 0 / 0 | 43,124,735 / 1,290,937 | 224,329 / 6,937 |
| compute flushes, graphics / async | 79,520 / 62,094 | 0 / 0 | 4,696,314 / 3,595,368 | 23,422 / 20,455 |

- A flush comparison covers every list call (method, parameter, value, order), root constants word by word, and the context afterwards. For a new table only "the address stored is the address set" is compared; its content is covered by the filler.
- **Not exercised: root buffers.** No compute program in these scenes used them (0 calls), so step 6 for bits 36 and 37 is read from code only.
- Table slots the layer was told of, ours / the game's: day 89,645 / 89,301, night 78,953 / 84,150.
- One day picture taken on each side: no visible fault, only the traffic differs. No crash, no log error.
- Frame ms ours / the game's: day 46.1 ±0.8 / 44.8 ±1.6, night 58.2 ±2.9 / 61.9 ±4.5: no difference shown.

## 39. What WinMac changes in the title's code (run patch1, memory against the file, whole code section) [C]
- 54,603 places: 53,241 are the thread-storage rewrite (`gs:[0x58]`), 1,362 are others. The ones looked at are masked AVX loads and stores, AMD-only instructions, and jumps at the start of whole functions.
- Inside the functions this project replaces or calls (hooks of `prototypes/first-layer/sga_abi.rs`, the decision, the last-state note, the allocators, the openers; checked up to the first padding after each function, so not in functions they call): the six descriptor stores in the two table fillers (section 38), and thread storage in join_notes (handled), async_ray_copy and the decision 0x144DBE690 (our version uses no thread storage). **Nothing else**: the barrier results of sections 28 to 36 do not have the flaw of standin14.
- draw_flush 0x140032520 and draw_flush_arguments 0x140032130 have none.
- **Rule: before replacing a title function, run `node work/patched.js run/data/<tag>.counts.patched <address...>`.** The stand-in writes the list at every start.

## 40. The draw flush (full 0x140032520(context, dirty), arguments only 0x140032130(context, dirty)) [C for the code; live result below]
Called just before a draw; dirty mask in the 2nd argument, "last set" copies in the context. Own version: `prototypes/first-layer/draw_flush.rs`. Order of list calls:

| step | when | call | from / last |
|---|---|---|---|
| topology | changed | 0xA0 (6 and 0x13 become 4) | +0x1237D / +0x123FD |
| shading rate | low 24 bits changed | 0x3F0(rate, 2 combiners) | +0x12380 / +0x12400 |
| pipeline | ready one +0x12330 changed; or none ready and mask & 0x80FD0000 | 0xC8, then root signature 0x110 | +0x123B0, pso +0x32148 |
| depth order | shader byte +0x55 bit 6 changed, only with a new pipeline | 0x258 | +0x47A88 |
| index buffer | bit 24 | 0x178 (address, size, format 0x2A for 4-byte indices else 0x39; null allowed) | +0x12638 |
| vertex buffers | bit 29 | 0x180 from slot 0, empty slots left out | +0x12420, offset and stride +0x12538, count +0x12530 |
| stencil reference | bit 25 | 0xC0 | +0x12368 / +0x123E8 |
| sample mask | bit 21, changed | 0x470 | +0x12360 / +0x123E0 |
| blend factor | bit 26 | 0xB8 | +0x12310 / +0x12390 |
| target states | mask & 0x500000 | state request or first-use note per target | views +0x12640, count +0x1268C, depth +0x12680 |
| barriers | after the states | 0x490 | block +0x12780 |
| targets | bit 22 | 0x190 | same views, handle at view +0x20 |
| depth bounds | mask & 0x40500000; bit 22 or changed | 0x230; 0 to 1 unless depth state +0x44 is set | +0x12370 / +0x123F0 |
| scissor | mask & 0x18000000 | 0xB0: scissor cut to the viewport | +0x12350 / +0x123D0 |
| viewport | bit 27 | 0xA8 | +0x12338 / +0x123B8 |
| barriers | always | 0x490 if any wait | |
| arguments | mask & 0x700000F0FF | the light flush | |

- Pipeline key (when none is ready): program, +0x12320, +0x12378, +0x1236E, +0x1236C, +0x1237A & 0x7F, topology class, 9 target format bytes +0x12410; looked up by 0x140B5A5D0. A new pipeline marks the arguments dirty again.
- A target's state: colour 0xE. Depth by the view's read-only planes (flags +0x12: 0x20 depth, 0x40 stencil) and context byte +0x12688: neither 0xF, both 0x10, depth 0x11, stencil 0x12; with the byte set 0x13 if stencil is read-only, else 0x14.
- **Light flush:** program +0x12328; banks 0 to 3 (parameter p+0x50, layout p+0x30, prepared table +0x32160, kept table +0x32180): dirty (0x1011 << bank) or no kept table: prepared or newly filled table, method 0x120; else set again only if bit 16. Bit 36 root buffers to read (p+0x58 first, p+0x59 count, +0xDA40, method 0x160); bit 37 to write (p+0x5A, p+0x5B, +0xDA80, 0x170); bit 38 constants (p+0x56, p+0x57, +0x47A48, 0x140).
- **What this gives a Metal layer:** a render pass can only start at the targets step, and its states are asked for just before it; everything above that step is encoder state.

### Live result (run standin18, native, whole path in our own code) [C]
| | equal | different | done by our code | left |
|---|---|---|---|---|
| full draw flush | 282,075 | 0 | 16,516,635 | 87,179 |
| arguments, called on their own | 101,779 | 0 | 5,146,110 | 110,735 |
| target clear (section 41) | 3,318 | 0 | 89,134 | 599 |
| last-state note (section 36) | 122,906 | 0 | 7,491,064 | 38,291 |

Frame ms ours / the game's: day 46.0 ±1.5 / 46.9 ±2.1, night 63.9 ±1.9 / 62.2 ±1.7: no difference shown. No crash, no log error, 0 empty barrier sends. A picture taken for certain on our side came with run standin19 (section 44). No draw asked for shading coarser than 1x1 and none for depth bounds other than 0 to 1, in these two scenes.

**What an empty barrier costs, by accident (run standin17):** our first version called the barrier method at every draw even with nothing waiting. All 101,598 comparisons were equal, because they check the original's calls, and yet frames took **168 ms instead of 44** by day and 158 instead of 49 at night. The title guards it (0x144E34010 sends only if groups wait). Two lessons: a layer must never let an empty barrier reach Metal, since each one very likely ends the encoder [L]; and equal calls prove the rules, not our sending of them, so always read the frame times of both sides too.

## 41. Clearing targets (0x1450A5EB0(context, colour mask, clear depth, clear stencil)) [C for the code, no own version yet]
1. Each bound colour target in the mask (views +0x12640): its parts go to state **0x1D** (clear), by request 0x144DBD6C0 where the recording knows the part, else first-use note 0x144DBD700 (state asked 0x11D, word stored 0x1000001D). Same known/new/mixed rule as section 40.
2. Depth (view +0x12680), if asked: state **0x1E**, by the general request 0x144DBCE00(context, flag, resource, range, state 0x11E), which holds the same known/new/mixed rule inside. Stencil counts only for formats 0x14 and 0x76 (resource +0x3F).
3. If there is nothing to clear, stop. Else open the list if needed and send the waiting barriers.
4. Three or more clears (colours + 1 for depth/stencil): list method 0x328(2, 1) before and 0x328(2, 0) after them, a driver hint.
5. Colours: 0x1A0(list, view+0x20, clear colour, 0 rectangles, null). Depth: 0x198(list, handle, flags = depth + 2 * stencil, depth value, stencil value, 0, null). **The clear values belong to the resource, not to the call:** tracking record + 0x84 + 96 * parts (record = pool 0x14A943AC0 [resource +0x12, 1-based], parts u16 +0x80): 4 floats for colour, depth float then stencil byte at +4 for depth.
6. No request back: the target states are then written straight to the parts as 0x10E (colour) / 0x10F (depth) by 0x144DA9B00(slot, stamp, resource, range, state), and noted as last states by 0x144DBE2F0. So the title assumes the clear leaves the target ready to draw.

**For a Metal layer:** a clear always covers the whole view with a value known when the resource is made, never a rectangle, and is followed by target use. It can therefore be kept as "load action = clear" on the view until the next targets step, with no barrier of its own. Measured gain on this Mac so far: none (section 37).

## 42. Raw data bound directly (the view makers behind the table filler) [C for the code]
A bind may hold plain bytes instead of an object. The set call copies them at once and makes a small view inside the context, one per bind slot; about 6,400 a frame by day (section 38, "views made on first use").
- **As a buffer to read** (0x144D9F1F0(context, slot, bytes, size)): take `size` bytes, 16-aligned, from the context's upload ring (0x144D9F3E0), copy, then CreateShaderResourceView (device +0x230 in this SDK's numbering, no resource, address given directly): **raw buffer**, R32 typeless, element count = size / 4. The small object lies at context + 0x12780 + 0x1FA20 + 32 * slot, its descriptor handle at +0x18.
- **As a constant buffer** (0x144D9F500): same upload, size rounded to 16; object of 64 bytes per slot (context + 0x12780 - 0xB340 + 64 * slot): count of 16-byte rows, stride word (low 12 bits = 0x10), address. If device byte +0x18 is 0 the title writes the console's own 16-byte descriptor by hand (address + stride 16 in the first 8 bytes; rows and flags 0x24_03C0_0000_0000 in the second), else it calls CreateConstantBufferView (+0x88). [C: WinMac makes its device with that byte set, so the call is used.]
- Upload blocks are counted: each taken range adds one to the block's use count (0x58 bytes a block, count at +0x20), so a block returns only when its lists are done.

**For Metal:** a view object is not needed at all. Copy to the upload ring and put the plain GPU address in the argument buffer (both shader kinds read by address). That removes a descriptor write and a later 32-byte copy for each of the 6,400.

## 43. The per-pixel mask: how detail levels cross-fade [C for the code and the table]
Method 0x470 (context +0x12360, 64 bits) covers a 2x2 quad: 16 bits per pixel, pixel i at bits 16 i (order 0 = left top, 1 = right top, 2 = left bottom, 3 = right bottom [L]). WinMac receives it and ignores it (`sample_mask_x`, by its own note).
- Made by 0x144E58060(fade 0 to 255, invert): table 0x146500DC0, 4 phases of 32 entries, entry = fade / 8. Fade 0 to 47: nothing drawn; 48 to 103: **25%**; 104 to 151: **50%** (a diagonal); 152 to 207: **75%**; 208 and up: all. Inverted = the exact opposite pixels, so an object fading out and the one fading in fill the quad together with no overlap.
- When bit 0x10 of the upscaling settings (0x144E580F0) is set, the phase (0 to 3) follows a per-frame counter, so over 4 frames the pattern moves and the temporal upscaler smooths it. Else phase 0.
- **How often (run standin18, two downtown scenes):** about 560,000 of 16.5 million draw flushes set a mask that leaves pixels out, 3.4%, all in passes with the main target sets (formats 1C 22 1C 1C 1C 1D and 1C x5 1D): 58% of them the 50% mask, 24% the 25% mask, 18% the 75% mask (40 most frequent settings counted). Draws that follow under the same mask are not in this count.
- Counted by WinMac's own WINMAC_MASK_COUNT in run standin19: by day about **235 of 7,500 draws a frame** are under a mask that leaves pixels out (about 100 each at 25% and 50%, 35 at 75%), in 49 to 52 pipelines; at night about 250 of 6,000.
- 186 places reset it to all ones, 5 set a computed value.
- **What ignoring it means:** both detail levels are drawn in full during a fade: every covered pixel is offered twice, and the nearer surface wins, so the change is a pop or a flicker instead of a fade. A fault in the picture, and some wasted shading.
- **For Metal:** the mask is per pixel, not per sample, so the fixed sample mask of a pipeline does not do it at one sample per pixel. Own layer: a second pipeline variant whose fragment function drops the pixel when bit (x & 1) + 2 * (y & 1) of a 4-bit root constant is 0. Use the variant only for draws with a mask that is not all ones, because a shader that can drop pixels loses early depth writes.

### Built in the recorder, measured (runs qmask1, qmask2; native, no stand-in) [C]
`WINMAC_METAL_QUAD_MASK=1`, off by default: `winmac-gpu/src/quad_mask.rs`, `Options::quad_mask` in the shader translator, second pipelines from `make::masked_metal`. As designed above; each second pipeline is made on its own thread at its first masked draw and the draw stays whole until then.
- qmask1 (on throughout): 119 second pipelines made, none with a pixel shader refused, over 1.0 M draws used them; 2 pipelines without a pixel shader (depth only) keep drawing whole.
- qmask2 (A = off, B = on, 20 s sides): frame ms day 49.8 ±1.8 / 50.5 ±2.2, night 59.7 ±2.0 / 60.6 ±2.2; GPU ms day 47.3 / 46.1, night 50.3 / 51.3. All inside the spread: **no measurable speed change**. 0 errors.
- Masked draws are there with a still camera too, so some objects rest at a partial fade.
- Picture (qmask3, day, still camera, 10 s sides, median of 17 pictures with it off and 18 with it on): no fault seen with it on. The sides differ more than two halves of one side (30% against 5 to 9% of pixels over 16 levels), but over whole areas: clouds, brightness, cars. The pictures are 900x565, too coarse for a 2x2 pattern. **So it is not shown that fades look right** [?]; that needs a GPU capture of one masked draw.
- Not covered: linked or replaced shaders were not checked separately.

## 44. The async queue's state request 0x145464120(context, force, resource, range, state) [C for the code]
Only if tracking is on (+0x1220C). For every part of the range that this recording knows (stamp equal): the normal request (it calls the same core 0x144DBDA30 as 0x144DBD6C0). Parts not known yet are **left alone, and no first-use note is written**. All known: one request with the caller's range; some known: one request per known part; none: nothing.
So async code that uses this call relies on someone else having put the resource in the right state before the job starts. Ours: `prototypes/first-layer/async_request.rs`.

Live (run standin19, native): 2,430 calls equal, **0 different**, 90,070 done by our code. Every call found all its parts known; "none known" and "some known" never came up, so those two are from code only. Same run: draw flush 290,911 equal and 17.1 M done, clear 3,367 and 91,491, last-state note 127,598 and 7.8 M, requests 658,208 and 41.0 M, 0 different anywhere, 0 empty sends, no crash. Frame ms ours / the game's: day 46.1 ±1.6 / 44.5 ±0.9, night 61.9 ±1.7 / 62.9 ±2.8: no difference shown. Day picture taken 9 s after a switch to our side: no visible fault.

### Are our sides equal at night? (runs standin12 to 20, five with ours first, standin20 with the sides swapped in time) [C]
| night | GPU ms ours / the game's | submit ms | frame ms |
|---|---|---|---|
| five runs, average (12, 13, 16, 18, 19) | 49.1 / 51.4 | 25.6 / 29.8 | 61.2 / 62.1 |
| standin20, swapped | 50.3 / 50.1 | 25.4 / 31.1 | 65.3 / 63.0 |

- The lower GPU time was the scene (traffic at the same second after loading), not our code: it is gone when the sides are swapped. **For any comparison inside a run: do one run with SGA_STANDIN_AB_LATE=1.**
- The submit thread really is about 4 to 6 ms a frame shorter with our code [C], cause not known [?], but it does not make frames shorter: the GPU simply idles more (27.6 against 24.0%). The submit thread is not what limits the night.

## 45. A list's life in the recording code [C for the code]
All fields from the barrier block B = context + 0x12780 (async + 0x12300).

**Open** (0x140188430(B), when something needs a list and B+0x48 is 0):
1. Allocator B+0x08; if none: take one from a lock-free pool (head 0x1475DF228: index in the low half, a counter in the high half against reuse mistakes), name it, and hang a small note {next, allocator, its number} on the current upload block (block record +0x48; 0x58 bytes a record). **So an allocator goes back when the upload block it started in is finished by the GPU, not when the list is.**
2. A list from the free pool (0x1475E7360, same kind of lock-free pool) or, if that is empty, from the context's own ring (B+0x20), where it may have to be made or waited for. Then ResetX(allocator, no pipeline) = list method 0x458.
3. List in B+0x48, its pool entry in B+0x50. A list record of 0x78 bytes is made in upload memory (0x144F202C0): +0x08 list, +0x10 pool entry, +0x18 pool, +0x28 done flag; +0x50 and +0x58 take over the heads of the two note chains; +0x70 next record.
4. 0x1400575F0: forget all compute and graphics tables; method 0x3F8 with one global object if context +0x47A28 is set [? its meaning]; then 0x144E4CA80: SetDescriptorHeaps (0x100) with the 2 heaps (views, samplers; not for contexts whose byte B-0x4EB is 3), and **everything "last set" is made the exact opposite of the current value** (0x144E4CB00), dirty words graphics = 0x3FFFFFDFFFF, compute = 0x3720002F0FF. A new list therefore gets the full state at its first draw without a special path.

**Close** (0x140007270(B)): send waiting barriers; list method Close (0x48); on an error the record is marked bad; B+0x48 = 0; all records chained at B+0x68 move into the context's list of finished records; one use of the current upload block is given back.

**Finish** (0x140057300(B, queue packet, fix-up context)): close; if the allocator started in the current upload block it is kept for the next list, else dropped (B+0x08 = 0); stamps of all noted resources made invalid in the fix-up context (0x141533190); joining (0x1402A42D0, section 36); the packet goes to the ring of the queue (0x1450BB280); a new record chain is started.

**For Metal:** one MTL4CommandBuffer per list, one MTL4CommandAllocator per allocator with the same rule (free when the upload block's last user is done, so the upload ring's completion value covers both). "Everything dirty" at opening already matches a new encoder, which starts with no state: the same reset can be used each time the layer has to start a new render encoder.

## 46. Shading rate: a console feature that is off on the Mac [C for the code, L where marked]
Methods 0x3F0 = shading rate (rate, 2 combiners) and **0x3F8 = shading rate image** (the object at context +0x47A28, set again on every new list; section 45). WinMac takes neither into account.
- 0x145787800 makes the feature's resources at start: rate image (format 0x3E = 8-bit unsigned, screen size / tile size, rounded up), several helpers and compute programs. **Only if the device's tile size (byte 0x14A943969) is not 0** and the upscaling mode allows it; the result is the byte 0x148770340.
- 0x142629180 (reached from 0x14047E3B0) computes the image on the GPU from the last frame, once a frame [L].
- 0x140369E10(kind) is called by passes before they draw: table of 21 kinds at 0x148770204, 12 bytes each {on, use the image, rate, combiner 1, combiner 2, ..., u32 option}. Callers use kinds 0xB, 0xC, 0x12, 0x13, 0x14 (0x14: post-processing 0x1417BD7F0 and the temporal resolve 0x142903580). 0x140140590 sets 1x1 again.
- **Seen in game (runs standin17 to 19): every rate sent is 1x1.** So under WinMac all pixels are shaded in full, while a console with this feature on shades flat areas at a lower rate [L: that Series X has it on in this build].
- **For Metal:** there is no rate per tile chosen by content. Metal's rasterization rate map varies only per row and per column of a whole pass. So this cannot be passed through; a layer should report tile size 0, as now, and the work (rate image passes) stays away too. It is one more reason why the Mac does more pixel work than the console for the same frame; pixel work is the smaller part here (compute is about 72% of GPU time).

## 47. Presenting: from the game to the submit thread (0x140CD7320) [C for the code, L where marked]
`present(textures[], kinds[], count, r9, callback value, flag)`. Nothing is presented here: it fills one packet and queues it. PresentX is called later by the submit thread (docs/graphics-interface/map.md section 6).

1. **Wait for the previous present.** Semaphore 0x1475E0E78: free places in the high 32 bits, spin count in the low bits (from bit 7). Spin, then sleep. The packet is one static object, so there is never more than one present waiting in it.
2. **Fill the packet at 0x1475E0DD8** (type 2):

| Offset | What |
|---|---|
| +0x00 | 2 = present |
| +0x08 + 0x18 x plane | D3D12 resource (texture +0x20), kind (from kinds[]), width (texture +0x38), height (texture +0x3A). There is room for two planes |
| +0x38 | plane count |
| +0x3C | u16: 1,000,000 / rate, so frame time in microseconds [L for the unit] |
| +0x3E | byte 0x14A943950 |
| +0x3F | 1 when the frame's mode is 2 |
| +0x40 | second number of the frame's timing record |
| +0x44 | the flag: release the present semaphore afterwards |
| +0x48 | frame token id (0x146CEE308) |

   Rate, second number and mode come from a ring of 16 timing records of 0x90 bytes at 0x1475DE4B0, picked by token id & 15 (+0x18, +0x1C, +0x20). With token id -1 defaults are used.
3. **Queue it** with 0x1401F6330 on the graphics queue (0x148759FF8), together with the queue's fence (0x1475E0EC0) and the present semaphore.

0x1401F6330 is the one way into the submit thread: a ring of 96 entries of 0x48 bytes with its own semaphore of free places (0x1475DF2A0) and a lock (0x1475E0DA8); it copies pointers only, so a packet must stay valid until it is processed.

**For the Metal layer:** present = the frame's texture, a kind, a size and a frame time. One plane goes to the drawable. The order against the lists comes from the same ring, so our present must go through the same queue as our command buffers. Pacing (tokens, rate) is separate from the drawing and can be replaced alone.

## 48. The ring behind tracking notes (0x14000A370(ring, size)) [C for the code]
| Offset | What |
|---|---|
| +0x00 / +0x08 | base, size |
| +0x0C | wrap position |
| +0x10 | used (next free place) |
| +0x20 | 16 bytes changed together: low half the limit (how far may be written), high half the number of waiters |
| +0x30 | semaphore to sleep on |

Places are rounded up to 8. Fits below the limit: take it. Does not fit at the end: go on at the start. No room at all: add itself as a waiter with one 16-byte compare-and-swap, sleep, try again. So recording can **stall on the CPU** when the GPU or submit side is behind. A layer of our own that frees notes when a command buffer completes must wake these waiters too, or recording hangs.

## 49. Copying, read in full (0x1404F4210; adds to section 14) [C for the code]
- **Whole resource** (+0x2B0) is used when **at least one** side's subresource is -1, the two resources differ, the format class (+0x3F) is equal and both are plain. Section 14 said both must be -1; that was wrong.
- **Format classes differ:** one CopyTextureRegionX (+0x2A8) per level, slice and plane, with explicit footprints from 0x14555E9E0.
- **CPU data to texture:** row = row bytes rounded up to 256. Total under the upload page size (0x1475DF1CC): context upload memory. Otherwise a temporary buffer, mapped, filled row by row and handed to the deferred release list after the copy.
- **CPU data to buffer:** the same choice, then CopyBufferRegion (+0x78).
- Size -1 for buffers = the smaller of what is left on both sides.
- About 33 copies a frame (day and night), so this function needs to be right, not fast.

## 50. How often each function runs (standin20, calls per frame, downtown) [C, frame count from the average frame time]
| Function | day | night |
|---|---|---|
| state_request | 8,163 | 8,484 |
| table_fill | 6,982 | 5,933 |
| draw_flush | 5,636 | 4,803 |
| mesh draws, direct + indirect | 6,692 | 5,380 |
| last_state_note / first_use_note | 2,360 / 1,942 | 2,381 / 2,205 |
| barrier_build | 1,580 | 1,548 |
| compute_flush, graphics / async | 1,486 / 1,027 | 1,406 / 1,310 |
| barriers_send, graphics / async | 323 / 56 | 328 / 116 |
| list_reset | 201 | 234 |
| copy | 34 | 33 |
| clear | 25 | 32 |
| buffer_create / texture_create | 8.0 / 1.2 | 8.8 / 1.4 |
| ray build / rehydrate | 2 / 1 | 2 / 1 |

Only the first eight rows matter for CPU time. Night has more queue waits (25 against 11 a frame).

## 51. The five indirect signatures, and type 0x69 answered [C]
Made once in 0x142478440 (device +0x148), one argument each, no root arguments:

| Global | Type | Stride | Used by |
|---|---|---|---|
| 0x1475E75D8 | 0 draw | 16 | 0x14248D000, 0x14248D1B0 |
| 0x1475E75E0 | 1 indexed draw | 20 | 0x14248D350, 0x14248D500 |
| 0x1475E75E8 | **0x69** | 12 | 0x140094360, 0x14248CD20 (async context only) |
| 0x1475E75F0 | 2 dispatch | 12 | 0x14248CA90, 0x14248CBE0 |
| 0x1475E75F8 | 10 mesh dispatch | 12 | 0x144E33E10, 0x14555E800 |

- Type 0x69 is the console's "single" dispatch for the async queue: three group counts, the same data as a normal dispatch. The flag word beside the type is 0. A Metal layer treats it as dispatchThreadgroups(indirect). WinMac does the same.
- Both functions send the pending async barriers, flush the async state, then call ExecuteIndirect (+0x1E8) with one command and **no count buffer**. 0x140094360 takes a buffer object and an offset; 0x14248CD20 takes a CPU address in the upload block and turns it into an offset. **0x14248CD20 does not send the barriers itself.**

## 52. Creating buffers and textures, every branch [C for the code, L where marked]
Second argument of both functions, may be null: {+0x00 initial data, +0x08 its size (buffers), +0x10 given memory **or** given resource, +0x18 memory size (textures), +0x20 u32: not 0 = +0x10 is a ready D3D12 resource (textures)}.

### buffer_create 0x14006DC20
1. Size = count x stride, rounded up to 16 when usage has 0x4, 0x2 or 0x1.
2. Memory: the given address, else the allocator 0x142474690 with alignment 16 (this sets "owns memory", +0x10 bit 2). Initial data is copied **only into memory it allocated itself**; with given memory it is ignored.
3. A D3D12 resource is placed on it (+0x428) only if 0x1455AC2B0 says yes: the buffer has a tracking id, **or** usage is exactly 0x100 or has 0x200 while the memory kind is 1 or 2 (CPU copy). Everything else stays a bare address.
4. +0x18 = CPU address, +0x38 = GPU address: the same, except inside the shifted range 0x149E1DAC0.
5. Usage 0x4: +0x38 becomes a constant buffer descriptor instead (16 bytes written by hand, or CreateConstantBufferView +0x88 when a device byte asks for it).
6. Failure frees the memory if owned and returns false.

### texture_create 0x14193DE10: the first case that fits
| Case | What is made |
|---|---|
| data +0x20 not 0 | nothing: adopts the given resource and calls 0x14048D940 with 0x116 (its starting state [L]) |
| CPU copy: flags exactly 0x100 or with 0x200, memory kind 1 or 2 | a committed **buffer** (+0x3F8), upload or readback heap, linear size of all mips |
| +0x44 bit 0x10 | placed at once in the given memory (+0x428). Also written as a buffer-like size: +0x0C stride 1024, +0x08 = size / 1024 |
| no tracking id, readable, normal memory, and memory or pixels given | **only an address**: +0x18 set, +0x20 = 0. Given pixels without memory: allocate, copy the pixels in. This is the normal case for streamed textures [L] |
| +0x44 bit 0x8 | its own committed allocation (+0x3F8) with the clear value |
| everything else | memory (given; or for depth targets with +0x45 bit 0x4 a special large-page allocation [L]; or the normal allocator), then placed on it (+0x428) with the clear value |

- The clear value comes from the tracking record, as section 7 says: colour targets four floats, depth targets depth + stencil byte.
- When another texture in the share list (+0x30, link kind 2) has a valid part number (+0x11 not 0xFF), the description function is told so: the texture is then described as one of several users of the same memory.

**For the Metal layer:** three kinds are enough. (1) Bare address: no object, make the MTLTexture when a view is first asked for. (2) CPU copy: a shared MTLBuffer. (3) Placed: an MTLTexture in a placement heap at (address - block start). The calls are rare (8 buffers and 1.2 textures a frame in motion), so their speed does not matter, but case 1 means **the view makers, not texture_create, see most textures first**.

## 53. Ray structures: build, copy, rehydrate, read in full [C for the code; names from the import table, `reverse-engineering/code-analysis/imports.js bvh`]
All work goes through one XboxBvhBuilder object (pointer 0x1475DF0A8). Its imported methods are the whole interface: constructor, destructor, BuildRaytracingAccelerationStructureBatched2X, CopyRaytracingAccelerationStructure, GetRaytracingAccelerationStructurePrebuildInfo, RehydrateRaytracingAccelerationStructureBatched2X, Set64BitMortonCodes.

### Build 0x142490110(context + 0x12780, structures[], targets[], modes[], count, scratch start, scratch size, flag)
One record per structure, 0x50 bytes, at most 16 in a batch:

| Record | From |
|---|---|
| +0x00 target address | targets[i] |
| +0x08 inputs (type, flags, count, layout, pointer) | structure +0x28; mode 1 adds flag 0x20 = update in place |
| +0x20 source for an update | the target itself in mode 1, else 0 |
| +0x28 scratch address | scratch start + running sum of structure +0x08 (build) or +0x10 (update), rounded up to 256 |
| +0x30, +0x38 | one "how big would it be compacted" result, only for a full build with input flag 0x2 (allow compaction) |

- **flag = 1**, bottom level [L]: first an "everything written" barrier (UAV, no resource). Batches of 16. When the scratch space is used up: submit the batch, one more such barrier, and start the scratch space again from the beginning. At the end the compacted sizes are written to buffer 0x1475E7628 and copied, 8 bytes each, into each structure's own buffer (+0x20) between two state changes (5 to 0x18 and back).
- **flag = 0**, top level [L]: Set64BitMortonCodes(true), build without updates or sizes and **without a check of the scratch size**, one barrier, Set64BitMortonCodes(false). It also switches between two places in 0x1475A4810 and clears the new one.
- After every batch the list may be split, as after any large command.

### Copy 0x1424908F0(context + 0x12780, sources[], targets[], count)
One call each, always with mode 1 = **compact**. One barrier at the end.

### Rehydrate 0x142490A20(context + 0x12780, structures[], targets[], descriptions[], count)
For structures loaded from disk. Skips an entry when either address is null or when bit 24 of the word at (start + offset) is clear. Offset = (+0x20) - (+0x28) of the header, or 0x38 when that is not positive. Batches of 16, one barrier at the end only when something was sent.

**For the Metal layer:** Metal cannot read these structures, so this part is not a translation. The two choices are what WinMac does today (run the console's builder as compute and keep tracing in the game's own shaders) or Metal's own structures, which would mean replacing the tracing code in the shaders. The first keeps the game's data as it is, including the ones loaded from disk. What the layer has to keep: the scratch reuse barrier, the compacted sizes copied to where the CPU reads them, and compaction as a separate later step.

## 54. The draw and dispatch functions themselves [C for the code]
All start with the context c. "index start" etc. are the values that reach D3D12.

| Function | Arguments | Command |
|---|---|---|
| draw_a 0x1400BFA70 | vertex count, instances, start vertex | +0x60 DrawInstanced(count, instances, start, 0). Topology 6 and 0x13: see below |
| draw_b 0x140274750 | index count, index start, base vertex | +0x68 DrawIndexedInstanced with 1 instance |
| draw_c 0x14248CE00 | index count, instances, index start, base vertex | +0x68 |
| draw_mesh 0x14555E640 | groups | +0x408 DispatchMesh(groups, 1, 1) |
| indirect, "a" versions | buffer object, offset | ExecuteIndirect, 1 command, no count buffer (section 51) |
| indirect, "b" versions | CPU address in the upload block (dispatch_b also adds an offset) | the same, buffer = the upload block |
| dispatch 0x140056A20, async 0x14013E340 | x, y, z | +0x70 Dispatch |
| breadcrumb_write 0x144ED4670 | (block B, value): one caller, a jump | +0x238 writes the 32-bit value to base + 36 x frame number x 2 + 4 x list slot. For crash reports only |

### Steps, the same in every draw
1. Open the list if there is none.
2. Split the new dirty bits (c+0x20) in two and clear them: graphics c+0x12520 |= bits & 0x3FFFFFDFFFF, compute c+0x12528 |= bits & 0x3720002F0FF.
3. If bits 40 or 41 are set and a callback is registered (c+0x122C0, data +0x122C8), call it with splitting held off.
4. Any graphics bit outside 0x700000F0FF: full flush 0x140032520. Only inside: arguments flush 0x140032130. None: no flush.
5. Bits of 0x700000F0FF that were dirty are also marked dirty for compute, because the two sides share the tables. A dispatch does the same the other way round.
6. **c+0x121A4 = 1** ("this list has work"), then send pending barriers.
7. **If no pipeline is set (c+0x32148 = 0) the draw is silently left out.** Dispatches have no such check. A layer that makes pipelines in the background can use this: leave c+0x32148 at 0 until the pipeline is ready.

### Quads and fans
Topologies 0x13 (quad list) and 6 (fan) do not exist in D3D12. draw_a turns them into indexed triangles with ready-made index buffers: 0x1475E77C8 for quads (n x 6 / 4 indices), 0x1475E77D0 for fans ((n - 2) x 3). It swaps the index buffer view at c+0x12638 (dirty bit 24), draws with the start vertex as **base vertex**, and puts the old one back. Metal has neither topology, so this works unchanged.

### The inlined commands: the trap for a new list class
DrawInstanced, DrawIndexedInstanced and Dispatch are **inlined in the game**: if list +0x18 (write pointer) < list +0x28 (end), the game writes console GPU packets there itself (headers 0x4003C300 / 0x4003E600, 0x4004C200 / 0x4004E700, 0x4002C400 / 0x4002E800, flags at list +0x140 to +0x143) and never calls the list. **Our list object must keep +0x18 >= +0x28 at all times**; then every command goes through the method table. WinMac does this and has a test for it (`every_inline_command_falls_back_to_the_table`). Mesh draws and indirect commands are not inlined. WinMac's test also keeps +0x18 >= +0x30, a second limit for other commands [L: not seen used in the functions read here].

## 55. Leaving out the "pixel format view" usage: no gain (runs viewuse, order on, off, off, on; native, no stand-in) [C]
`WINMAC_METAL_VIEW_USAGE=2` makes typed render targets and depth without stencil without that usage, so that the GPU could compress them better.

| GPU ms | on | off |
|---|---|---|
| day | 46.1, 45.1 | 46.5, 46.1 |
| night | 51.4, 49.8 | 51.0, 49.7 |

Difference: day -0.7, night +0.2, with an error of about 1 on every number: nothing measurable. No view was refused and no error logged, so it is harmless, but there is no reason to turn it on.

## 56. Open, close, finish: the exact fields (adds to section 45) [C for the code, L where marked]
B = context + 0x12780 (graphics).

**Free list of a pool** (0x142474BE0(pool, allocator)): pool +0x08 entries of 16 bytes {list, next index}, +0x10 head {index low half, counter high half}, +0x18 number of entries. Head index at or above the number = empty, returns 0. Else take the entry with a 64-bit compare-and-swap (new head = next index, counter + 1), then ResetX(allocator, no pipeline, 0). An entry's address is what goes to B+0x50 and into the record.
**Ring of a context** (0x142474C50(ring, context, allocator)): +0x08 list pointers, +0x10 size, +0x18 entries' maker, +0x20 position. Takes the list at the position, resets it, then position + 1, back to 0 at the size. The step before the reset (0x142474CA0) is a **wait for a free list**: a counter in the high half of ring +0x18, taken down by one with compare-and-swap. None free: if bit 25 (0x2000000) of the split word (+0x12198) is not set, sleep 1 and look again; if it is set and this recording already has records (recording +0x58), finish the context (0x140056F60 with flag 1), so that its own lists are submitted and come back, then spin, then block. Without that a context could wait for itself. The type byte +0x12295 only picks one of two copies of this code (0x142474CF0, 0x142474E20) [L: same steps as far as read].

**Close** (0x140007270(B)):
1. Send waiting barriers (0x144E34010). This is before the test for a list, because sending can open one.
2. No list (B+0x48 = 0): done.
3. The record is found from B+0x58, which points at the *link field* of the last record: record = that - 0x70 (0x1455AC620).
4. Close (0x48). Out of memory (0x8007000E): stop in the debugger. Any other error: reported, then the record type (+0x00) = 1, "callback only", and +0x20 = -1: the list is never submitted, but still goes back to its pool.
5. B+0x48 = 0. The chain waiting at B+0x68 is moved, one by one, behind the finished ones: B+0x60 = B+0x58, *(B+0x58) = record, B+0x58 = record + 0x70. Then B+0x68 = 0 and B+0x70 = address of B+0x68.
6. If B+0x18 is set: one use of that upload block is given back (0x144DA9F50: block number = (address - start) / block size, 0x58-byte block record, its use count +0x20 down by one; at 0 the block goes to the context's chain of blocks to free, +0x12200, counted at +0x12208). B+0x18 = 0.

**Finish** (0x140057300(B, packet, fix-up context)). **This is not the usual end of a recording: only 10 calls in run standin22 against 623,000 closes. The usual way is section 57.**
1. Recording number B-0x5E0 up by one; 0x1400575F0: everything counts as not set.
2. With a list: close it, then round the upload position down to 128 bytes (B+0x90 position, B+0x98 bytes left: both lose the same amount, at most what is left). **So the upload block is filled from its end towards its start**, and two recordings never share a 128-byte line [L for the reason].
3. The allocator (B+0x08) is kept only if there was a list and the block it started in (B+0x10) is still the current one (B+0x88); else B+0x08 = 0.
4. 0x144DAA1C0: if B+0x80 is set, one more record is added with type 1, no list (+0x08 = 0) and no callback object: the submit thread does nothing for it [C: the record maker hangs the waiting note chains B+0x78 and B+0x80 on it, at record +0x60 and +0x68, so notes made without a list are not lost].
5. The recording (R = B-0x590 value): byte R+0x10 = 1; the context's own command stream is ended (0x1455AC2F0: writes the length of the last piece, then a 0 behind it, and returns {piece number, start offset}), stored in R+0x08.
6. Stamps of the noted resources made invalid in the fix-up context (0x141533190 with the chain R+0x58, that context's slot and stamp); its +0x12760 and +0x12768 = 0.
7. Joining (0x1402A42D0(R)), then the packet to the ring at 0x1475E0E98 (0x1450BB280).
8. A new recording (0x144E8A480) goes to B-0x590, and B+0x58 = its +0x58: the start of a new chain.
9. The rest counts finished work into two shared words (B-0x5E8 points at one, 0x1475A4828 is the default) and adds to 0x149C3D7EC: job bookkeeping, no graphics [L].

**Finish with everything first** (0x140056F60(context, packet, flag)): five blocks that may still be held (+0x126B0, +0x47A00, +0x47A08, +0x47A10, +0x47A18) are given back, then the list part, then finish.
**Split** (0x144DAA110(B, keep)): close. keep = true: rounding and the allocator rule as in finish steps 2 and 3. keep = false: the current upload block is given back and B+0x88 to +0x98, B+0x08 and B+0x10 = 0. Then B+0x58 and +0x60 = 0 and the recording is returned.

**What the submit thread does with a record** (0x142481E90; the record becomes the packet of docs/graphics-interface/map.md section 6, same first fields) [C]:
- Type 0: list, callback argument (+0x10, the pool entry) and callback object (+0x18, the pool) go into the batch.
- The batch is submitted (queue +0x118, frame token 0x1475E0E88, flags 3) when it holds 256 lists, at the last packet, before a packet of any other type, and before a packet with +0x28 set, which then takes the one-list path 0x142482660.
- **Right after the submit call returns**, not when the GPU is done, the first method of every callback object is called with its argument: the list goes back to its pool. Only the allocator waits for the GPU (section 45).
- Type 1: only that callback, and only if +0x08 is not 0.

**For Metal:** keep the records and their order, with a command buffer in the place of the list. A command buffer of Metal 4 may also be begun again once it is committed, with another allocator [C on this M6, macOS 27.3: `reverse-engineering/early-probes/cmdbuf-reuse.m` commits one command buffer object three times while the first use has not finished; all three ran, right bytes, no error, also with the validation layer], so the same pool rule fits. Batch rule: one commit per batch, in array order.

**Close in our own code, live** (`prototypes/first-layer/list_close.rs`, run standin21, native) [C]: 11,015 compared, **0 different**, 630,937 done by our code, 97,039 calls without a list, no Close error. Steps 5 and 6 never had anything to do in this run (no waiting record, no upload block to give back), so those are from the code only. Frame ms ours / the game's: day 47.4 ±3.3 / 47.1 ±3.7, night 65.2 ±1.8 / 64.5 ±2.7: no difference.

## 57. How a recording really ends and gets to the queue (corrects sections 45 and 56) [C for the code, L where marked]
**Live** (run standin22, native, every call checked against sections 45 and 56): opening 637,352 right, **0 wrong** (205,398 with a new allocator, none from the context's own ring); finish 10 right, 0 wrong, all 10 kept the allocator, none without a list, none with an extra record.

**A new list per pass id.** 0x140369A50(context, id) (126 call sites) calls 0x1450403A0: if the id differs from context +0x08 and that is not -1: close, round the upload position to 128 bytes, keep the allocator only if its upload block is still the current one, and **open the next list at once**. Then +0x08 = id (also in the partner context at +0x12188). So most list boundaries are pass changes, not work limits.

**Worker** (loop 0x1443C4140, one pass 0x1443C4370(job, graphics context, async context)):
1. Wait for a job in a ring of 128 (jobs at 0x149C3BA30, counter 0x149C3BE58).
2. Its own graphics context becomes the thread's current one; **recording stamp +0x12194 up by one**, so nothing known from the last job counts; a new recording is begun in the job's upload memory (job +0x28).
3. Record the pass (0x1443C38A0's helper 0x1443C3890).
4. **Take the recording:** 0x144DA9E70(context, keep = 0): give back held blocks, split (0x144DAA110, section 56), clear the note-chain ends. The result goes to job +0x10, and the event job +0x18 is set.

**Render thread** (0x1443C38A0, the pass queue in order): normal passes are handed to workers. Before a pass that must run on the render thread itself (and at the end), for every handed-out job **in queue order**: wait for its event, put a function (0x1450BB3F0) and the job into recording +0x18 and +0x20, then join (0x1451706A0 = 0x1402A42D0). The join does the first-use notes and writes the packets, and last calls that function: it releases what was waiting for the job. Then the pass itself runs on the render thread's context.

**End of a context's recording** (0x140060780(context)): context byte +0x0C = 1 (the main one): take the recording with keep = 1 and join at once. Else only marked: +0x47A20 = 1, +0x47A21 = 0. End of frame (0x1424846D0): the back buffer goes to state 0x116, take with keep = 0, join, then present.
**Publishing the ring** (0x1450BB280) is separate from joining: 0x140133150 does it when somebody needs a fence value of the queue; finish and "submit, may wait" (0x1409796D0) do it too.

**For Metal, this is the good news:**
- The game already records passes in parallel on separate contexts and fixes the order only at the join. One MTL4CommandBuffer per list and one allocator per context and upload block fits without any lock of ours.
- The join is the only place that must be serial. Its fix-up barriers can go into the *start* of the noted buffer only if room was left for them; otherwise a small extra command buffer, as the game does with an extra list.
- **A pass id change ends a list, not necessarily a render pass.** Two neighbouring lists can draw into the same targets. Metal can carry such a pass on across command buffers with the options MTL4RenderEncoderOptionSuspending and ...Resuming (both buffers in one commit, next to each other in order), but both ends must be known when encoding, so the next list's targets have to be known before the first list is closed [L]. At 0x1450403A0 they are not known yet. Upper limit of the gain measured earlier for G-buffer passes: 1.3 ms.

## 58. First Metal 4 piece: states to stage barriers (`prototypes/first-layer/mtl4_barrier.rs`, test: `prototypes/first-layer/test.sh`) [C for the rules under the model; not live, no Metal call yet]
**The engine's "state before, state after" is not always enough for Metal, but in practice the gap is tiny (counted below).** Metal orders only stages in which work was really encoded, with no chain through an empty one (section 16). Two cases go wrong with a one-to-one translation:
1. Written, then read in state A, then read in state B. The engine's second barrier says "A -> B". On Metal that waits for the first reader, not for the writer. It is still right if work in A really ran, because that work waited for the writer and Metal chains through real work; it is wrong only if A was entered and nothing in it ran.
2. A part enters a write state and nothing is drawn or dispatched in it. The next barrier then waits for an empty stage and the older writer is lost.

So each part needs, next to the engine's 9-bit state: the stages of the last write, the stages that read since, the stages that already waited, and older stages kept until work was really encoded in the write state. All of them are stage masks (7 useful bits each).
- Read: wait for the last writer, only in stages that have not waited yet; else no barrier at all (the engine sends one, as the layout changes; Metal has no layouts).
- Write: wait for the last writer and all readers since.
- 0x1C: end of life returns all stages of the part; the next owner of the memory waits for them with the alias option.
- State -> stages: targets, depth and resolves = fragment; index, vertex = vertex, object, mesh; indirect arguments = those and dispatch; copies = blit; "all shading" = all of them, narrowed when the caller knows that the next command is a dispatch or a draw. **Narrowing means asking again when the other kind of command uses the same state**: the engine sends no barrier then.

Test: 40,000 random lives of a part against a model of what Metal promises, over a million hazards, none left open. Taking out any one of three rules (keeping unused writers, waiting for the writer, waiting for readers) makes it fail.

**How often in real frames** (`reverse-engineering/live-game/readread.js`, `reverse-engineering/live-game/lostwaits.js`, 175 frames of three capture sets; whole resources, inside one list) [C for the counts]:
- 44 to 56 of roughly 6,000 barriers a frame are read > read.
- 5 to 17 a frame name an "after" that misses the writer's stage. Almost all are "written, copied from, then read by a shader" (11 a frame: a 256x256 texture of format 42) with the copy really there, so the wait holds.
- Without visible work in between: **0, 0 and 1.9 a frame**. The 1.9 (set async1, a 4,096-byte buffer and a 256x256x1 texture, compute read > all shading) are not proven lost: the captures' dispatch lines do not name what they read.
- A write state left without any work in between: 0 inside a list. Over list borders 24 to 30 a frame in the order of the file, which may not be the order of submission [?].

So a one-to-one translation would be nearly right, and the masks are cheap insurance, not a must. They do save the 30 to 40 read > read barriers a frame that need no wait at all; too few to matter for speed.
WinMac today: its barriers between encoders wait for all stages of everything before (`MTLStageAll` in tools/metal/bridge), so it does not lose any of these.

**For joining between lists** (section 32): a first-use note holds only the state, so the note needs these masks as well, or the fix-up has to wait for all stages. Not decided.

## 59. Second Metal 4 piece: command lists, and what encoding costs (`prototypes/first-layer/mtl4_lists.m`, `reverse-engineering/early-probes/encode-scaling.m`, `reverse-engineering/early-probes/draw-scaling.m`) [C on this M6, macOS 27.3; own test programs, not the game]
**The piece:** one command buffer per list, back in the pool right after the commit; an allocator per 256 KB upload block, reset when the GPU has finished everything that used the block; upload filled from the end; ordered commit of up to 256 lists; the queue's event counts commits.
**Test** (`prototypes/first-layer/test.sh`, small bounded work): up to 8 threads record 96 jobs a round in any order, 40 rounds; each job does x = x * 3 + job, so a wrong order gives wrong numbers. 3,840 lists: 0 wrong values, 0 errors, also with the validation layer; 96 command buffers made in all. With two lists swapped on purpose every value is wrong, so the test does notice.
**Mistake found by the test:** with a hard limit on blocks, all of them can be held by lists that are not committed yet, and recording then waits for itself forever. The engine has a rule for exactly this (section 56, wait for a free list: finish the own context). Ours goes over the limit instead and counts it.

**Cost of encoding and how it scales** (same work per thread, threads already running, nothing committed):
| | 1 thread, ns each | total rate with 2 / 4 / 8 threads |
|---|---|---|
| dispatch | 50 | x1.1 / 0.7 to 0.9 / 0.6 |
| dispatch + pipeline change | 65 | x1.3 / 1.2 / 0.7 |
| draw, same state | 23 | x1.9 / 3.5 / 5.1 |
| draw + new address | 58 | x2.0 / 2.6 / 2.8 |
| draw + new address and pipeline | 86 | x1.9 / 2.4 / 3.1 |
| empty list (begin, encoder, end) | 830 | x1.4 to 1.5 / 2.0 / 2.2 |

- **Dispatches do not scale at all.** Every one takes a lock in Apple's driver (profile: `dispatchThreadgroups` -> `AGX::Mempool::addToResourceList` -> `os_unfair_lock`). A pipeline object per thread does not help.
- Draws scale well to 2 threads, then less.

**What this means for the game.** A frame of set drive1 has about 1,640 dispatches, 1,540 direct draws, 7,900 indirect calls and 340 lists. At 50 to 90 ns each the commands come to about 1 ms on ONE thread, and lists add 0.3 ms (empty) to about 5 ms (16 us each, as in the list test, which includes a barrier and cold starts). Indirect calls and real binding were not measured, so this is an estimate [L].
**So the argument of section 16 is weaker than it was written there:** encoding on the recording threads is not what makes a direct layer worth it, and for compute it can even be slower. One encoding thread would do; the point is to get rid of the rest of the submit work (11 to 30 ms a frame of thread time in WinMac's own count). What that rest is made of is the next thing to measure.

## 60. Ray tracing: what the game asks, first measurements (run rtfast1, native; `prototypes/first-layer/two_queues.m`)
**Correction to section 53:** WinMac does not run the console's builder. It runs with WINMAC_METAL_RT=only and WINMAC_RAY_QUERIES=1: Metal structures are built from the game's own calls, and the tracing loops in the shaders are replaced by Metal ray queries [C, log and code].

**Per frame** [C]: 5 scene structures built again (largest: 4,342, 1,557 and 129 instances), about 60 object structures refitted.

**What the game asks** (counter "metal rt: asked", whole run):
- Triangles in object builds: about 1,316 million solid, 38 million see-through (97% solid; refits count every time).
- **Instance options: 0x0 12.27M, 0x1 8.23M, 0x4 0.13M, 0x8 11.87M, 0x9 7.94M.** Bit 8 = D3D12 "force non-opaque": 49% of all instances. Bit 1 = no culling. With and without bit 8 come in nearly equal numbers, for both cull kinds.
- Masks used: 0x1, 0x2, 0x4, 0x8, 0xC, 0x10, 0x20, 0x40, 0x60, 0x80, 0x90.
- Why it matters [L]: a force non-opaque instance hands every candidate triangle to the shader instead of letting the hardware commit it. Who sets it, and whether the shaders need it, is open.

**Scene structures built with "prefer fast intersection"** (WINMAC_METAL_RT_FAST_TRACE, now flippable), GPU ms a frame, off / on: day 43.0 +-1.5 / 43.3 +-1.4, night 48.5 +-2.0 / 46.4 +-1.4. Day: nothing. Night: 2 ms, inside the noise, repeat before believing it.

**A second Metal queue does not pay on this M6** [C for the test program]: depth, pixel or compute work plus a compute job, one queue with a barrier against two queues: -9%, +5%, 0%, 0%, 0%, -9%. One queue WITHOUT the barrier gives the same as two. So section 20 (estimate 2.5 to 4 ms) is dropped: overlap would give a few tenths of a ms at best. Not tested inside the game.

**Section 60, follow-up (run rtfast2, sides swapped; new sampled table "metal rt: scenes")** [C]
- "Prefer fast intersection" does nothing: on / off GPU ms, day 44.6 +-1.6 / 44.3 +-1.6, night 48.3 +-1.4 / 47.2 +-4.6. The 2 ms of the first night were noise.
- **The force non-opaque instances are right as they are.** Of all sampled, the ones with option 8 are almost all see-through geometry of 12 triangles (a box: masks 0x10, 0xC) or 2 triangles (a card: mask 0x20, 0x8). The shader has to look inside them. The exception, mask 0x80 with solid geometry, is seen only in the small scenes (under 512 instances). So removing the option wins nothing in the scenes that matter.
- Every card (0x9, mask 0x20) in the second scene comes with one solid mesh of 576 triangles (0x1, mask 0x40), same count: 18,941 each. The ray's mask picks one of the two [L].
- No duplicates: under 4% of any row is the same object twice at one place.
- 0x14027BB00 looked like the instance writer (values shifted by 24 into +0x30 to +0x3C); it unpacks texture blocks. Not ray code.

### Where ray time goes, whole runs of dispatches in one encoder (run reach1, day, `reverse-engineering/live-game/costtable.js`) [C, by the first program of an encoder, so each row holds what follows it too]
| ms a frame | dispatches | starts with |
|---|---|---|
| 4.67 | 49 (2 encoders) | CS_RaytraceVBuffer_RayBinning (main rays) |
| 2.16 | 554 | CS_RaytracingResolve (shade hits) |
| 2.14 | 24 | CS_IrradianceCache_ShadowTrace |
| 0.73 | 7 | CS_RaytraceShadows_Mixed |
| 0.59 | 15 | CS_GatherAlphaVBuffer |

About 10 of 46 ms by day. That is the ceiling for everything done to tracing and hit shading together. Next to it: skinning 2.3 ms in 893 dispatches, which the game already records back to back (up to 283 without a barrier, `reverse-engineering/live-game/skinrun.js`), so joining them is not an obvious win.

## 61. The main ray program, and what its shader checks cost (run rthide1; program 6d7fe7745ab9c6d8 as WinMac translates it)
**Ceiling measured:** every instance forced non-opaque (all boxes and cards) hidden from all rays, 20 s sides (WINMAC_METAL_RT_HIDE_CHECKED, a measurement, the picture is wrong with it), GPU ms shown / hidden: day 44.6 +-1.0 / 44.2 +-1.6, night 47.7 +-1.3 / 45.4 +-2.0 (8, 8, 8 and 6 windows). So smarter handling of them can win at most about 0.4 ms by day and 2 ms at night, and the night figure is about the size of the noise.
(Night frame time, 72.6 +-20 / 48.6 +-4, is not usable: too uneven.)

**CS_RaytraceVBuffer_RayBinning_ShaderBinning_Mixed_WithFar** [C, read from the translation]:
- 7 traces. Six come as two sets of three over two structures: first, second, then the first again with a limited length. The seventh goes to a third structure.
- The six: skip procedural, cull back faces, mask = low 8 bits of a value of the ray, length up to 10,000. Solid triangles are committed by the hardware, others go through the shader.
- The seventh: mask 0xFF and **force non-opaque for every triangle**. The shader keeps the nearest and farthest distance by facing and by bits of the instance's contribution, then corrects the main hit with them: it looks like a test against closed volumes [L]. Which scene structure that is, and its size, is not checked [?].
- Not read: the three shadow and probe programs, their disassembly came out without any calls [?].

## 62. Another project's ray path compared (PengVIn 0.3.1, Vulkan, GPL-3: facts only, no code taken)
Read in its source [C], not run:
- It answers XboxBvhBuilder.dll itself when the host supports it (otherwise the title's own path stays), builds Vulkan structures from the game's calls, decodes index format 53 and vertex format 16 in compute, and turns the shaders' tracing loops into ray queries. **WinMac does the same steps** (metal/rt.rs, emit/queries.rs), refit and compaction included. Both end the search at the first hit only when nothing reads the hit.
- In its structures mode a node instruction left over after the conversion is a compile error for that shader. Its table of 54 programs is for the menu's switches (lighting, reflections, shadows), not the list of what is converted.
- Differs: it names prebuilt structures' instances on the GPU, WinMac writes instance records on the CPU at the call.
- **Differs, may matter:** it lets walks share one query object unless both are live at once. WinMac allocates one per walk at the program's start.

**Checked on our programs** (`reverse-engineering/live-game/querylive.js`, lifetimes in the translated DXIL) [C]:
| program | query objects now | most live at once | needed if shared, same flags |
|---|---|---|---|
| 6d7fe7745ab9c6d8 (main rays) | 7 | 2 | 3 |
| 41d9434155880e8a | 3 | 2 | 2 |

Whether Metal's compiler already merges them is not known [?], so no gain is claimed. NEXT: share them in emit/lower/bvh.rs behind a switch, test, then in-run A/B.
Program names (from its table, by its own ids, not our hashes) also confirm the families: ScreenProbes_TraceRays, IrradianceCache_*, Primary_GatherVBuffer, RaytraceVBuffer_*, RTShadowTrace32*, RTDistant*, TraceShadowRays_*.

### Section 62, follow-up: sharing the query objects, offline (`reverse-engineering/early-probes/dxil-assemble.cpp`, `reverse-engineering/early-probes/dxil-stats.m`, `reverse-engineering/live-game/shareq.js`, `reverse-engineering/live-game/dxilsplice.js`) [C]
- The converter does not merge them: the library changes, and the GPU code of the main ray program goes from 218,464 to 217,136 bytes (-0.6%). So little that the code size says nothing about speed; whether it matters is per-thread memory, which only a run can tell.
- Control: the unedited program through the same round trip gives a library of the same size and hits the pipeline cache.
- Measurement in the game: WINMAC_METAL_TWIN (A/B) with WINMAC_METAL_TWIN_DIR: a second pipeline of the same program, used only if the base container is byte for byte this build's. Run twin1, result to follow.

## 63. Compute binding layout of the translated shaders, and our own dispatch (third Metal 4 piece, `prototypes/first-layer/mtl4_compute.m`) [C]
Read in WinMac (list/metal.rs arguments_into, mtl4-cmd-submit.h):
- Argument table: index 0 = resource heap, 1 = sampler heap, 2 = argument buffer. Heap entry = 24 bytes (address, texture id, metadata), in the title's slot order.
- Argument buffer: the parameters in order. The constant block has 4 bytes a dword; every address is 8 bytes at a multiple of 8; the static samplers' table comes last.
- The constant block holds the user-data words the shader reads: a table's place as dword index from the heap start; root constants as they are; the thread counts of a direct dispatch (0 for indirect); a root buffer's page view index and offset.
- Addresses beside the title's own root buffers: t255 view strides (a dword per heap slot); the memory page table and its written bitmap; view addresses; t248 up = a Metal top level's header; u248 up / u254 = instance array / triangle positions.
- For our layer: tables are known when written (section 38), so heap entries and strides can be written then, with no search for changes.

Tested (`prototypes/first-layer/test.sh`, validation on): direct and indirect dispatch reading through heap slot, constants and root addresses, 8,192 values, 0 wrong. The layout rule against the converter's reflection of five real ray programs (7 to 12 arguments): 0 differences.
**Not done:** a pass of the game through this code. Missing for it: heap entries from the engine's own view records (sections 38, 42) and the page table.

## 64. From a view to a descriptor slot (`prototypes/first-layer/mtl4_entries.rs`) [C against WinMac for buffers]
The 24 bytes a translated shader reads for a slot, and the dword in the stride table (t255):
| view | address | texture id | metadata | stride table |
|---|---|---|---|---|
| buffer, raw or structured | first byte | stand-in texture buffer (id 0 would fault) | bytes, cut where memory ends | 4 for raw, structure stride |
| buffer, typed | first byte | texture buffer in its format | bytes | element size, bit 31 integer, bit 30 signed |
| constant buffer | first byte | stand-in | bytes | 4 |
| texture | 0 | id of the Metal view | least level (f32), counted from the view's first level | 0 |
| none | 0 | 1x1 texture of zeros of that kind | 0 | 0 |

- Read views hold first, count and stride from dword 4, write views from dword 2, flags in dword 8 (bit 0 raw). Counts of "all" (0 or ~0, console 15 and 4095) are cut to the texture.
- Tested: 400,000 random buffer views, offset, bytes and stride equal to WinMac's (a test inside winmac-gpu that includes our file). Formats 118 to 120 (depth with stencil) left out: WinMac uses 3 bytes for the range and 8 for the stride there; they are not buffer formats.
- Texture views: only tested to stay inside the texture. Not compared with WinMac [?].
- Raw data bound directly (section 42, 6,400 a frame) needs address and bytes only.

## 65. Which slots are alive (`node run/liveslots.js`, all counts of 23 runs added up) [C for the runs, not for every scene]
Street, day and night, some driving and menus. Calls through the table only; direct calls of the same function are not in here.

```
23 runs
G called 43: 26(395059310) 18(47684924) 25(41233341) 40(37290218) 19(36738596) 23(35347627) 12(34218015) 44(31450025) 21(10564868) 24(10406048) 45(8486917) 89(7488133) 62(6164430) 81(2995162) 84(2745581) 16(2282836) 83(1872059) 80(1766881) 52(1610230) 9(1497641) 85(748782) 54(638648) 88(630484) 34(619167) 53(391844) 91(374393) 14(336639) 17(262823) 64(249808) 87(249594) 41(188004) 37(124814) 38(124814) 82(124797) 2(42828) 4(42828) 5(42828) 39(4362) 63(3988) 13(1219) 30(212) 31(212) 51(212)
G never 52: 0 1 3 6 7 8 10 11 15 20 22 27 28 29 32 33 35 36 42 43 46 47 48 49 50 55 56 57 58 59 60 61 65 66 67 68 69 70 71 72 73 74 75 76 77 78 79 86 90 92 93 94
A called 45: 26(231358580) 25(134066417) 44(108371545) 14(91930285) 18(89635287) 19(60797933) 12(59464748) 40(59008256) 23(57721377) 21(29301126) 34(27156714) 45(25941651) 54(24082167) 82(20935527) 52(19538178) 24(19528776) 41(18439089) 83(13520548) 70(12362479) 16(10458196) 79(9114347) 17(7766758) 30(6955529) 62(6565381) 64(3378087) 89(2807121) 31(2664321) 37(1977165) 38(1872143) 13(1664070) 65(749311) 74(374413) 72(374400) 81(276184) 53(267454) 92(249600) 39(163634) 36(124800) 94(124800) 15(121313) 51(60551) 80(49024) 93(35978) 63(16508) 61(4320)
A never 50: 0 1 2 3 4 5 6 7 8 9 10 11 20 22 27 28 29 32 33 35 42 43 46 47 48 49 50 55 56 57 58 59 60 66 67 68 69 71 73 75 76 77 78 84 85 86 87 88 90 91
```
- Graphics uses 43 of 95 slots, async 45. Slots 42 and 43 are in neither: they need no work in a layer, forwarding is enough.
- **Slot 92, 93, 94 (ray structures: build, copy, rehydrate) are called on the async context only.** So ray structures need code for that context alone.
- Never through the table in these runs: whole resource copy (90), turning splitting off (8), splitting by hand (7), ready-made descriptor tables (10, 11), the shared-buffer barriers 46, 56, 66.
- Hand-over between queues is done by 70, 72, 74, 79 only, all on the async context.
- A slot that is never called here can still be called elsewhere (cut-scenes, other weather, interiors). A layer must forward them, not remove them.

## 66. Targets, clears and draws: the fourth Metal 4 piece (`prototypes/first-layer/mtl4_render.m`) [C for the test, not on game data]
**Binding of a draw in WinMac's translated programs** (read in mtl4-cmd-submit.h) [C]: one argument table per stage (vertex, fragment, mesh, object), in each the same three places as for compute (section 63): 0 resource heap, 1 sampler heap, 2 argument buffer. Vertex buffer slot n is at index 6 + n of the vertex table, with its stride given at bind time. A geometry program runs as object + mesh: object index 4 = the draw's five numbers, index 5 of both = sizes and index buffer address.

**Rules of our piece, from the engine** (sections 40, 41):
- Setting targets only notes them. The pass begins at the first draw, or at the end when a clear had no draw. The same targets asked again keep the pass open.
- A clear becomes a load action of the next pass. A clear after draws ends the pass and begins a new one, so its place in the order stays right.
- Encoder state is sent only when it differs from what this pass already has. Argument tables are read at the draw, so they can be changed between draws.
- A dispatch, or closing the list, ends the pass by itself. Barriers stay the caller's (mtl4_barrier).

Tested (`prototypes/first-layer/test.sh`, validation on): plain, indexed, mesh and the three indirect draws, depth test, clear without draw, clear between draws, constants + heap slot + root address in the fragment program: 4 passes as expected, 6 draws, 0 of 12,288 pixels wrong; a vertex slot off by one is noticed (3,072 wrong).
**Not covered:** resolves, several samples, geometry programs, the 2x2 mask, target of a level or slice other than 0, passes carried on over two lists.

## 67. Ray structures: the fifth Metal 4 piece (`prototypes/first-layer/mtl4_rays.m`) [C for the test, not on game data]
The engine's three calls (section 53) as Metal structures: build a batch, update in place, compact. The engine's rules are kept:
- Scratch space by running sum, rounded up to 256. Used up: one barrier between structure builds, start again at 0. Builds without a barrier between them may run side by side, as in the engine.
- Compacted sizes: 8 bytes each, written straight to the address asked for, after all builds of the call. The engine's own copy step (states 5 to 0x18 and back) is not needed.
- A structure that needs more scratch space than there is: refused and counted. The engine does not check this for top levels.
- The closing barrier is given the stages that will trace (dispatch only, in this game).

Tested (`prototypes/first-layer/test.sh`, validation on): 40 bottom levels in scratch space for 6 (6 restarts), indirect top levels of 40 instances, 120 rays with ray queries bound through our own argument buffer: distance and instance right for all after build, after update in place and after compaction (30,720 to 24,640 bytes). Leaving out the update is noticed (80 wrong).
**Not covered:** the console's packed vertex and index formats (16 and 53: WinMac decodes them in compute first), transforms, transparent triangles, structures loaded from disk, and the table from the game's addresses to Metal objects. WinMac has all of these; they are the larger part of the work.

## 68. Present: the sixth Metal 4 piece (`prototypes/first-layer/mtl4_present.m`) [C for the test, no window yet]
One packet as in section 47: texture, size, least time on screen. Called on the submitting thread after the frame's lists, so the order comes from the same queue. Order of calls: wait for the last present's GPU work (the engine's semaphore, one at a time), next drawable, copy, queue waits for the drawable, commit, queue signals the drawable, present (with a least duration when the packet has a frame time).
Tested: 30 frames to a layer without a window, one size change, 0 wrong, 0 errors, validation on. The presented texture is read back, not the drawable. **Not covered:** a real window, HDR, scaling when the picture is smaller than the window, WinMac's frame generation.

**The six pieces now cover every kind of GPU work the engine asks for** (barriers, lists, dispatch, draws, ray structures, present), each tested alone and none on game data yet. What is missing between them and the game is the translation of the engine's own objects: views to heap slots at the time they are written, pipelines from program objects, the ray geometry formats, and the address-to-structure table.

## 69. Live results of run twin1 (native, busy street, 23 Dec)
**Shared ray query objects in the main ray program (section 62): no gain shown** [C for the run]. A = 7 objects, B = 3, 20 s sides; only 6d7fe7745ab9c6d8 had its twin (41d9434155880e8a was refused, "not in the IR cache", so it is untested).

| | GPU ms A | GPU ms B |
|---|---|---|
| day | 45.5 ±1.3 | 46.0 ±1.5 |
| night | 46.7 ±1.8 | 45.7 ±0.5 |

A gain under about 1 ms could hide in this. Not built into the translator.

**View rules of section 64 against WinMac, live** (`WINMAC_CHECK_ENTRIES=1`) [C]: 67,108,864 buffer views (address, bytes, typed or not) and at least 65,536 texture views (kind, first level, levels, slices, least level): **0 different**. This closes the open point "texture views not compared". The least level is not compared when WinMac shows fewer levels than asked.
**Do not use the night frame times of this run** (97 and 110 ms, GPU 40 to 53% idle; other runs 52 to 65): most likely the check itself, millions of extra memory lookups [L].

**Skinning programs are bindless** [C, read in 2 of 14 programs]: tables only for about 5 slots, all other buffers by heap index read from memory. So one dispatch cannot be kept whole without following those indices.

**Samplers** (added to `prototypes/first-layer/mtl4_entries.rs`): straight from the console's 27 words to Metal's sampler numbers, without the detour over a D3D12 description; the slot is (sampler id, 0, 0). 400,000 random descriptions, NaN and infinite values among them: equal to WinMac's result [C].

## 70. Real game dispatches through our own code (`prototypes/first-layer/replay.sh`, run keep1) [C]
The recorder kept 157 compute dispatches of about 80 programs whole (`WINMAC_METAL_KEEP`, `reverse-engineering/live-game/keeprun.sh`): arguments, slots with their view descriptions, memory before and after. `prototypes/first-layer/replay.mm` runs each again with our lists, argument buffer, dispatch and heap slots, and WinMac's translated program. Native, day, busy street.

| | dispatches |
|---|---|
| every byte as the game left it | **140** (128 of them seen to write something) |
| same dwords in another order | 13 |
| other values in places: stored offsets follow the order (CS_AllocBatchCSCullOutput, CS_Visibility) | 4 |

- All 17 that differ are programs that add to a list through a counter (allocate, classify, bin, sort). **Our own runs of them differ from each other as well**, so a byte comparison cannot judge them. For the 13 the content is proven equal; for the 4 it is not.
- 44.9 MB of output compared, 3.8 MB changed by the dispatches, 18.9 MB written (second round with the written buffers inverted first).
- A read address off by 4 on purpose is noticed (in the first version 6 of 48).
- Typed buffer views used: R32 uint and sint, R8 uint, RGBA16 and RGBA32 float.
- **Left out by the capture:** texture views (73 programs), samplers (90), heap indices from memory (20), marks (2), more than 32 MB (1). Draws and ray programs are not covered.

## 71. Joined render passes, built and measured: no gain (run join1, native, busy street) [C for the run]
`WINMAC_METAL_JOIN_PASSES=1` in the recorder (`crates/winmac-gpu/src/metal/queue/joined.rs`): on the finished command stream, a pass that goes on with exactly the targets of the pass before it, with only barriers between, is made one pass. The barriers move before the first pass. Only when all pipelines of the first pass write nothing but targets.

| | GPU ms off | GPU ms on | frame ms off | frame ms on |
|---|---|---|---|---|
| day | 43.8 ±1.3 | 44.1 ±2.0 | 43.6 ±1.2 | 43.9 ±1.8 |
| night | 47.3 ±1.2 | 48.6 ±1.4 | 48.1 ±1.3 | 49.4 ±0.8 |

- 3.4 of 100 passes were joined; 0.7 of 100 more were left because a pipeline may write memory. No error, the day picture shows no fault.
- Submit CPU 0.7 to 1.6 ms a frame higher: the stream is copied once more. Off by default, stays off.
- The other reopenings (about 8 to 13 a frame) have culling dispatches between them and need own culling buffers per pass (section 6). These joins should have saved about a third of the 1.3 ms ceiling and nothing shows, so that larger change is **not worth building** [L].

## 72. What ray structure builds cost (`reverse-engineering/early-probes/ray-build-cost.m`, no game running, two runs alike) [C for the test, L for the game]
| work | built | refitted |
|---|---|---|
| scene of 4,476 instances | 0.37 ms | 0.034 ms |
| scene of 1,557 | 0.34 ms | 0.032 ms |
| scene of 200 | 0.16 ms | 0.022 ms |
| scene of 1 (two of them) | 0.04 ms | 0.009 ms |
| 60 objects of 6,498 triangles | 2.26 ms | 0.54 ms |

- One frame as the game asks it (5 scenes built, about 60 objects refitted): about **1.5 ms**. In the game the builds' own encoders take 1.9 ms by day and 2.3 ms at night (natcost, median; TIMES=2, so rough).
- Most to win: 0.85 ms if every scene could be refitted, 0.34 ms if the distant scene (1,557) were left alone on frames where its records did not change. Whether they are unchanged is not checked [?], and a refitted scene traces slower when things move. Both are below the 1 to 2 ms noise of a run, so **not built in WinMac**. For the direct layer: compare the records, skip the build when they are the same.
- **Correction:** `local/recordings/cost-native-day.txt` gives 922 ms per 5 s for these builds. That is wrong: one window at the change of scene holds a broken GPU time of 19,156 ms and the tool took the mean. `reverse-engineering/live-game/passcost.js` now takes the median per program; that file's other rows were made with the mean too, use section 21 instead.

**Where this leaves "make the frame cheaper from the metadata"** (all native, busy street): no gain from looser barriers, waiting clears, view usage, quad mask, fast intersection, second queue, dropping force non-opaque, empty dispatches, shared ray query objects, joined passes. What is left of 44 ms is real work: rays about 10 ms, MetalFX about 4.3 ms, skinning 2.3 ms, builds about 2 ms.

## 73. Packed ray geometry and the structure table: the seventh Metal 4 piece (`prototypes/first-layer/mtl4_geometry.m`, `prototypes/first-layer/mtl4_structures.m`) [C against a CPU version from the same description, not on game data]
Format facts come from WinMac's source (rt.rs, bvh.rs, its tests); the code is our own.

**Index format 53** (dwords): word 0 low 17 bits = number of blocks, word 1 = number of triangles, word 2 unused here. From word 3: 4 words a block; then one word a triangle; then 16-bit indices.
- Block: first index = bit 14 of its word 0 as bit 16, plus the low 16 bits of its word 1.
- Triangle: bits 31:21 block, three 7-bit offsets at 0, 7, 14. Index = indices[block's first + offset].
- Geometry's stride: low 15 bits stride, **bit 15 = corners 0 and 2 change places**.

**Vertex format 16**: 32-byte header *before* the vertex address: offset (3 floats), mode, scale (3 floats), unused. A vertex is 8 bytes: a = word 0 bits 31:8, b = word 1 bits 15:0 with word 0 bits 7:0 below, c = word 1 bits 31:16. p = integer * scale + offset, two rounded steps. Order x, y, z: mode 0 = c, b, a; mode 1 = b, c, a; else a, b, c.

**Structure table**: title address to Metal object. Replaced or freed structures are let go only when the queue has passed the commit that may still use them. An instance naming nothing gets a stand-in with mask 0, so later instances keep their numbers. The console's 64-byte instance record carries over: transform (row-major), id, mask, contribution, option bits.

**Test**, Metal validation on: 80 random buffers (21,638 triangles, 26,255 vertices) 0 wrong, 0 bytes past an output; a packed quad built, named by address, traced: 0 of 12 values wrong; forgotten corner swap noticed (20 buffers).
**Not covered:** transforms per geometry, see-through triangles, structures loaded from disk (rehydrate).

## 74. Pipeline descriptions, read in full, and as Metal state: the eighth Metal 4 piece (`prototypes/first-layer/mtl4_state.m`) [C for the code; C for the test, not on game data]
**The full graphics description** is made by 0x14086F090(out, state object, input layout space): a normal D3D12 pipeline stream of 0x2B0 bytes. The state object:

| Offset | What |
|---|---|
| +0x08 | program: +0x08 vertex or mesh, +0x10 pixel, +0x18 geometry, +0x20 domain, +0x28 hull or amplification, +0x80 root signature |
| +0x10 | input layout, null for mesh programs |
| +0x18 u16 | blend record: table 0x1475A7ED0, entry +0x10 + 8 * index points to an object, D3D12_BLEND_DESC (0x148 bytes) at its +0x10 |
| +0x1A u16 | depth record: table 0x1475A58C0, same shape, D3D12_DEPTH_STENCIL_DESC1 (0x38) |
| +0x1C u8 | raster record: table 0x1475A5070, same shape, D3D12_RASTERIZER_DESC (0x2C) |
| +0x1D | low 7 bits multisample kind n: count and quality from 0x1461EDB14 and 0x1461EDA68, n - 1 as index; above 17: one sample. Bit 7: pipeline made |
| +0x1E u8 | topology, D3D12 type from 0x1461EDAAC: 1 point, 2 and 3 line, 4 to 6 and 19, 20 triangle, 7 to 16 and 18 patch, 17 = 19 (a console kind) |
| +0x1F | 8 colour formats, one byte each, plain DXGI numbers; the count is the last one in use |
| +0x27 | depth format, DXGI number |
| +0x30 | hash of all of it, +0x38 the pipeline |

- It is a mesh pipeline when bits 56 and 57 of the first program's +0x50 are both set.
- Before the hash is taken, blending that a target's format cannot use is left out of the key (bits per target, 0x142479760).
- **Program bytes**, 0x14086F8E0(out, program, scratch, second form): pointer at +0x08 (+0x10 for the second form), size at +0x20 (+0x2C); null pointer: read from its file (+0x30, +0x38, +0x40). If the bytes start with 0xDCE7 they are packed: real size at +8, unpacked first.
- **Compute** (0x14247FD30) is a plain D3D12 compute description: root signature +0x118, bytes as above, node mask 1.

**So nothing console-only is in a pipeline's state** except quality levels and topology kind 19. For Metal: depth and raster records are encoder state, blend records are variants of one compiled pipeline.

**Test**, Metal validation on: 300 random blend, depth, stencil and raster records in the title's layout, two targets, each drawn once and compared with a CPU model of D3D12's rules: 0 of 600 colours, 0 depths, 0 stencils wrong; a forgotten write mask is noticed (158 wrong). A blend variant took about 1 ms the first time and 0.008 ms once cached, for a tiny shader; real programs not timed.
**Not covered:** two-source blending, logic operations, alpha to coverage, multisampling, depth bias, depth bounds, mesh programs, patches, input layouts.

## 75. Real dispatches with textures and samplers, run through our own code

`WINMAC_METAL_KEEP` now also keeps texture views (each level and slice the view shows, before the dispatch and, for written ones, after it) and the programs' fixed samplers. Run keep2 (native, downtown street by day) kept one dispatch each of 302 programs, 1.4 GB, in `local/code-analysis/keep2` (ignored by git). `prototypes/first-layer/replay.sh` (folder in `KEEP`) makes the textures, views and samplers from our own rules (`prototypes/first-layer/mtl4_views.rs`, `mtl4_entries.rs`) and compares every written byte.

| | |
|---|---|
| programs run | 302, of them 192 with images and 104 with samplers |
| equal byte for byte | 281 |
| different | 21 |
| bytes compared | 298,850,780, of them 102,750,982 changed by the dispatches |

- **The 21:** 20 also differ between our own repeated runs. The other one (`ecbdc68c0c21db6f`) holds the same dwords in another order. 17 of the 21 have a buffer with the same dwords in another order, which is what lists filled through a shared counter look like. For `61e54e90adccaf6a`, `8dd8d739047fe557`, `b83629b90cd2b7bc` and `fd46520032208bed` order is the likely cause but is **not shown**.
- **Does the comparison notice mistakes?** Different programs with a deliberate one: none 21, slot address off by 4 bytes 108, red and green swapped 132, first level skipped 42, sampler filters swapped 76. (`spoil`, the stride table alone: 22.)
- **Not kept:** heap indices from memory 40, a view of no texture at that moment 13, more than 48 MB 13, stencil views 11, a written depth texture 2, marks 2. These are untested.
- The sampler values are WinMac's Metal ones as written down by the capture; our own `sampler` rule is compared elsewhere (section 64), not by this replay.
- **View format rule:** a view keeps the texture's own format if that is a depth format, if the view names none, or if the texels would change size; else the view's.
- **Channel order:** D3D12's mapping, three bits a channel, through the format's own order: format 42 (ABGR4) is 3,4,5,2; formats 80 and 81 read alpha as one when the title's format has no alpha.
- **Two written views of one texture** must share one texture in the replay. The capture does not name the texture, so the replay takes views of equal size and format with equal bytes before and after for one. A layer in the game knows the resource and needs no such guess.
- Metal's validation refuses `MTLTextureUsageShaderAtomic` on formats other than 53, 54 and 103.

## 76. Real draws replayed through our own code

`WINMAC_METAL_KEEP_DRAWS=<folder>` (recorder) writes down one draw of each pair of programs: programs, state, arguments, buffers, textures, and every target before and after. `prototypes/first-layer/replay_draw.sh` makes the pipeline, state, views and samplers with our own code, draws once, and compares every target byte.

Result on one downtown day run (`local/code-analysis/draws2`, 72 draws that need no heap indices): **67 equal to the last byte** (49 of them draw something), 926 MB compared, 191 MB of it changed by the draws. Deliberate mistakes, number of draws that then differ (5 without any): write mask 47, depth test 14, swizzle 33, winding 8, vertex offset 22, sampler 20.

The five that differ, all explained:
- Three UI draws take their sampler from the sampler heap by an index in a root constant; that capture did not hold it.
- Two draws of the blur `bb17060a3ca7b24d-{99c7…,fd67…}`: see the next part. With what follows the view in memory put after it, both are byte-equal in four captures.

### A rendering fault found this way: tattoos

The blur `bb17060a…` softens the ink of character tattoos (a 2048 atlas; seen in the captured pictures). Its loop runs over the kernel's width in texels (5, 7, 17, 23), but the view holds only the pairs of weights (2, 2, 5, 6). On the console a read past a buffer view gives 0, so the rest of the loop adds nothing. WinMac converts programs without bounds checks on Apple 10 (`WINMAC_METAL_BOUNDS`, for speed), so the loop goes on into the constants stored right behind the weights and takes them for weights, one of them 29.0 at the centre. Result: solid ink with filled halos instead of soft edges. A plain-code blur over the captured input gives the game's alpha only when all the asked "weights" are used (0.000 of the samples wrong, six captures).

Search for more of the kind: every capture replayed with the converter's bounds checks on (flags 0x697 against 0x696). Of about 300 compute programs and 130 draw pairs, only this pair gives other pixels (two order-dependent programs vary by themselves). Not covered: programs not captured.

Fix in the recorder build: `WINMAC_METAL_BOUNDS_FOR` (default: these two programs; 0 = none), a flag per render pipeline, so the others keep running without checks. **For the layer: convert this pair with bounds checks, or give every raw view its length.**

What the layer learned: a pass can have no target at all (size from viewport and scissor: `Targets.width/height`); a sampler heap must be bound even when unused.

### Programs that index the heaps themselves

These are most of the scene's draws (172 pairs refused in one run). The recorder now translates them again with a log (`winmac_shader::emit::HEAP_LOG`): one bit per heap index used, in a bitmap that is already bound. Five frames later it reads the bits and copies those views and samplers (`<name>.late`). The replay runs the same logging program, so it knows itself which indices it used and whether each was kept.

First results (`local/code-analysis/keep4`, dispatches): 8 programs with heap indices replayed; of the 4 whose views were all kept, 3 are byte-equal (up to 17 heap views each), 1 differs (`73ac67482f6b6a5d`, cause open). The other 4 miss views and cannot be judged. The logging programs are new programs, so a first run compiles thousands of pipelines (12 minutes estimated) before the city is complete: run long, or twice.

WinMac gives some root views as a heap index and an offset, not an address (`ArgFix::PairIndex`, `WrapOffset`); 95 pairs were refused for that. They are kept as `rootview` now. For our layer this form is not needed: root views are plain addresses.

### Capture 6: heap-index draws, table samplers, root views

`local/code-analysis/draws6` (127 draws replayed; downtown day, native). **118 equal to the last byte, 78 of them draw something**; 1.6 GB compared, 223 MB changed by the draws. 35 use heap indices.
- Sampler indices in root constants: with them kept, all UI draws are equal.
- Root views as index and offset (`rootview`): 30 draws, none wrong because of them.
- The tattoo fix works in the live game: the two blur draws are equal only when the replay has bounds checks too (0x697), not without (0x696). In this capture the difference was at most 1 of 255 (what lay behind the weights did little harm); in captures 2 to 5 it was up to 255.
- 7 differ but miss views (cannot be judged). Reason: streamed material textures ("mip handles") are named in another field of WinMac's slot (`meta.texture`, not `cache_owner`); kept from capture 7 on.
- 1 differs with all views kept: `089d…-d126…`, which reads a scratch copy of the atlas it draws; the copy is taken some frames late, when the game may have reused it. Not judged as a layer fault, not proven either.
- Two-source blending: only the converter must be told (`IRCompilerSetDualSourceBlendingConfiguration(k, 1)`), else no pipeline. 6 such pipelines are made; the only one that draws misses views, so the picture is not proven yet.

### Capture 7: streamed textures kept too

`local/code-analysis/draws7` (138 draws) and `local/code-analysis/keep7` (302 dispatches), one native run each, downtown day, replayed with bounds checks on.
- Draws: **137 of 138 equal to the last byte**, 2.3 GB compared, 203 MB changed; 64 use heap indices, 63 of them with every view kept. The one that differs is the tattoo atlas program that reads its own scratch copy (above).
- Weak spot: 57 of the equal draws changed nothing in the game (culled), so they prove only that ours does nothing either. From capture 8 on such draws are thrown away and the pair is tried again, up to 8 times.
- Dispatches: 274 equal; 24 differ, and every one of these also differs between two runs of ours (order of appends, groups racing); 4 miss views. `ae2aad6c8cb8159f` (lights, 11 heap views), which missed views before, is equal.
- Not kept: 73 draw pairs and 19 programs whose buffers are too large to copy whole; stencil and written depth views; geometry programs; programs that trace.

### Capture 8: draws that really draw

`local/code-analysis/draws8`: **137 of 138 equal, 108 of them change pixels** (80 before the retries); 2.4 GB compared, 230 MB changed; 75 use heap indices. The one that differs is the tattoo atlas program again. **Two-source blending is proven**: `ed734c…-6a17…` changes 1117 bytes, all equal.
The draws still refused for size (about 100 pairs, the main scene) all read two shared geometry pools, 174 MB and 40 MB.

## 77. The captures as a bench: converter options make no difference

`L4_TIME=1 KEEP=… layer/replay.sh` times every kept dispatch (GPU time from commit feedback, each repeated to about 4 ms, best of 6, variants interleaved). Two whole runs agree within 0.5 %. All 302 programs of `local/code-analysis/keep7`, one dispatch each:

| converter set up | sum |
|---|---|
| as WinMac could (coherent, yield, FP64, float to unorm, payload fix) | 10.95 / 10.99 ms |
| the same, views not globally coherent | 11.00 / 11.04 |
| the same, no loop yield | 11.01 / 11.03 |
| only the compatibility flags 0x696 | 11.05 / 11.05 |
| those and globally coherent | 11.01 / 11.03 |

So none of these is worth changing. Longest: clouds `9938c251a313fe28` 2.20 ms (512 x 512), atlas packing `95988cc1e16f1d89` 1.08 (not each frame), `cf7a9d328289d2a8` 0.90 (sky into 6 faces of 128), `8b9483919d8d5e99` 0.69 (128 x 128 x 8 volume), `577248728544d74b` 0.37. Not in here: programs that trace, and those not kept.

## 78. The game's ray dispatches run again through our own code

`HASHES=<programs> FOLDER=rays1 WINMAC_METAL_RT_POSITIONS_MB=1536 SECS=170 run/keeprun.sh rays1`, then per program `L4_FLAGS=0x697 L4_ONLY=<hash> KEEP=$PWD/work/rays1 layer/replay.sh`. The capture now also holds:

- **indirect dispatches** (all the big ray programs are; slot kind `groups` = the 12 bytes the GPU read);
- **the scene**: per top level a line `top`, per instance `instance <k> <triangles at> <mask> <options> <user id> <contribution, decimal> <3x4 matrix>`, per bottom level its build options and geometries (`triangles/opaque`), and the triangles themselves from WinMac's position pool. `prototypes/first-layer/replay_scene.h` builds it again on Metal 4: about 1,200 bottom levels, 3 million triangles, 300 MB, 2 or 3 top levels of 1,500 to 4,000 instances;
- **memory read by address**: programs log the 64 KB pages they look up (`PAGE_LOG_AT`), which are copied late; the replay has its own page table. In this run the programs used none: the only page looked up is page 0, from structure views whose address reads 0;
- the views' address table, stencil views.

Results (12 of the 13 programs; `559d9f0184e15fe3` did not come up):

| program | groups | bytes the game changed | ours wrong |
|---|---|---|---|
| 0873f80dd84a3c5c | 26 | 62 | 0 |
| 32ed072b9f845048 | 4 | 0 (rewrites the same; 512 written, all right) | 0 |
| 6d7fe7745ab9c6d8 | 98 | 16,632 | 0 |
| 3592426e3e9142d8 | 40 | 6,923 | 2 |
| 17829ac71aab4e8d | 110 | 19,941 | 357 |
| a1b20bc47e3c9597 | 348 | 17,626 | 231 |
| e8c962358d862e3f | 1,068 | 48,113 | 2,131 |
| 36f04a4ed0ad1d9b | 387 | 152,181 | 2,034 |
| f22a76fcb967ee59 | 3,872 | 937,797 | 17,239 |
| b58eb3ca6ee46427 | 512 | 15,152 | 150,057 |
| afeea48bbb9913ad, f607780aa8e502d0 | 0 | 0 | 0 (nothing to do) |

Our runs repeat exactly, so the rest is a difference of input. NOT shown why. Likely: the game updates moving bottom levels in place while we build them new, so near-equal hits fall differently; for `b58e…` also results that are appended, where one more or less moves all after it.

**Instance masks the programs trace with** (constant in the program): 0x80 and 0x40 (`0873`), 0xA0 (`1782`, `a1b2`, `afee`, `e8c9`), 0x58 and 0xFF (`3592`, `b58e`), 0x48 and 0x58 (`36f0`), 0xDA and 0xFF (`f22a`), 0xD5 (`32ed`), 0x40 (`f607`), 0xC0 (`559d`), 0x10 (`afee`, `e8c9`). Masks of the instances: 0x10, 0x20, 0x40, 0x60, 0x80, few 1 to 8.

### Section 78, timing: tracing itself is cheap. **CORRECTION to sections 60 and 72** (`L4_TIME=1`)
Best of 6, ms for the captured dispatch (one of possibly several a frame):

| program | groups | as the run | bottom / top / both "fast to trace" | nothing to hit | all instances merged |
|---|---|---|---|---|---|
| f22a… (probe rays) | 3,872 | 0.174 | 0.174 / 0.174 / 0.174 | 0.094 | 0.177 |
| b58e… | 512 | 0.111 | 0.110 / 0.109 / 0.109 | 0.022 | 0.334 |
| 36f0… | 387 | 0.079 | 0.080 / 0.073 / 0.078 | 0.020 | 0.124 |
| e8c9… | 1,068 | 0.070 | 0.069 / 0.069 / 0.069 | 0.032 | 0.078 |
| 3592… | 40 | 0.044 | 0.045 / 0.039 / 0.038 | 0.010 | 0.094 |
| a1b2…, 1782…, 6d7f… | 98 to 348 | 0.020 to 0.027 | the same | 0.009 to 0.011 | 0.021 to 0.039 |

- These eight together: about 0.54 ms. In the game, per program (`local/recordings/progcost-native-day-hash.txt`, TIMES=2): the 13 tracing programs together have about 83 of 2,962 ms, **under 3 % of the GPU time, about 1 ms a frame**.
- The "rays about 10 ms" of section 60 was the time of whole encoders that START with a ray program, with everything after it in them. It is NOT the cost of tracing. The table there says so in its heading; the sums drawn from it here and in section 72 did not.
- So no change to structures or rays can win more than about 1 ms. Build options: nothing. Merging instances: slower (up to 3 times).
- Where the time is, same table: CS_Gather_Classified_8 `0184869d6e47e5fa` 7.9 %, hit shading (CS_RaytracingResolve, 187 variants) 22 % there but 2.2 ms a frame when not timed one by one, MetalFX 10 %, structure builds 4.4 %, CS_ShadowRenderTiledCascades 3.9 %, CS_Gather_Classified_10 2.1 %, then many under 1.5 %.

## 79. Read for the seams layer (23 Dec): dispatch and draw functions, their opening, the records of indirect calls [C, read in code; the marked ones checked live]
- **Indirect dispatch** 0x14248CA90 (graphics) and 0x140094360 (async): arguments are the context, a buffer of sga and a byte offset. The function passes the list the object at buffer +0x20 and the offset, plus the dword at buffer +0x14 when the word at buffer +0x10 has a bit of 0x2040 (the buffer is then a part of a larger one). One record, no count buffer. Checked live against the host's ExecuteIndirect for 3.8 million calls (run seams21).
- **The opening every dispatch and draw function shares**: (1) open a list when the context has none (0x140188430 on context +0x12780; async 0x142474A90 on +0x12300); (2) graphics only: the dirty word at context +0x20 is spread through a 16-byte mask in the image and OR-ed into the two words at +0x12520, then cleared; (3) when the merged word has a bit of 0x30000000000 and the pointer at +0x122C0 is set, that function is called (context, the word, +0x122C8) with the counter at [+0x12198] raised by 0x4000000 around it; (4) the flush when the (compute or graphics) dirty word is not zero; (5) compute on the graphics context: when the merged word has a bit of 0x700000F0FF those bits are set in +0x12520 again (the compute flush overwrote graphics state on the list); (6) the list call. The async indirect dispatch makes one more call (0x144DA6190 on +0x12300) before step 3.
- **Draws leave out the call while no pipeline was set**: every draw function tests context +0x32148 (the pipeline state set on the list last, written by both flushes) and returns without the list call when it is zero. Checked live: 3 such calls in run seams22, the host saw no draw for them.
- **Draw functions**: 0x140274750 (context, index count, first index, base vertex): one instance. 0x14248CE00 (context, index count, instance count, first index, base vertex). 0x14555E640 (context, x): mesh threadgroups (x, 1, 1). First instance is always 0. Checked live (run seams22).
- **The flush of a draw's arguments** 0x140032130 has the compute flush's shape with places of its own: program at context +0x12328, four table banks, root buffers read at +0xDA40 and written at +0xDA80, constants at +0x47A48; in the program the parameter bytes at +0x50.., buffer runs at +0x58..+0x5B, constants at +0x56/+0x57. Checked live (36,801 draws equal against the host's root arguments).
- **The list object has an inline path**: where the list's write pointer (+0x18) is below a limit (+0x28 or +0x30), the game writes a command token itself instead of calling the list. WinMac keeps that path closed.
- **The five indirect signatures** are made in one function (around 0x142479440), in this order, into five neighbouring globals: draw (record of 16 bytes), indexed draw (20), the console's dispatch (type 0x69, 12), dispatch (12), mesh (type 10, 12). The two indirect draw functions of a pair are the same code and differ only in which of these globals they read.
- **The host's heap start is not the game's global**: the game adds a global to every table it allocates; the word the host counts its table places from is another one (found live in run seams13, 0x10000 apart). The layer takes the host's word with each field.

## 80. The compute flush and the dispatch function, read in full for the seams layer (24 Dec) [C, read in code; live checks named]
Addresses of this build, for the reader only (the layer finds everything by shape and witness).
- **Async dispatch** 0x14013E340 (context, x, y, z): (1) list = context +0x12348; when 0, `list_open` 0x142474A90 on context +0x12300. (2) changed = the qword at context +0x20. When it has a bit of 0x30000000000 and the pointer at +0x122C0 is set: the dword counter at [+0x12198] is raised by 0x4000000 (locked), the pointer is called (context, changed, [+0x122C8]), the counter is lowered again, changed is read again. When the bits are set and there is no pointer, the flush runs at once. (3) the flush 0x14248C6B0 when changed is not 0. (4) the list's Dispatch (slot 14).
- **Async compute flush** 0x14248C6B0 (context), in this order:
  1. program = [context +0x10]; pipeline = [program +0x120]. When [context +0x31CC8] differs: stored there; 32 bytes of the pipeline object (+0x10) are copied into the list object (+0x544); SetPipelineState (slot 25).
  2. root signature = [program +0x118]. When [context +0x31CD0] differs: SetComputeRootSignature (slot 33); stored; the byte at context +0x24 gets the bits 0x70 (bits 36 to 38 of the changed word: every root buffer and the constants go again).
  3. 0x144DA6190 on context +0x12300: when the count at block +0x1B1A0 is not 0, the gathered barrier records go to the list (slot 0x490/8) and the count is cleared.
  4. For each of four banks (the counter runs 0x63A0..0x63A4, used as a biased index into several arrays): parameter = byte [program + bank +0x108], 0xFF none. With `(changed >> bank) & 0x1011` not 0, or no table kept yet for the bank: the table is the one at [context + 8*counter - 0x20] when that is set ("prepared" by other code), else a new one: 0x14248CA60 (list block, &out, the word at layout +8) hands it out, `table_fill` (context, layout, table) fills it, and the qword at 0x1475E73B0 is added. It is stored at [context + 8*counter] and SetComputeRootDescriptorTable (slot 35) is called. Otherwise, with bit 17 of changed, the kept table is sent again.
  5. Bit 36: every root buffer read (count byte program +0x111, first parameter +0x110, addresses at context +0xDAC0), slot 43. Bit 37: every one written (+0x113, +0x112, context +0xDB00), slot 45. Bit 38: the constants (count +0x10F, parameter +0x10E, words at context +0x47120), slot 39, from word 0.
  6. changed = 0.
- **The graphics kind** differs: the dispatch function 0x140056A20 first spreads the word at +0x20 into the two words at +0x12520 (section 79) and tests the second (+0x12528, the compute one) for the callback and the flush; after the flush, when the merged word has a bit of 0x700000F0FF, those bits are set in +0x12520. Its flush 0x14248C2A0 leaves the pipeline alone when `[program +0x50] & 0x300000000000000 == 0x200000000000000`; after SetPipelineState it sets [context +0x123B0] = 0 and [context +0x12520] = 0x3FFFFFDFFFF (all graphics state goes again); it skips the banks when the dword at program +0x108 is -1 (no bank has a parameter); its barrier function is 0x144E34010 and its table function 0x142484AA0.
- **WinMac** has no function at slot 33 (it takes the root signature from the pipeline); one was added that only keeps the call for the layer's check.
- Where the list's write pointer (+0x18) is below its limit (+0x30 here) the game writes command tokens itself; WinMac keeps that path closed, and the layer's own function has no such path.

## 81. More read for the seams layer (24 Dec) [C, read in code]
- **Counts in a record (`dispatch_indirect_a`).** Async 0x140094360: after the list is open it calls the barrier function 0x144DA6190 at once, then the callback test and the flush as in section 80, then ExecuteIndirect (slot 61) with the command signature at 0x1475E75E8, one record, the buffer object at buffer +0x20 and the offset (plus the dword at buffer +0x14 when the word at +0x10 has a bit of 0x2040). Graphics 0x14248CA90: no barrier call of its own, the spread and the mark of section 80, signature at 0x1475E75F0. Live (run seams28): both as the layer's own code, 3.2 million dispatches.
- **The barrier function** (async 0x144DA6190, graphics 0x144E34010, block = context + list block): nothing when the dword at block +0x1B1A0 is 0; else the list (block +0x48, opened if none) gets the groups (slot 146: count, block +0xA0), then the qword at +0x1B1B0 and the 16 bytes at +0x1B1A0 are cleared.
- **`draw_a`** 0x1400BFA70 (context, vertex count, instance count, first vertex): the primitive byte at context +0x1237D decides. 6 (a polygon): an indexed draw with the game's own index list, 3n - 6 indices; 0x13 (quads): 6n >> 2 indices; both with base vertex = first vertex. Else DrawInstanced. Live equal (run seams25).
- **Records in the shared buffer** (`draw_mesh_indirect_b`, `draw_indirect_b`, `draw_indexed_indirect_b`: context, address): the record's buffer is the object at 0x1475DF108 and its offset the address minus the qword at 0x1475DF140.
- **`draw_flush`** 0x140032520 (context, changed), in this order; each part writes a cache of its own in the context:
  1. primitive byte +0x1237D against +0x123FD: IASetPrimitiveTopology (slot 20), 6 and 0x13 sent as 4.
  2. dword +0x12380 against +0x12400 (low byte, and bits 8..23): slot 126 with the low byte and two values from the shifted fields (shading rate and its two combiners).
  3. Pipeline. With an object at +0x12330 that differs from +0x123B0: its D3D12 pipeline is at object +0x38 (a spin wait on a byte of the object while +0x126E2 is set); the root signature comes from the bound program (+0x12328) +0x80. With none, and a bit of 0x80FD0000 changed: a key is built on the stack from the program pair (+0x12320, swapped), +0x12378, +0x1236E, +0x1236C, +0x1237A & 0x7F, a class of the primitive, and nine bytes at +0x12410, and 0x140B5A5D0 (key, byte +0x126E2) gives the record; pipeline at record +0x38, root signature at [record +8] +0x80. Then the 32 list bytes and SetPipelineState (slot 25), SetGraphicsRootSignature (slot 34), changed |= 0x700000F0FF | 0xF01 (and 0x200000, with +0x123E0 = -1, when +0x12360 is not -1); then slot 75 with bit 6 of the byte at [program +0x10] +0x55 when it differs from the byte at +0x47A88.
  4. bit 24: the index buffer (slot 47) from the buffer at +0x12638 (address at +0x38, size = dword +8 times the low 12 bits of the word at +0xC, format 0x2A when that is 4 else 0x39), or none.
  5. bit 29: vertex buffers (slot 48, from slot 0): count at +0x12530, buffers at +0x12420, a packed (stride, offset) qword each at +0x12538.
  6. bit 25: the stencil reference +0x12368 (slot 24), kept at +0x123E8.
  7. bit 21: the qword +0x12360 against +0x123E0: slot 142.
  8. bit 26: the blend factor at +0x12310 (slot 23), kept at +0x12390.
  9. bits 0x500000: the targets (count +0x1268C, views at +0x12640, depth at +0x12680 with a byte at +0x12688). For every target the game's state tracker is brought up to date inline (per-subresource stamps in the table at 0x14A943AC0, functions 0x144DBD6C0, 0x144DBD700, 0x144DBE170, 0x144DBE210), about 500 instructions; then the barrier function, then OMSetRenderTargets (slot 50) under bit 22, the word +0x1236E kept at +0x123EE.
  10. bits 0x40500000: slot 70 with two floats (depth bounds), kept at +0x123F0.
  11. bits 0x18000000: scissor rectangles (slot 22), kept at +0x123D0; bit 27: viewports (slot 21), kept at +0x123B8.
  12. the barrier function; then, with a bit of 0x700000F0FF, `draw_flush_arguments` 0x140032130 (context, changed): the compute flush's banks, root buffers and constants with the draw's slots (36, 44, 46, 40), program at +0x12328, counts at program +0x56..0x5B.
