# What ray tracing will need of the layer

Notes, no code yet (moved from `graphics-layer/src/resources/ray_tracing.rs`, 24 Dec 2026).

What ray tracing will need from the layer: a written list, no code yet. Function names are
those of `crate::sga`.

How each line is known: (code) read in the game's code in the one build there is (this
file's author read `ray_build`, `ray_copy`, `ray_rehydrate`, the image's import table and
the three functions that ask for sizes; the rest is docs/graphics-interface/layer-spec.md section 53); (host)
what WinMac does today, read in its source or its log (sections 60, 62, 73);
(runs) seen in recorded runs (sections 60, 78); (open) not known. Nothing here has been
compared by this layer in the running game.

# What there is, and what there is not

- The game has no ray pipeline, no table of hit programs and no dispatch of rays. It traces
  in compute programs that walk the structures themselves; they are started by the ordinary
  `dispatch`, `dispatch_indirect_a` and their async twins. (code: no sga function records
  anything else; runs: the big ray programs are all indirect dispatches)
- So "tables" and "dispatches" need nothing new in the reading of sga. What a tracing
  program needs beyond any other dispatch is in its arguments (below).
- The structures are the console's own format, made by a builder object of the console
  (not through the game's list). Metal cannot read them. (code, host)
- **The builder is a second border beside the list.** It is a library of the console
  (`XboxBvhBuilder.dll`) that the game imports by name; the import table of the image
  names the functions. The game makes one builder object when it starts its device and
  hands it to every call. What it imports: make and unmake the object; sizes for inputs;
  build a batch on a list; copy one structure on a list; rehydrate a batch on a list; a
  switch for the width of the builder's sort keys, turned on and off around builds and
  around one of the size questions. Whoever stands at those imports is the builder: today
  the host. (code)

# Structures

1. **The game's structure object** (one per structure). `ray_build` reads from it: the
   scratch bytes a build and an update need (two neighbouring 64-bit words, chosen by the
   mode); the description of the inputs (16 bytes: kind, options, count, layout; then an
   address: of geometry descriptions for a bottom level, of instance records for a top
   level); in the options the bit "may be compacted"; the buffer of sga that is the
   structure's own, into which its compacted size is copied. Places: to be witnessed in
   `ray_build`. (code)
2. **Where a structure is**: the game owns the memory and names a structure only by its
   address, to the builder and to programs. A layer on Metal needs a table from those
   addresses to Metal structures, which lets go of a replaced one only when the queue has
   passed the work that may still use it. (host)
3. **How large a structure is**: the game sizes the memory by what the builder's size
   function says: for a set of inputs, three 64-bit sizes (the structure, the scratch of a
   build, the scratch of an update). (code)
   - Who asks: three functions of the game, none of them in sga and none through a list.
     One makes the structure object of (1) and keeps the scratch sizes in it, where
     `ray_build` reads them; one asks for a bottom level from the game's own geometry
     records; one asks for a top level from a count of instances. All three pass no
     stored stream. (code)
   - Who answers: the function standing at that import, so no seam of sga can. Today the
     host stands there: beside the console's library it lets the library answer; with the
     library left out it answers the sizes of the Metal structure it would build. (host)
   - For a builder of ours the answer is therefore a function at the import, the layer's
     or still the host's. Metal structures live outside the game's memory, so the numbers
     only steer how much memory the game sets aside and what `ray_build` hands on as
     scratch. Which numbers are best is a decision, not a reading. (open)
4. **Bottom levels**: geometry in the console's packed formats (indices in blocks of
   7-bit offsets, vertices as 8 bytes of scaled integers with a 32-byte header before the
   vertex address; a bit of the stride swaps two corners). They have to be unpacked before
   Metal can build from them. Per geometry: solid or see-through. (host; layout facts from
   WinMac's source, section 73)
5. **Top levels**: the console's 64-byte instance record: transform (rows first), id, mask,
   contribution, option bits, the address of a bottom level. An instance that names
   nothing must keep its number. Options seen: 0, 1 (no culling), 4, 8 (every triangle to
   the program), 9; the option 8 instances are right as the game sets them. (host, runs)
6. **Structures from disk**: the game loads a structure the console's tools built ahead
   and asks the builder, through `ray_rehydrate`, to make it live at a target address.
   - What is handed over per structure: the address the stored bytes are at, for the GPU
     and for the CPU; the target address; and the same description of inputs a build gets
     (kind, options, count, and the address of the geometry descriptions or instance
     records), taken from the structure object of (1). (code)
   - The stored bytes are the console's own format. Their header holds two 64-bit words
     whose difference is where the stream starts (a fixed start when the second is the
     larger), and the stream has a mark in its fourth byte; `ray_rehydrate` passes over a
     structure without the mark. Nothing else of the format was read. (code)
   - The host does not read the stored bytes: it builds a Metal structure from the inputs
     of the description, as for a full build, and answers success. (host)
   - So a layer needs no reader of the stored format, as long as the geometry the inputs
     name is in memory when the call comes. That it always is, was not read in the code
     and has to be seen in the running game. (open)

# Builds

The methods `build_ray_structure`, `copy_ray_structure` and `rehydrate_ray_structure` only
take the context out of the interface object and go on, through a short entry that turns
it into its list block, to the three functions; each kind of context has its own three.

- `ray_build` / `async_ray_build` (list block, structure objects[], target addresses[],
  modes[] of one byte each, count, scratch start, scratch byte count, bottom level?). (code)
  - mode 0 builds; mode 1 updates the target in place.
  - Scratch: each structure gets the running sum of the scratch bytes before it, each
    rounded up to 256.
  - Bottom levels: a barrier "everything written" first; batches of at most 16; when the
    scratch space is used up the batch is sent, one more such barrier follows and the
    scratch space starts again from its beginning. A full build of a structure that may be
    compacted asks for its compacted size: the sizes land in one buffer of the game and
    are then copied, eight bytes each, into every structure's own buffer, between two
    state changes of that buffer (this copy does not go through `copy`).
  - Top levels: built without updates and without sizes, the scratch size is not checked,
    one barrier after; the game switches between two places of its own for them.
  - After every batch the list may be split, as after any large command (the methods
    `is_list_large` and `split_list`): a build is a pass boundary for the layer.
- `ray_copy` / `async_ray_copy` (list block, source addresses[], target addresses[],
  count): one compacting copy per pair, one barrier at the end. Compaction is a later step
  of its own: the size has to have come back first. (code)
- `ray_rehydrate` / `async_ray_rehydrate` (list block, addresses of the stored
  structures[], target addresses[], structure objects[], count): entries with a null
  address or without the mark in their stream are passed over; batches of 16, the list
  may be split after each; one barrier at the end if anything was sent. (code)
- Per frame in a street scene: 5 top levels built again (the largest of 4,342 and 1,557
  instances), about 60 bottom levels updated. (runs)

# Dispatches that trace

- Read from sga as any dispatch (`crate::pass::bound::BoundDispatchState`).
- A tracing program is handed its structures by address in its arguments. Those words are
  the host's today, part of `PassHost::stage_arguments`; they become the layer's when the
  table of structures (2) is. (host)
- The translated programs use ray queries in place of the game's own walk; that belongs to
  the shaders, not to this layer. (host)
- Masks are constants of the programs and of the instance records; nothing to read. (runs)

# Order

- A build must stand before the dispatches of its frame that trace, and the barriers the
  three functions send are the game's word for that. For a list of ours: the closing
  barrier waits for the stages that trace, which are dispatches only in this game.
- Builds between two of the game's barriers may run side by side; across one they may
  not (the scratch space is used again).

# What has to be written

1. Witnesses and a reader for the structure object (1), and typed values for what the
   three functions ask, as `super::copy` has for copies.
2. In `seams_metal4`: builds, updates, compacting copies and the reading back of sizes in
   the list format, with a bounded GPU test.
3. From the host, until they are ours: the unpacking of geometry (4), the instance
   records (5), the table of structures (2) with its rule for letting go.
4. A function at the builder's size import, or the decision to leave it the host's (3).
   For structures from disk (6): the same typed value and build as for a full build, once
   the running game has shown the geometry is there.

# To prove live

- Every argument list above: against what the host saw arrive at its builder for the same
  call (count, addresses, modes, scratch addresses, per batch).
- The scratch rule: the scratch address of every structure against the host's.
- The compacted sizes: the eight bytes in each structure's own buffer after the frame.
- Structures from disk: for every structure `ray_rehydrate` hands on, whether the host
  could build from its inputs (the host counts what a build refuses), and its arguments
  against what arrived at the host's stand-in for the builder.
- Sizes: the three numbers per question against the host's answer, if the layer answers.
