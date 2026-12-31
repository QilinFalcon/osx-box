# The textures' own memory and bytes, and how the layer can make them

Read by an agent (B) on 2026-12-24 from the one build and WinMac's sources. Static reading unless it says a run showed it; section 3 is design, nothing of it is built.

## 1. The title's side

**Where the memory comes from.** `texture_create` takes the first case that fits (section 52):

| Kind | Memory | Who writes the bytes | What sga is told | Host today |
|---|---|---|---|---|
| On a ready resource | a ready host resource is given | GPU | starting state 0x116 | nothing to guess. Not the back buffers (docs/graphics-interface/present.md, third reading): no texture was made this way in seams202 |
| Plain memory for the CPU (usage exactly 0x100 or with 0x200, memory kind 1 or 2) | a committed buffer, linear size of all mips | CPU writes (kind 1) or reads (kind 2) | the copy function names both sides | none; C's `TextureMemory::PlainForTheCpu` reads it |
| Placed at once in given memory (flag 0x10 at +0x44) | caller's memory | GPU | states | identity by address |
| Only an address (no tracking id, readable, memory or pixels given) | caller's memory, no object until a view is asked | the loader, in place, in console tiled order | nothing at the write; the release is the only event | write watch on 64 KiB pages, else a sampled checksum; detile; upload |
| Own committed (flag 0x8): the back buffers, 2 in seams202 | its own allocation, with clear value | GPU | states, clear value | nothing to guess |
| Everything else (targets, depth) | given, or sga's allocator, then placed | GPU | states, clear value, overlap list | alias pool rebuilt from physical pages |

**Who writes bytes, and how.**
- **Through sga:** 0x1404F4210 copies rows into linear memory (rows aligned to 256), then records a texture copy. The GPU copy does the tiling, so the layer sees plain rows and needs no layout.
- **In place:** streamed levels are written by the loader into the given memory, already tiled. Layout flag 0x10 of the texture class gives the 64 KiB tiled mode, otherwise the 4 KiB one; levels lie smallest first. The tool `local/code-analysis/untile` proved this on 3,838 textures from disk (four looked at).
- **Open:** 0x145121690 maps a resource for the CPU at offsets from the console's layout library. Whether any caller writes tiled texels that way is not read.

**What the title says that the host guesses today.**

| Fact | Where sga has it | Host's stand-in |
|---|---|---|
| Which object a texture is | the texture object itself | a key of address plus shape (`resource::memory_key`) |
| Two textures share memory | overlap list at texture +0x30 (count +0x14, pointers +0x18) | physical pages under the alias pool, read from the memory emulation (`metal/poolheap.rs`) |
| A life ends | state 0x1C | nothing; "kept for the run" or evicted when unused |
| Old content is thrown away | barrier flag "discard" when the state before is 0x1C (not into 0x1D or 0x1E) | not used; section 5 notes the layer ignores discard |
| Best clear value | tracking record, after the per-list states | taken at the clear |
| The texture dies | `texture_release`: at once, or its record waits 2 or 4 frames in one of eight lists | a range is free "once nothing else holds its resource" |
| The CPU wrote bytes through a copy | the copy call | nothing to guess |
| The loader wrote bytes in place | not said to sga | write watch, checksum |

- **The hand-over of shared memory was compared in the running game.** Run standin4: 26,934 hand-overs equal, 0 different, then 1,296,265 done by our own code (section 30). This is the strongest fact here.
- **Memory given by the caller never passes sga's two memory functions** (README, "How the game gives memory back"). Who frees it is on the loader's side and not read.

## 2. The host's side

| What the host does | Where | Real need or stand-in |
|---|---|---|
| One Metal texture per texture memory, each title texture viewing it in its own format | `metal/texture.rs` | Need: the console allows format casts. The key by address is a stand-in for the object and its overlap list |
| Targets, depth and shader-written textures live on the GPU only | same | Need, and right |
| Detile from console layout into staging, then blit | `texture.rs`, `metal/texture.rs`, `mips.rs` | Need for in-place bytes: they are tiled on disk and Metal cannot read that |
| Change detection: read-only guards on 64 KiB pages with a fault handler; a sampled checksum for untracked memory | `watch.rs` (5,616 lines), `nmt_tex.rs` | Stand-in for copies through sga. Still needed for the loader's in-place writes, unless the loader's own calls are used (WinMac already detours three in `streamed.rs`) |
| Alias pool: placement heap packed from physical pages; rebuilt on a "frame reset" | `metal/poolheap.rs`, off unless `WINMAC_METAL_ALIAS_SHARE=1` | Stand-in: sga gives the overlap list and the end of life directly. By default every target has memory of its own |
| A writable twin for depth textures that compute also writes | `twin.rs` | D3D12 only; C's piece, not memory |
| Textures the GPU writes and the CPU reads back | `texback.rs`, off by default | Real need (shared memory on the console; the water case). Not for the first step |
| Its own missed-change shortcut | `metal/texture.rs` | Admitted there: a change the checksum misses is not uploaded |

## 3. The design of ours

**A texture made by the layer.**
- **Identity:** the sga texture object. The Metal texture is made at `texture_create` for kinds that have an object at once, and at the first view for address-only textures.
- **Memory:** by default a texture of its own. For a group that the overlap list says shares memory: one placement heap for the group, members at offsets, sizes from `heapTextureSizeAndAlignWithDescriptor`.
- **Aliasing:** the next owner starts with a barrier that waits for all earlier users of that memory. SGA-LAYER-SPEC section 62 already has the rule and a model test of 40,000 random lives.
- **Load and store:** state 0x1C gives store "don't care"; the discard flag gives load "don't care"; the clear value is known before the first clear.
- **Residency:** one residency set of the layer's textures, added to the queue once.
- **Placement sparse** (Metal 4, Apple8, asked with `supportsPlacementSparse`) is the fit for the console's tiled resources and remapped pages. Not for the first step.
- **Death:** `texture_release` and the delayed lists. The Metal texture goes when the record leaves its list and the last list of ours that named it has run.

