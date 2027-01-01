# Newer Metal and newer chips: what the layer uses, and when

The rule is in [`../GOAL.md`](../GOAL.md). Sources: Apple's Metal Feature Set Tables of 23 Oct 2026
(https://developer.apple.com/metal/Metal-Feature-Set-Tables.pdf) and the Metal headers of the
macOS 27.3 SDK. Read them again before writing for a feature; do not go by memory.

M4 is GPU family Apple9, M5 Apple10, M6 Apple11 (`supportsFamily` on the M6 here says Apple11).
"Helps" is an expectation from what the feature is for until a run has shown it.

## Now, with the module it belongs to (needed to be correct, or the plain way to do it)

| Feature | From | For |
|---|---|---|
| Argument tables, command allocators, barriers, residency sets | Metal 4, Apple7 | The layer is written on them |
| Mesh draws with counts from a record ("indirect mesh draw arguments") | Apple9 | sga's mesh draws whose counts the GPU writes. Every GPU the layer is built for has it, so the encoder asks nothing |
| Depth bounds test (`setDepthTestMinBound:maxBound:`) | Apple10 | sga sets depth bounds (SGA-LAYER-SPEC, slot 70). `seams-metal4` has the command (`PassCommand::SetDepthBounds`); the layer's native code asks the device (`seams_metal4_gpu_has_depth_bounds_test`: `supportsFamily:MTLGPUFamilyApple10`, the device has no query of its own for it) and the host passes the answer on to whoever records (`PassHost::the_gpu_tests_depth_bounds`). With the test `pass/render_run` sets the bounds the game asks for; without it (an M4) a pass with such a draw is refused by the layer and stays the game's, whose host tests none either: the same picture as before the layer, never a wrong one of ours |
| Load and store actions from sga's own states | all | A tile based GPU need not read or write a target that is cleared or not used again |
| Ray tracing in compute pipelines (`supportsRaytracing`) | Apple6 | The translated tracing programs shoot ray queries at the layer's top levels |
| Address-driven acceleration structure builds (the Metal 4 descriptors that take a `MTL4BufferRange`) | Metal 4, Apple9 | Every build of the layer: triangles, instance records and the count of instances are named by address, as the game names its own |
| Acceleration structures containing row-major matrices (`instanceTransformationMatrixLayout`) | Apple9 | The game's instance transforms are rows; no copy that turns them |
| Acceleration structure build options (`MTLAccelerationStructureUsagePreferFastIntersection`) | Apple9 | The game's own choice between a fast build and a fast trace |

## With resources and samplers

| Feature | From | For |
|---|---|---|
| Universal texture compression | Apple10 | Less memory traffic. Find out what a texture must be (storage, usage, views) to get it, and do not lose it by careless flags |
| Placement sparse textures and buffers (`supportsPlacementSparse`) | Apple8 | The console's tiled resources and memory shared by several resources |
| Texture view pools | Apple7 | Many views without an object for each |
| Sampler minimum and maximum, sampler LOD bias | Apple10 | The game's samplers as they are, without help from the shader |
| `MTLTexture.minLOD` | macOS 27 | Texture streaming: the finest level that is loaded |

## With the profile, once the layer is complete (each measured by itself)

| Feature | From | For |
|---|---|---|
| Memoryless targets, colour attachment mapping, tile shaders | Apple2 to Apple7 | Neighbouring passes joined into one, so that data stays on the chip |
| Indirect command buffers with raster and depth state | Apple10 | GPU driven drawing |
| Several threads encoding one pass (suspend and resume) | Metal 4 | CPU time of large passes |

## With shaders and ray tracing (later, on the user's word)

| Feature | From | For |
|---|---|---|
| 64-bit atomics | Apple9 | Shaders that need them |
| INF and NAN kept in interpolation, 32-bit denormals | Apple11 | Same results as on the console |
| Forward progress guarantees, `forwardProgressUsage` | Apple11, macOS 27 | Shaders that wait for one another |
| MetalFX denoised upscaling, intersection function buffers | Apple9 | Ray tracing, if the game comes to need them: the layer's module (`src/rays`) uses neither |

## Limits to keep in mind
Up to and including Apple11, a barrier inside a render pass cannot wait for the fragment stage or
name render targets (note 3 of the tables; it names the tile stage as well, and is worded for
Metal 3's `memoryBarrier`). Such an order needs a new pass. The Metal 4 header says nothing of it
(`barrierAfterEncoderStages:` only asks for stages the encoder can encode); Metal's validation on
the M6 does: the stages waited for are among vertex, object and mesh. `seams-metal4` cannot make
such a barrier (`PassBarrier::new` answers `EndThePassToWaitForFragmentWork`), its reader refuses
the words, and the native checker refuses them before anything is encoded.

What differs between the GPUs the layer is built for (the tables' limits by family). Nothing in
the layer checks these yet; a pass that goes beyond one is refused by Metal, not by us:

| Limit | M4 (Apple9) | M5, M6 (Apple10, Apple11) |
|---|---|---|
| Threadgroups of one mesh shader grid | 1,048,575 | 4,194,303 |
| Samples of a multisampled pass | 4 | 8 |
| Width and height of a 2D or cube texture | 16,384 | 32,768 |

The same on all of them and held by `seams-metal4`: 31 buffer bindings of an argument table, 8
colour targets. Sixteen viewports and scissor rectangles are possible from Apple5; a pass list
has one of each, which is all sga has shown so far.

A barrier orders work, not other barriers (`MTL4CommandEncoder.h:61`): two barriers chain through a
stage only if work ran in it between them. `translation/stage_barriers.rs` keeps to this.

The headers do not say that a Metal 4 command buffer keeps what it uses alive: whoever submits does.

## Looking something up
The SDK's headers are on this Mac and are not copied. `reverse-engineering/live-game/metal-sdk-index.js` makes a searchable
list of their declarations with the macOS version of each: `local/recordings/metal-sdk/all.tsv`, and
`new-26-27.tsv` for what macOS 26 and 27 added (not in git; made from SDK 27.3). It names header
and line: read the comment there before use. The shader language's own headers are in the Metal
toolchain (`xcrun metal -print-search-dirs`, below `include/metal`).

Read there so far:
- Ray structures: the native side asks `supportsRaytracing` and `supportsFamily:` for Apple9 and
  Metal 4 once (`seams_metal4_device_builds_ray_structures`) and makes nothing where one says no;
  a list that makes triangles is then refused. The four rows above are from Apple's feature
  tables; nothing of them has run on an M4 here.
- `setDepthTestMinBound:maxBound:`: off by default and at 0 and 1; both within 0 to 1, the least
  not above the most. It compares the depth the target holds ("stored depth"), not the
  fragment's. It is state of the encoder, so every pass starts with it off. The device has no
  property for it: `supportsFamily:MTLGPUFamilyApple10` is the question to ask.
- A scissor rectangle "needs to lie completely within the current render attachment"; one
  without width or height is taken, with and without validation, and draws no pixel while the
  vertex stage still runs (GPU test in `seams-metal4`).
- Index buffers: the address and the length are multiples of the index size (checked by the
  native side). `setAddress:attributeStride:atIndex:` needs an argument table made with
  `supportAttributeStrides`.
- Textures are losslessly compressed by default. `allowGPUOptimizedContents = NO` turns that off;
  lossy compression has to be asked for and is not wanted here.
- `MTLTextureViewPool.setTextureView:descriptor:atIndex:` makes a light view and gives its
  resource id (of a buffer: `setTextureViewFromBuffer:...`): a candidate for the game's descriptor heaps.
- Store actions can be chosen at the end of a pass (`setColorStoreAction:atIndex:` and for depth and
  stencil): what a target is needed for may be known only then.
- An argument table is copied at each draw or dispatch, so one can be changed between them.
- `CAMetalLayer.residencySet` (26): for presenting ourselves.
- MetalFX 27: motion vectors at output size or with jitter, and offsets into the textures for the
  temporal scaler; more inputs for frame interpolation.

The full reading, with header lines, traps and open questions: [`docs/graphics-layer/metal-findings.md`](docs/graphics-layer/metal-findings.md).

## Before the M3 (Apple7, Apple8)
Not what the layer is built for; it starts there since 27 Dec 2026. An M1 Max says (asked on the Mac itself):
Metal 4 and `supportsRaytracing` yes, Apple8 and Apple9 no, 64-bit atomics no. So the layer makes no ray
structures there and the programs that trace do not run (`rays = false` in the settings does the same
on any Mac). Mesh draws whose size the GPU writes work there, although Apple's tables give them from Apple9:
leaving them out took the roads, the car bodies and most buildings away (28 Dec 2026). Apple8 was not asked.
Open: what the light looks like without the rays.
