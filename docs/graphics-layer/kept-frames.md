# Kept frames (a design, not built)

Decided 24 Dec 2026: not built now, and no count of sizes. Every piece is held against the
host while it is taken over; kept frames would judge only the last step (order of submission
and present), and there Metal's own checking, the counts and the picture may be enough. It is
decided again when that step is in front of us and it is known what is really unproved.

Purpose: whole frames with WinMac's picture as the judge, usable after WinMac's graphics are
gone, drawn again by our native test host alone.

**What is kept, per frame**
1. The work in the order of submission, in the words the layer already writes for
   `seams-metal4` (passes, dispatches, copies, present). No second format for commands.
2. What the work reads, each thing once, named by a hash of its content, in one store shared
   by all kept frames: ranges of buffers, textures as they stood when the frame began,
   samplers. Argument tables are kept as entries (slot, name in the store), never as bytes:
   their bytes hold addresses and resource ids of the objects of the run that kept them.
3. Pipelines: per handle the Metal library of each stage (what the shader translation gave)
   and the description it was compiled with, in our words.
4. The judge: the presented picture in full, and a hash of every target a pass wrote. The
   hashes find the first pass that differs and hold only on the chip that kept them.
5. A hole for work the layer cannot write yet: marked, with the host's content of the targets
   after it kept in full.

**Size of a frame:** not known. The old keeps of single passes (326 passes, 14 GB, nothing
shared) are the only figure. The cost is textures: the tables are bindless, so a frame keeps
every texture its tables name. The first step, if this is built, is a count without writing.

**Where:** outside the repository, never under `binja` (`~/Downloads/gta6-ports/kept-frames/`,
a store and one folder a frame), with a budget on disk.

**Drawing it again without WinMac:** the test host (`metal4/native/test_host*`) loads one
frame in one process: makes buffers and textures from the store, moves addresses (the words
say which operand is an address), writes the tables from the entries, compiles the pipelines,
runs the lists on one queue in the kept order, compares per pass and at the end. It stops at
the first GPU error and refuses a frame larger than the device's working set.

**Pipelines:** Metal libraries and descriptions, compiled by our own `MTL4Compiler` when the
frame is drawn again. Not an archive of binaries (`MTL4PipelineDataSetSerializer`): binaries
are tied to the chip and the system's version, and an archive is asked by description anyway.
Libraries are what our own making of pipelines will use, so this is the later real path.

**Asked of WinMac while it exists** (for checks only): the libraries and description of a
pipeline handle; the content of a range of a buffer and of a texture at a moment; the
presented picture. **Where the code would stand:** the keeper among the checks, the reading of
the store in `seams-metal4`, the drawing in the native test host.