**Smallest first kind: targets that only the GPU writes, with memory of their own.** I agree with your expectation. No bytes, no layout, no change detection; the title says everything needed. Sharing through a heap is the second step, since the host shares nothing by default either.

**Coexistence with the host.**
- One Metal texture, not two. The layer makes it and hands it to the host under the host's own key for that memory; the host adopts it instead of making its own. Host passes and ours then draw into the same object.
- This needs one small interface of ours ("a texture of the layer stands for this object") and one WinMac patch. ABI words only after asking you.
- The host's views stay the host's until C's views take over.

**Comparison before it is used.**
1. Facts: for every target, what we would make (format, size, mips, layers, samples, usage) against what the host made. The existing watch `pass_target_texture_facts` is already equal 152,485 times and different 0 in run seams90; it needs usage and storage added.
2. Lives: our made and released events against the host's making and eviction for the same key, counted, with no texture of ours in use.
3. Only then adopt ours, and the pass comparison that already runs judges the pictures.

## 4. What the streaming notes give as facts

Usable without touching streaming (all in binja, RENDER-PIPELINE section 21 and SGA-MAP section 10):
- **Two tiled modes**, chosen by layout flag 0x10 in the description function.
- **Level order** smallest first; class record layout (description, level offsets, sizes in pages).
- **Formats by count:** BC1 254,103, BC7 77,838, BC3 6,925, BC5 6,904, BC4 4,656, BC6H 1,025 records.
- **The address window:** the game converts CPU to GPU addresses itself with one base, size and target; 41 functions use it.
- **The untile is proven** on disk data and costs about 1/38 of the unpacking.
- **The functions WinMac replaces whole** for streamed textures (decide levels, release, swap in, build a view, set a view's first mip) are listed there. They are from WinMac's table, not traced in the image.

Not usable as fact: the path between the mip request and the file read (not traced), and anything measured on the M1.

## The pool of targets above sga (read in the code, 30 Dec)

- A pooled texture is made through `0x140CC2520` / `0x141647940` with a first word that packs two frame stages: low 16 bits = first stage, high 16 bits = last stage (for example `0x50004F`). 0 means not pooled; a global byte (`0x14A943A03`) turns pooling off altogether.
- `0x141DEFED0` makes the texture without memory and hangs a record on it: texture +0x30 is a chain of nodes (word 0 = next | kind in the low 3 bits). The node of kind 2 holds first stage at +8, last stage at +0xC, a "memory is set" byte at +0x10, the pool at +0x11, its index at +0x12, and after the layout a count at +0x14 with the textures it shares pages with from +0x18. A kind 2 node made for a texture outside the pool (`0x14146F230`) has stages 0 and 0xFFFFFFFF and pool 0xFF.
- The layout is `0x142473850` -> `0x142473E20`, one run per pool (pools at `0x1475EAE98`, 0x48 bytes each). It rounds every size up to 64 KiB, reserves addresses for the SUM of all textures (each texture has addresses of its own), then walks the stages from lowest to highest: a texture whose first stage is now takes free 64 KiB physical pages from a bitmap, one by one and in no order, and each is mapped at the texture's address with `XMemMapPhysicalPages` (`0x142474660`); after that the textures whose last stage is now give their pages back. So two textures with stages [a,b] and [c,d] share pages only when b < c or d < a.
- Then the memory is handed to sga: `0x14131A270(texture, {0, 0, address, size, 0})` -> texture create `0x14193DE10` with given memory. The size word is the texture's size rounded to 64 KiB.
- Last, for every texture the list of textures with a common physical page is written to its kind 2 node (`0x14146F230`); this is the list the barrier code moves to "end of life" when a new owner starts.
- What this means for the layer: the game's addresses say nothing about which bytes are shared. The layer reads the stages and lays the textures out itself by the same rule.

## Unproven
- How many textures take each branch of `texture_create` in play: no run counts it.
- Whether the overlap list is complete for every pair that shares pages. The hand-over comparison says the state rules hold; it does not show that the list matches the host's page view. A counted comparison of the two would settle it.
- Whether a GPU-only target is ever read by the CPU in place. WinMac's water case shows it happens for compute-written textures; such a texture must stay the host's until read-back is designed.
- Whether Metal lets a texture made by us be used by the host's encoders without further bridge state (residency, its retain lists): read in neither bridge.
- Everything in section 3 is design; no line of it is built or run.

## Added after comparing with C's reading (2026-12-24)

- Order: the view of a colour target made by us (C) comes before the texture object made by us, which needs such a view.
- The host attaches a target's whole texture, or a whole-texture view in another format. A texture of ours that the host adopts must therefore allow views in other formats (Metal's `pixelFormatView` usage); it belongs in the comparison of the facts.
- Depth targets stay out of the first kind until it is read whether the title writes depth from compute at all.

## When the host forgets a target and when it makes one again (C, read 24 Dec in winmac-recorder; nothing run)

All in `crates/winmac-gpu/src/metal/texture.rs` unless said.

- **The key** (`resource.rs`, `memory_key`): the title memory address, dimension, width, height, depth or layers, mips, samples, swizzle, the element size of the format, and whether it is depth. Not the format, and not the title's object. A new object of the game on the same memory with the same shape and element size gets the host texture that stands there, contents and all.
- **Made** lazily, at the first use of the memory (`texture_of`), at one place (`make_as`, the call `m.texture(args)` or a placement in the alias pool).
- **Forgotten at the game's release: no, for a target.** `Resource`'s drop (`resource.rs`) calls `forget_at` when the last resource leaves a memory; `forget_at` removes textures that are no targets and keeps targets ("a target is otherwise kept for good"). `resource_released` only notes the release, and only with `WINMAC_METAL_TARGET_EVICT`.
- **Let go later, only with `WINMAC_METAL_TARGET_EVICT`** (`evict_dead_targets`): a target whose resource was released (inside a frame reset's window, or at any time with `WINMAC_METAL_TARGET_EVICT_ANY`, which the comment says the launcher sets), that nothing looked up for 300 frames, at whose memory no texture of the title of its size stands, and that nothing but the table holds. Whether the launchers in use set the switch was not read.
- **Made again for the same key:**
  1. when a use needs usage the texture lacks (`needed & !t.usage` in `texture_of`): a new texture with the old usage and the new, the old one buried;
  2. when the texture belongs to a placement of the alias pool the title gave back (`of_old_pool`; the pool is off unless `WINMAC_METAL_ALIAS_SHARE=1`);
  3. for other levels (`refit`, `resize`, `WINMAC_METAL_TEX_VIEW_LEVELS`), which is for textures with bytes of the title, not read for targets;
  4. after an eviction as above.
- **Who holds the Metal object:** the host's `MetalTexture`, by its handle; a heap slot or a command list on its way holds the `Arc`, and the drop buries the handle (`memory::bury`) so that the object outlives the last command buffer that names it.

What follows for a texture of the layer that the host adopts:
- The host's keeping is by memory and ours by object. If a target is given back and another object of the same shape comes on its memory, the host goes on with the object it has; the layer must then not hand a second one, or must tell the host the first is gone. The compare step counts both: "for a memory the layer kept one for already", and what the host makes again for a description of ours.
- **Who lets go of an adopted texture:** the game's release ends the layer's hold, not the object. The object lives as long as the host's handle does, and the host keeps its handle past the last command buffer that names it, by its own means above. Lists of ours name a target by the host's handle and are kept by the host's service for lists (`keep_for_a_list`), so today the answer is the host's handle in every case. When the host is gone the layer needs the same of its own: a texture is released when the game has given it back and the last command buffer of ours that named it has completed. That is not built and belongs to the row of `keep_for_a_list`.

## The compare step (C, built 24 Dec, not run)

`graphics-layer/src/live/target_textures_of_the_layer.rs`, switch `target_textures_of_the_layer=compare`, with WinMac patch 0049 (no ABI change) and the seams `texture_create` and `texture_release`.

- The first kind: a colour target that only draws write (not "written by programs"), flat, one sample, a format of the table of colour targets, placed in memory given or taken by sga, sharing memory with no other texture. Everything else is counted by its reason and left out.
- For each the layer keeps the whole description it would make the Metal texture with, under the host's memory of the texture, and holds it against what the host is about to make for that memory, field by field.
- Sharers: the count of textures a texture shares memory with is read (four discovery rules on the function that builds a barrier) and counted for the kind; a sharing texture is not kept.
- **No Metal texture is made in the game in this step.** Making one needs a way to the native side, which is the bridge entry of the adoption step. The bytes row is therefore the bytes of the texels the kept descriptions name (the most at once, and now), with a cap of 1 GiB on that sum past which nothing more is kept. The making itself is in `graphics-layer/metal/native/metal4_target_textures.m` and is tried on the device by `gpu_pass` (one of every format, flat and as an array), which makes textures and does no GPU work.


## The format of a view programs write on a texture (C, read 25 Dec in the one build; nothing run)

- The maker is 0x141647460(view, texture, description). It builds the console's description of the view and hands it to the thin call 0x1416475F0 (device method +0x98) with the texture's host object (texture +0x20); the descriptor goes to view +0x18. Callers: 0x1416472E9, 0x14164782E, 0x142473BE4. The other callers of the thin call are the maker for buffers (0x145B54CED) and five calls in 0x1424791xx (not read; they look like the device's empty views).
- Of the description it reads: the format, a byte at +0x1A (0 means the texture's own, texture +0x3F); the plane, a byte at +0x18 (1 the first, 2 the stencil); the mip, a dword at +0x4; for a texture of layers the first layer and the count at +0xC (corrected 26 Dec: of layers, not a volume).
- **The game itself turns a depth format into a format of numbers for the written view:** 55 and 118 on plane 1 become 56 (16 bits, unsigned normalised); 40 and 20 on plane 1 become 41 (32-bit float); 20 and 118 on plane 2 become 62 (8-bit unsigned integer). Every other format passes as given.
- The view object keeps the descriptor, not the format. For a depth texture the format follows from the texture's own format and the plane; for others it is only in the description, so a layer of ours has to take it at this maker.
- So a program that writes a depth target of 16 bits writes numbers between 0 and 1 into the same memory the depth test reads. Metal has no such pair: a depth format takes no write of a program and cannot be seen as a colour format.

## Depth targets programs write: what the three programs do, and one design (C, 25 Dec; programs read in the console's code, nothing run by me, no code yet)

Which program writes which texture is from seams136 joined with the host's log. What each does is read from its console code (decoded with the host's decoder, outside git). What Metal allows is from its documentation, not tried.

**CS_DepthCopy (all 60 fills on format 55).** One read view, one written view, a sampler, four constants; groups of 16x16 threads, each thread a block of 2x2 texels, so a group covers 32x32. Per block: one gather of four texels at (even texel + 0.5) x (constant 0, constant 1), from layer (group z + constant 2); the four values stored unchanged to their four texels in layer (group z + constant 3). No compare with the old value, no offset in the plane, no arithmetic on the value; it never reads what it writes.
- It is an exact copy of texels when constants 0 and 1 are 1/width and 1/height of the source. Then it copies the rectangle from the origin, 32 x groups wide and high (cut at the target's edge), for as many layers as groups in z, with a layer offset at each end. With any other scale it resamples by nearest texels and is no copy.
- Not known: the constants in the running game, and whether the source is a depth target of ours or a texture of numbers. Two rows would say (source's format and extent beside the target's; constants 0 and 1 against the source's extent).
- Recognising it: the layer never sees a program's code, so only the name in the program's container (the game's own word, which the host reads today) or a hash of its bytes can tell. Nothing structural: one read view, one written view and four constants fit other programs too. A name would be the first knowledge of a program's content in the layer and would sit in the one marked place.

**CS_DepthUpscale (40 at 2304x1440, once a frame).** One read view, one written view, two constants (the target's width and height). Per texel inside that size: gather four texels of the smaller source at the same relative place, store the largest. It computes; it is no copy. It writes every texel of the stated size and reads nothing of the target.

**CS_MaterialTilesInitial, CS_GenerateMaterialMasks (118 at 1344x840).** Large programs with seven and eight written views each; both load from and store to views they write. Which of their views is the 118 texture, and on which plane, is not in the program: it is in the view (the maker's plane byte). Not known until a row at the maker says it. The states asked of this texture (0xf, 0x14) say passes write its stencil as an attachment too, and read views follow each fill.

**Design: one rule, no program recognised.** A written view on a depth texture is, for the layer, a texture of numbers in the format the game itself gives that view (56, 41 or 62, see above), which lives around the dispatch only. The depth texture stays the one texture.
1. Before the dispatch: the plane is copied out of the depth texture into it (texture to buffer, buffer to texture; Metal copies depth and stencil planes to and from buffers, and not between a depth and a colour texture directly).
2. The dispatch writes the texture of numbers.
3. After it: the same two copies back. All in the same list, in order.
Every copy is of the same bytes (16-bit to 16-bit, float to float, 8-bit to 8-bit), so it is exact, and it needs no draw, no pipeline and no shader of ours. Step 1 is needed because the layer cannot know that a program writes everything (the material programs read what they write; the copy writes part of a texture). It can be left out only where the game says the contents go (the rule for thrown-away contents, already planned).

**The three questions.**
1. DepthCopy as Metal's own copy from depth texture to depth texture: possible and exact under the condition above, and then both ends stay in one form with one copy in place of four. But it needs the name or a hash, and the constants read at the dispatch. Under the rule above it is already right without that, at four copies of at most a few megabytes, 60 times in the run. I would build the rule first and add this only if the name is accepted as knowledge.
2. 118: Metal has no 16-bit depth with stencil in one texture. Two textures of ours, each in its exact format (16-bit depth, 8-bit stencil), both usable as attachments of one pass and each read by shaders as itself, keep every copy exact; a combined 32-bit float depth would not. A plane "as a texture of numbers of its own" for good is not enough if passes test or write it as stencil (state 0x14 says they write it): Metal lets no program write a stencil format either, so the rule above applies to whichever plane the row names.
3. 40 at 2304x1440: neither. A depth pass in place of the dispatch needs the compute program translated into a fragment program, which is the part we do not own. A colour texture and one draw needs a shader, a pipeline and a pass of ours. The rule above is two copy commands each way and nothing else, about 13 MB through a buffer each frame. If that costs too much later, one draw can replace the copy back in that one place.

**Open before code:** the plane and format at the view's maker (a discovery rule there, which also gives the kind from what the game says and not from a count); the two rows for DepthCopy if the shortcut is wanted; whether the copies through a buffer hold for a layer of an array and for the stencil plane, in a short bounded GPU test (the coordinator's to run).

## Depth textures as textures of the layer: the page before code (C, 26 Dec; for step E3)

Sources, marked at each claim: [game] discovery and the one build; [run] a report or the host's log of a run, with its name; [header] this SDK's Metal headers; [tables] Apple's Metal feature set tables of 23 Oct 2026 and its page on texture views, read 24 Dec; [host] WinMac's source. Nothing here was tried on the GPU for this page; what was tried earlier is named.

### 1. Which formats and planes the game has, and how each is used

| sga's format of the texture | planes | met as | how many, shapes [run: host's log of seams190, "created writable depth twin"; seams128] |
|---|---|---|---|
| 53, 55 | depth of 16 bits | shadow maps and their copies | 312 the game lets programs write: 128 by 128 in 6 layers up to 2048 by 2048 (nine shapes; with 1, 3 or 6 layers) |
| 39, 40 | depth of floats | depth at the size of the picture | 1 the game lets programs write (2304 by 1440); others only drawn |
| 19, 20 | depth of floats and stencil | the scene's depth | 2 the game lets programs write (1344 by 840, 1344 by 864) |
| 118 | depth of 16 bits and stencil | one texture, 1344 by 840 | 1, programs write both planes |
| a depth of 24 bits | | not met | no line in the table |

Each pair of numbers is one layout: the depth format, and the format without a kind of number whose views read as depth [the console's published list; `translation/target_formats.rs`, WRITTEN DOWN].

The uses, each from the game's own words:
- **Drawn into and tested** as the depth target of a pass: the target view of the pass (`targets_set_depth`), with read-only bits for depth and for stencil of their own [game: discovery fields `target_view_depth_read_only_bit`, `target_view_stencil_read_only_bit`].
- **Read by a program as depth:** a read view on the texture; the view keeps the texture and the parts, not a format [game]. Of the 316, 42 were read by programs and never written by one [run: seams130 to 136].
- **Read by a program as stencil:** a read view on the second plane. That it happens: the states asked of the 118 texture say read views follow each fill [run: seams136]; how often, and for 19 and 20, is not counted.
- **Written by a program:** a written view on one plane. The game turns the format into numbers itself at the view's maker (`written_view_make`): 16 bits of depth to numbers of 16 bits, floats to floats, stencil to numbers of 8 bits [game: discovery; run seams140: 317 views made as numbers, 312 of them 55 to 56, none outside the rule]. 24 of the 316 were ever bound in a written view, each also a target of a pass [run: seams130 to 136]. Three kinds of program do it (a copy of depth, a scaling up, two material programs): above, "Depth targets programs write".
- **Cleared:** by the game's clear of a depth target, depth and stencil each or both [game: `clear`].
- **Copied by sga's copy functions** to or from a depth texture: not counted by anything so far. A row is owed before step 3 below.

So of the game's depth textures, those the game does **not** let programs write (35 in seams128) have three uses, and those it does (316) have four, though 24 are known to be written.

### 2. What Metal allows

- **One texture is drawn into, tested against and read by programs.** A depth format has "Filter", "MSAA", "Resolve" (and "Sparse") in the tables, in every Apple family from 7 on for `Depth16Unorm`; `Depth32Float` and `Depth32Float_Stencil8` have "Filter" from Apple9 on, which is this layer's floor [tables]. That a translated program reads such a texture where the game's read a depth as numbers is taken from the host's runs (it binds its depth texture itself for shadow maps and scene depth, with no copy [host: `twin.rs`]); no header says it, and a case with Metal's checking on is owed (step 1).
- **The stencil plane read by a program is a view of the same texture:** "Combined depth-stencil texture formats and the related format used to access the stencil from a shader" are one compatibility group [Apple's page on `newTextureViewWithPixelFormat:`]; here `Depth32Float_Stencil8` seen as `X32_Stencil8`. "Stencil texture views" are in every family [tables]. The texture needs the usage of a view in another format [header], which is what ours asks for where there is a stencil plane.
- **No program writes a depth or a stencil format.** No depth or stencil format has "Write" or "Color" in any family [tables]. And a depth format is in no compatibility group with a colour format: the groups are colour formats of equal bits, the two forms of a block format, and a combined format with its stencil view [the same page]. **So "one texture with views" holds for being drawn, being read as depth and being read as stencil, and does not hold for being written by a program.** That is the one use Metal 4 does not give, as Metal 3 did not.
- **Copies of a plane are exact and need no program:** a blit between a texture and a buffer takes one plane of a combined format (`MTLBlitOptionDepthFromDepthStencil`, `MTLBlitOptionStencilFromDepthStencil`, "but not both") [header]. The layer has this as one command (`Command::CopyTextureBoxAsBytes`; GPU cases `depth_plane_cases`, run with Metal's checking on).
- **A depth of 16 bits with stencil does not exist** [header: the formats are `Depth16Unorm`, `Depth32Float`, `Stencil8`, `Depth32Float_Stencil8`; the 24-bit pair is deprecated]. A pass may have a depth and a stencil attachment that are two textures ("Separate depth and stencil attachments", every family [tables]).
- **Metal 4's render pipeline descriptor names no depth or stencil format** [header: `MTL4RenderPipeline.h` has neither word; `MTLRenderPipeline.h` has both properties]. If the pipelines are made through it, a pipeline does not fix the format of the depth texture. The host makes them that way where its Metal 4 compiler is on, and falls back to Metal 3's descriptor, which it gives the depth and stencil format of the game's pipeline key, where that build fails or the compiler is off [host: `tools/macos/metal-bridge.sh`, the making of render and mesh pipelines; the launcher turns the compiler on for every macOS but 26, `play-main-mac.sh`]. Read in the source only: no log of a run was found that says which way its pipelines went, and how many fell back is not counted. So in our runs a pipeline of the host's names no depth format unless it fell back, and step 4 has to count the fallen-back ones before the 118 texture becomes two.

### 3. The form

**a. One texture for each depth texture of the game**, in Metal's format of the same layout, made when the game makes it and let go when the game gives it back, as the colour targets of the layer are (`live/target_textures_of_the_layer.rs`). Its uses:
- target of a pass: the texture;
- read view on the depth plane: the texture (its entry names the texture's own id, or a view of the levels and layers the game's view names);
- read view on the stencil plane: the `X32_Stencil8` view, made once with the view's record;
- no second form, no copy, no note of which form is newer.

**b. A written view on a plane** is the rule already decided ("Depth targets programs write", above): a texture of numbers in the format the game gives the view, the plane copied in before the dispatch and back after it, in the same list, in that order. With E.12 this gets its place:
- the entry is made where the view's record is made (the layer hears `written_view_make`; it is the one maker of such views in this build) and stands at the record's own slot;
- the texture of numbers is made at the first fill that copies that slot, not at the view's making: 317 such views are made and 24 textures were ever written, and all 316 at once are about 300 MiB (the sum of the shapes above), which is what the host's second forms cost today. Until then the slot holds a mark of its own kind;
- it is kept with the view and goes with it;
- at a fill that copies such a slot into the table of a dispatch, the layer records the copy in before that dispatch and the copy back after it. No state says which side is newer: the depth texture always is, outside those two copies. That costs copies where two dispatches follow each other on one view; it is counted (copies, bytes), not avoided by bookkeeping.
- The copy in is left out only where the game says the contents go (the rule for thrown-away contents).

**c. The 118 texture** is two textures of ours, a depth of 16 bits and a stencil of 8, attached to a pass as two attachments; each plane read and written as itself. A depth of floats with stencil in its place (the host's way) makes a number of 16 bits and the bytes of a float two things, and the host converts on every copy [host: `twin.rs`, "is_u16"]. This is the one place where "one texture" is two, and it is Metal's formats that decide it.

### 4. What disappears

With a and b for every depth texture a pass or a dispatch of the layer names:
- `Staged::a_depth_texture_awaits_a_copy`, `DepthTexturesInTwoForms::bring_depth_textures_up_to_date`, the file `coexistence/depth_textures_in_two_forms.rs`;
- the cut of a run of dispatches in front of the host's copy and the second staging behind it (`live/compute_pass.rs`);
- `DrawRefused::HostWorksOnDepthTexturesFirst` (a pass left to the game because a copy of the host's stood before it);
- `TargetKept` and `TargetTexture::kept` for depth (the host's note that a target was written, for its own two forms);
- `TextureNotMade::DepthWrittenByPrograms` and the refusal of the 316;
- the rows of the README's table that name these, and the row "an offer stands with less usage than the host asks" for depth.
In the host, once it draws nothing of its own into these textures: `twin.rs` whole, the copies it counts on its frame line, and the 316 second textures.
**Not before:** while the host stages the arguments of even one dispatch that writes a depth plane, it names its own second form there and needs its copies. So the order is E3's: the layer's own tables first.

### 4a. What of a, b and c is built (C, 26 Dec; unit tests and reading, nothing ran)

- **a is built for every depth texture but format 118.** `TextureNotMade::DepthWrittenByPrograms` and the refusal of the 316 are deleted: a depth target programs write is the same one depth texture as any other (`translation/target_textures.rs`, `depth_target_texture`).
- **Who gets a second form in the host, read in its source (WinMac at 97a38f2, not run):** it makes the second form of a depth texture only where a written view is made on it, at a clear through such a view, and at a change of state to or from "written by programs". A read view names the depth texture itself. So a depth target no program writes never has a second form there, and every reader of it gets the one texture, which is ours where the host adopted ours.
- **b is built as far as the copies.** `translation/written_depth_planes.rs` says what a written view shows (`plane_written`: the plane, the format of the numbers, the level, the layers), describes the texture of numbers, and gives the commands of the copy in and the copy back with their barriers. `live/written_depth_planes.rs` hears `written_view_make`, keeps by the view's record what it shows, makes the texture of numbers at the first dispatch and lets it go with the view or with the depth texture. The record of a view is read at the place the maker stores it (rule `written_view_record`, 0x18 in the one build).
- **b is called (26 Dec, unit tests and reading, nothing ran).** The textures of numbers are made by entry 56 of the layer's own library; the book of written planes is an owner of textures in the heap of views, so the slot of such a view and every copy of it show the texture of numbers from its making and nothing before and after; a dispatch asks `planes_of_a_dispatch` for the views in its tables, also in tables other code prepared, and records `copies_in` and `copies_back` around itself. The texture is made at the first dispatch, not at a fill. A draw that writes such a view is not covered. `graphics-layer/README.md`, "Written planes of depth around a dispatch".
- **c is not built.** Whether the 118 texture programs write is ever a pass's target was not settled by reading the game. Two textures with b's views on each is right in both cases, and b takes either plane from whoever keeps the pair (`texture_of_the_plane`). Missing, outside this module: a pass that attaches a second texture for the stencil (the layer's pass targets in `metal4`), pipelines made for the pair, and a book of target textures that keeps two for one of the game's. No GPU case exists for separate attachments of depth and stencil.

### 5. Compression and lossless storage

- A texture is stored lossless by default ("no loss of precision will occur") and a private one may be kept in a form of the GPU's own [header]. Nothing of that changes a value: the compares of this page stay exact.
- Lossy storage is not open to depth and stencil formats [tables, note 4 of the group], and it "cannot be combined with" a view in another format or a write by a program either [header]. Nothing to choose.
- What it costs is on the GPU's side and not ours to say: a plane copied out to a buffer and back may make the GPU give up its own form of that texture for a time. The two copies of b do exactly that on the 24 written textures. Not measured; if a profile of the whole shows it, the fix is a draw in place of the copy back in that one place, as said above for the scaling up. No performance work now.
- `allowGPUOptimizedContents` stays on; nothing of the layer reads a depth texture on the CPU except its checks, and those copy into a buffer on the GPU first.

### 6. Who else reads the depth texture while the host still draws

One rule carries all of them: **the texture is the layer's and the host is given it**, as it is given the colour targets today (`TargetTextureAdoption`: the host asks before it makes a texture the GPU writes and takes ours where the description is equal). Then every reader below holds the same object.
- **The host's own passes** (those the layer leaves to it): they attach the adopted texture. The description must be equal to what the host would make, and for depth it is except the usage [run: seams128, 16 of 35 equal, 19 differing in the usage alone]; the layer gives the texture where the host asks for exactly that usage on top (built, not run).
- **The host's own dispatches that write a depth plane** (programs it keeps, and every dispatch whose arguments it still stages): the host makes its second form beside the adopted texture and copies between the two as today [host: `twin.rs` keeps the second form by the depth texture]. That works only if the host knows when the layer wrote the texture; `TargetKept` is that note for passes. A dispatch of the layer's that copies a plane back writes the depth texture too and has to give the same note. **This is the coexistence cost of step 3 below, and it is why the 316 are the last step, not the first.**
- **The upscaler** is the layer's already (`UpscaleHost`), and takes the depth as a texture: Metal formats 252, 260 and a plain float were tried and accepted [GPU: `gpu_upscale`, 24 Dec]. A depth of 16 bits as its input was not tried. Which of the game's textures it is given (seams138: 1344 by 840, held by the host as 260) is one of two: the format 19 texture of that size, or the 118 one. Not known; it decides whether c touches the upscaler. A row at the upscaler's call says it.
- **Frame generation** takes a snapshot of colour, depth and motion at the upscale [host; `docs/engine/upscale.md`]. It is the host's and reads the texture it is handed there; with the adopted texture that is ours. Off in our runs.
- **Ray tracing** is off (`RAYS=0`) and comes last; it reads depth through views like any program.
- **The host's uploads and reads back for the CPU:** depth is on the GPU only [host]; none.

### 7. The proof, in steps that can each be driven

Exact means: the bytes of a plane read back and compared, or a pass's picture against the game's own pass by the check that stands (16,828 compared, 0 different in seams190).

| step | what becomes ours | compared exactly | by pictures only | needs |
|---|---|---|---|---|
| **0** counts, no change | rows: copies by sga's copy functions to or from a depth texture; read views on a stencil plane by format; which texture the upscaler's depth is; depth textures by format and by "written by programs" as today | - | - | one drive |
| **1** depth textures no program writes, read as depth | a: the 35 kind, adopted by the host, drawn into by passes of both and read by programs of both | every pass with such a target against the game's pass, depth plane too (the check reads the depth target back); a bounded GPU case, Metal's checking on: a depth texture of each of the three formats drawn into, then read by a compute program as numbers and the numbers held against the plane copied out as bytes | - | the offer with less usage (built, not run); the entry of a read view on a depth texture, which is E3's ordinary texture entry |
| **2** the stencil read by programs | the `X32_Stencil8` view and its entry | the same GPU case with a stencil written by a pass and read by a program as whole numbers, against the plane copied out | passes that read it | E3 |
| **3** written views | b: the texture of numbers, the two copies, the note to the host | after each such dispatch of ours, the plane of the depth texture read back against the host's second form of the same texture, which the host still writes in the compare mode (same program, same arguments): bytes equal, per format | the passes that test against it afterwards | E3; the host's word for "its second form of this texture" for the check only, deleted with the step |
| **4** the 118 texture as two | c | the two planes as in 3 | the passes that attach both | what point 2's last line says of the host's pipelines; the upscaler's answer of step 0 |
| **5** deletions | the list of point 4 | - | the gate's pictures | every depth texture a pass or dispatch of ours names is ours |

Step 3's compare has one honest limit: the three kinds of program are few, and a class is "held" by format and plane, not by program; a program that computes (the scaling up, the material programs) is the host's translation on both sides, so equal bytes show the copies and the order, which is what is ours.

### Built for steps 0 to 2 (C, 26 Dec; nothing of it run on the GPU or in the game by its writer)

- **The GPU case of steps 1 and 2** (`graphics-layer/metal/tests/depth_read_cases`, two cases of `gpu_pass`): a compute program whose entry declares a texture of floats reads, through an entry of a table that holds the texture's own id, a depth of 16 bits, a depth of floats and the depth plane of a depth of floats with stencil; a second program declared for whole numbers reads the stencil plane through the `X32_Stencil8` view's id. Each once after numbers went in as bytes (every texel another value) and once after a pass cleared and drew, the compute list behind the pass in the same command buffer with a barrier of the queue (fragment before dispatch). Held against the plane copied out as bytes: floats bit for bit, a depth of 16 bits by the number of 16 bits the float rounds back to, stencil as the number. The shader compiles with the offline compiler. If the read does not give the numbers, the form of point 3a falls and the page is to be written again from there.
- **Step 0** (`graphics-layer/src/live/depth_texture_counts.rs`, switch `depth_texture_counts`; `graphics-layer/README.md` has the rows and what the counts do not hear).
- **Step 1's adoption was already running** and the page above said "built, not run" of it: in seams190 the 35 depth targets no program writes were kept and all offers taken by the host (155 of 155 with the colour targets, 19 of them with the usage the layer leaves out), and the compared passes with a target of the layer's were 12,651 equal, 0 different [run: `local/recordings/seams190-first-named.final.seams`]. That row did not say which of them had the depth target ours; it has rows of its own now ("the depth target was a texture of the layer's making"). Passes of both sides draw into the adopted texture since then; what step 1 still lacks is the entry of a read view on it, which is E3's.
- **The upscaler and a depth of 16 bits:** `gpu_upscale` asks the device for a scaler with that depth format and prints the answer; no frame goes through it.

### seams200: step 0's rows, the GPU cases, and steps 3 and 4 after them (C, 26 Dec)

**The GPU cases ran** (the coordinator, Metal's checking on): `gpu_pass` whole with the two depth cases, 0. A program declared for floats reads all three depth formats through the texture's own id, and the stencil through the `X32_Stencil8` view. **Form 3a stands.** `gpu_upscale`: a scaler with a depth of 16 bits as input can be made (usage 1).

**The rows** [run: `local/recordings/seams200-all.final.seams`, a whole road; the upscaler ran 1,380 times, which is taken as the frames]. A row with "programs may write it" is a kind of its own, not a part of the row without:

| format | alive at the end: not written by programs / programs may write | dispatches with a written view on it | read views at fills (how many textures) |
|---|---|---|---|
| 118 | 1 / 1 | depth plane 2,760, stencil plane 1,380, in 2,760 dispatches: two a frame, one of them with both planes | the one programs write: depth 26,643, stencil 13,800; the other: depth 2,542, stencil 2,542 |
| 20 | 16 / 2 | none | both planes 109,606 (1 texture); depth 15,206, stencil 6,462 (4) |
| 40 | 2 / 1 | depth 1,380: one a frame | depth 132,640 (1) |
| 55 | 17 / 312 | depth 114 in the run | 3,680 (9); of those programs write 114 (29) |

- **Copies by sga's copy function:** 544, every one from the whole of a format 20 texture to the whole of another. No copy has a depth texture and anything else at its ends. With form 3a such a copy is Metal's copy between two textures of one format, both planes at once; nothing new.
- **The stencil read by programs** (step 2): of 118 (both textures) and of 20 (4 textures). So the `X32_Stencil8` view is needed for format 20 now, and the 118's stencil waits for step 4.
- **The upscaler's depth** is a format 20 texture of 1344 by 840, every time. **So form c does not touch the upscaler**, and the scaler for a depth of 16 bits is not needed.
- **Lower bounds:** 2,397,517 of 3,044,693 dispatches had a table other code prepared, whose views the count does not read. The rows of dispatches say what was seen, not all there is, until table objects are heard. "In a row" is 0 and says little for the same reason: a dispatch whose views are not read stands between.

**What form b costs a frame, from these rows.** A copy is one plane through a buffer, so two blit commands.

| texture | texels | a plane | dispatches a frame | copies a frame (in and back) | bytes moved a frame |
|---|---|---|---|---|---|
| 40, 2304 by 1440 | 3,317,760 | 13.3 MB | 1 | 2 | 26.5 MB |
| 118, 1344 by 840, depth | 1,128,960 | 2.26 MB | 2 | 4 | 9.0 MB |
| 118, stencil | | 1.13 MB | 1 | 2 | 2.3 MB |
| 55 | about 364,000 on average | 0.7 MB | 114 in the run | | nothing a frame |

(The row of bytes in the report, 18.4 GB, is 40 and 55 alone; 118 has no line in the table of formats. Texels: 9.29 x 10^9 = 4,140 planes of 118 + 1,380 of 40 + 114 of 55, to the texel.) **By bytes the format 40 texture is the dear one, more than twice the 118; by commands the 118 (six copies a frame against two).** Not the 312 of format 55: they are written 114 times in a drive.

**Does a copy fall away because the program writes the whole plane?**
- **Not by anything the layer hears.** The layer does not know a program's content, and the page keeps it so. What the programs do is known from reading them once: the scaling up (40) writes every texel of its size and reads nothing of the target, so its copy in is wasted, 13.3 MB a frame; the two material programs (118) load from views they write, so theirs is not, as far as that reading goes (which of their seven and eight views the 118 is was not in the program).
- **By what the game says:** the rule for thrown-away contents. Whether the game says "the contents go" of the format 40 texture before that dispatch is not counted. If it does, the copy in goes by the rule that stands, with no knowledge of the program. One row would say (the state asked for the view's parts before the dispatch, where sga has a word for "contents go").
- **Between two dispatches on one view** nothing is saved without the note the page refused, and the count cannot show such a pair yet.

**A better question for the 118, and it may end step 4.** There are two textures of format 118: one programs may write, one not. No copy joins them. If the one programs write is never the depth target of a pass, it is written and read by programs only: then it needs no depth format of Metal at all. It is **two textures of numbers for good** (16-bit numbers and 8-bit whole numbers, the formats the game itself gives its written views), written by programs directly and read directly. No copy in, no copy back, no second form, and no pass that attaches two textures of ours. The states seams136 saw asked of it (0xf, 0x14) were read as "passes write its stencil"; that was a reading of state numbers, not a pass seen. **A row decides it** and is built: "pass: its depth target is a depth texture of format F[, programs may write it]: depth written / not written, stencil written / not written[, read by shaders as well]", for every pass the check shadows (`depth_texture_counts`, one line in `shadowing_passes`). The same row says it of the format 40 texture and of the two of format 20 programs may write.

**Step 3, as it stands now.** In this order, each a class of its own in the compare of the table above (bytes of the plane against the host's second form):
1. The row of passes, in the next drive with the checks on. No code depends on its answer yet.
2. **A depth texture programs write that no pass has as its target** (the 118 one, if the row says so): textures of numbers for good. It leaves the rule of form b and joins the ordinary written views of E3; its read views are ordinary texture entries. Step 4 then keeps only the 118 texture programs do not write (below).
3. **The format 40 texture:** form b as written, two copies a frame of 13.3 MB each. The copy in falls away only if the game says the contents go. If a profile of the whole shows the cost later, the page's answer stands (one draw in place of the copy back in that one place); no performance work now.
4. **The 312 of format 55:** form b as written; 114 dispatches in a drive, so the texture of numbers is made at the first fill and almost never.
5. The note to the host (`TargetKept` for a dispatch that copies a plane back) as in point 6, while the host still stages a dispatch that writes a depth plane.

**Step 4, as it stands now.** The 118 texture programs do not write is the one a pass can have as its target (2,542 read views on each plane say programs read it; the row of passes says whether passes draw into it and with which planes written). For it form c stands: a depth of 16 bits and a stencil of 8, two attachments. What it still waits for:
- the row of passes (is it attached with the stencil written, or is one plane never written by a pass);
- the count of the host's pipelines that fell back to Metal 3's descriptor (they name a depth format);
- whether a pass of the host's may attach two textures of ours; if not, it waits until the host draws no pass with it.
The upscaler is out of it (above). `translation/depth_view_entries.rs` refuses format 118 with its number until then.

**Built for E3 (pure, tests only):** `graphics-layer/src/translation/depth_view_entries.rs`, `depth_texture_shown(parts, texture)`: the texture itself for the depth of the whole texture, else a view by levels, slices and plane, the stencil in the format Metal pairs with the texture's (`DepthPixelFormat::metal_number_of_its_stencil_view`); or a reason (format without a line, kind, samples, stencil of a format without one, parts outside). Written down there: a view that names both planes shows the depth (the 109,606 fills on one format 20 texture are such views). Not decided there: the type of texture the program declares (flat, array, cube), which the game says in the view's record and nothing reads yet; it is the same for every texture entry.

### Not known, and each decides something

- Whether a translated program may read a depth format where it declares a texture of numbers: yes, tried on the GPU with Metal's checking on (seams200's section).
- Copies through sga's copy functions with a depth texture at either end: counted, seams200 (544, format 20 to format 20, whole).
- How often the stencil plane is read by programs, and of which textures: counted, seams200 (118 and 20).
- Which texture the upscaler's depth is: a format 20 texture (seams200). A scaler with a depth of 16 bits can be made, and is not needed.
- **Answered 26 Dec for format 118, from reports that were already there:** the one 118 texture programs write is a pass's target. In seams133 to seams140 the report `states_asked_of_depth_targets` (deleted since) has one row for it: states asked 0x3, 0xf, 0x14, 0x1c; seen as the target of a pass (told at a pass's start for each of its targets), in a view programs read and in a view programs write; not seen cleared. So step 4 stands as written: two textures of ours attached to one pass, not textures of numbers for good. How many passes and whether they write depth or only test it is still the row of passes' to say. What follows is the question as it stood: Whether a pass ever has a depth texture programs write as its depth target, by format (the row of passes, built; next drive). It decides whether the written 118 texture is textures of numbers for good.
- Whether the game says "the contents go" before the dispatch that writes the format 40 texture (not counted).
- Whether the host's pipelines carry the depth format: read, point 2's last line. Not with its Metal 4 compiler on, which is the launcher's default here; yes for a pipeline that fell back to Metal 3's descriptor. How many do is not counted.
- Whether a pass of the host's may attach a depth texture in two textures of ours at all; if not, the 118 texture waits until the host draws no pass with it.
- What the copies of b cost the GPU's own storage of a depth texture (not measured; no performance work now).
