<!-- Reading of the Metal, MetalFX and QuartzCore headers of SDK 27.3 by a Sonnet agent, 24 Dec 2026.
Checked against the headers by the lead session: 1, 3 (unbacked reads, copy rules), 4, 6, 7, 9, the limit in 5,
allocator and residency traps, signalDrawable. The rest is the agent's reading: open the header before use.
Short list by module, and what is used when: docs/graphics-layer/hardware.md. Line numbers are those of SDK 27.3. -->
# What the Metal SDK 27.3 gives the layer

"Header" = what the header says. "Ours" = my conclusion, not measured, not run. No speed gain is claimed.
Families are from the Feature Set Tables of 23 Oct 2026; "not stated" = the tables do not list it.
Metal headers are in Metal.framework/Headers unless named otherwise.

## Findings, most useful first

### 1. Three kinds of barrier, with a cache option
`MTL4CommandEncoder.h:134` `barrierAfterQueueStages:beforeStages:visibilityOptions:`, `:219` `barrierAfterStages:beforeQueueStages:`, `:241` `barrierAfterEncoderStages:beforeEncoderStages:`, options `:16-33`. macOS 26, Apple7.
- Header: the first waits for earlier encoders, the second makes later encoders wait, the third works inside one pass. Options: `None` (order only, no cache flush), `Device`, `ResourceAlias` (for aliased addresses).
- Ours: barrier tracking maps to these three. Put the consumer barrier near the reader (header advice, :54).
- Trap: a barrier orders work, not other barriers (:63-66). Two barriers that share a stage do not chain unless work of that stage lies between them.

### 2. Residency sets, including the drawable's
`MTL4CommandQueue.h:318` `addResidencySet:`, `MTL4CommandBuffer.h:144` `useResidencySet:`, `MTLResidencySet.h:70` `requestResidency`, `:136` `commit`; `QuartzCore CAMetalLayer.h:171` `residencySet`. macOS 15 (layer set: 26), Apple6.
- Header: at most 32 per queue. Adds and removes wait for `commit`. The layer keeps its own set up to date; the app must not change it, and must take a new one if `device` changes.
- Ours: one long-lived set per heap group on the queue; the layer's set added once when we present ourselves.

### 3. Placement sparse mapping is a queue operation
`MTL4CommandQueue.h:368` `updateTextureMappings:`, `:406` `updateBufferMappings:`, `:389`/`:427` `copy...Mappings...`; `MTLDevice.h:1505` `newBufferWithLength:options:placementSparsePageSize:`; `MTLTexture.h:263` `placementSparsePageSize`; `MTLHeap.h:112` `maxCompatiblePlacementSparsePageSize`; `MTLDevice.h:1252` `supportsPlacementSparse` (macOS 26.4). Otherwise macOS 26, Apple8.
- Header: maps tiles of a placement heap into buffers and textures; a copy call moves mappings between resources. Unbacked buffer reads give 0 and writes are dropped (`MTLResource.h:208-218`).
- Ours: tiled resources and shared memory without a translator; streaming can move mips by copying mappings, not data.
- Traps: barrier against `MTLStageResourceState` (:359). Heap page size at least the resource's (:355). `nil` heap only to unmap. Copy needs equal page sizes, and both resources must not use the same tiles at once (:376-379). Mip tail has its own region rule (:109-110).

### 4. Placement heaps alias by overlap
`MTLHeap.h:235` `newBufferWithLength:options:offset:`, `:249` `newTextureWithDescriptor:offset:`, `:112`; sizes from `MTLDevice.h:664/671`. macOS 10.15, Apple2.
- Header: resources whose ranges overlap are aliased, with no further call. Offset out of bounds or misaligned is undefined. Heaps are untracked by default (`MTLResource.h:148-150`).
- Ours: matches D3D12 placed resources. Every switch between aliases needs our barrier with `ResourceAlias`.

### 5. Texture view pool as the descriptor heap
`MTLTextureViewPool.h:43` `setTextureView:descriptor:atIndex:`, `:60` `setTextureViewFromBuffer:descriptor:offset:bytesPerRow:atIndex:`; `MTLResourceViewPool.h:37` `baseResourceID`, `:56` `copyResourceViewsFromPool:`. macOS 26, Apple7; 256 million entries from Apple9.
- Header: a pool holds light views in numbered slots; each write returns the view's resource ID; ranges can be copied between pools.
- Ours: slot number = game descriptor index, and a descriptor copy becomes one pool copy. Whether IDs are base + index must be tested; use the returned ID until then.

### 6. Argument tables are snapshotted per draw and dispatch
`MTL4ArgumentTable.h:27-50`, `:69` `setAddress:atIndex:`; `MTL4ComputeCommandEncoder.h:661`; `MTL4RenderCommandEncoder.h:624`. macOS 26, Apple7.
- Header: contents are captured when a draw, dispatch or execute is encoded. Maximum 31 buffers, 128 textures, 16 samplers. A bind index at or above the descriptor's maximum is an error.
- Ours: one table per encoding thread can be rewritten between the thousands of dispatches. Keep the maxima small; `supportAttributeStrides` only if needed.

### 7. Store actions can be decided late; defaults discard
`MTL4RenderCommandEncoder.h:237/244/250` `setColorStoreAction:atIndex:` and depth, stencil; `MTLRenderPass.h:121-133`. macOS 26 (Metal 4 calls), families not stated (tables: deferred store action Apple2).
- Header: the store action can be set on the open encoder (not to `Unknown`). Load and store default to `DontCare` "unless specified by a creation or init method". Store action *options* do nothing on Apple silicon (:47-50).
- Ours: decide Store or DontCare at end of pass, when we know more. Whether a Metal 4 pass may start with `Unknown` is not stated. Always set both actions explicitly.

### 8. Colour attachment mapping needs all three switches
`MTL4RenderCommandEncoder.h:75` `setColorAttachmentMap:`, `MTL4RenderPass.h:126` `supportColorAttachmentMapping`, `MTL4RenderPipeline.h:32-40,225` `colorAttachmentMappingState`; ICB: `MTLIndirectCommandBuffer.h:166`. macOS 26, Apple7.
- Header: maps shader output indices to the pass's attachments. Pipelines default to `Identity`; they must be built `Inherited` to follow the encoder's map.
- Ours: needed if neighbouring passes are joined. Decide at pipeline build time.

### 9. One render pass from several threads
`MTL4RenderCommandEncoder.h:38-53`, rules `:25-36`. macOS 26, family not stated (Metal 4).
- Header: suspending/resuming encoders form one pass. All must be in one `commit:count:` array, first only suspends, last only resumes, no compute, blit, AS or ML encoding between.
- Ours: fits one list per pass; large G-buffer passes can be split later. Each part needs its own allocator.

### 10. Pipelines with state left open, plus archives (when we own pipelines)
`MTL4PipelineState.h:66` `MTL4BlendStateUnspecialized`, `MTLPixelFormat.h:345`, `MTLRenderPipeline.h:50,62,76`, `MTL4Compiler.h:213` `newRenderPipelineStateBySpecialization...`, `:75` `lookupArchives`, `MTL4PipelineDataSetSerializer.h:76`. macOS 26, Apple7.
- Header: pixel format, write mask and blend can be left open and filled in later without a full build. Only open fields change; a specialized state cannot be specialized again. The serializer writes archives that later compiles can search.
- Ours: fewer compiles for the same shader with different targets. Check GPU cost against a full build.

### 11. GPU-written counts
`MTL4RenderCommandEncoder.h:446,487` indirect draws, `:590` `drawMeshThreadgroupsWithIndirectBuffer:`, `:507/535` `executeCommandsInBuffer:`; `MTL4ComputeCommandEncoder.h:109,118,163`; `MTLIndirectCommandBuffer.h:67-103`. macOS 26; mesh records Apple9; raster and depth state inside an ICB Apple10.
- Header: arguments and the ICB execution range are given as GPU addresses, 4-byte aligned. ICB `inherit...` state flags default to true. Index reads past `indexBufferLength` still run, with `vertex_id` = `baseVertex`.
- Ours: one record per call is direct. A multi-draw with a GPU count needs an ICB or a loop. Check the past-the-end index rule against what the game expects from D3D12.

### 12. MetalFX in Metal 4 command buffers
`MetalFX MTLFXTemporalScaler.h:137` `newTemporalScalerWithDevice:compiler:`, `:75` `requiresSynchronousInitialization`, `:102/113` motion-vector flags (27), `:244-266` offsets (27), `:375` `fence`; `MTLFXFrameInterpolator.h:82` `requiresPrevColorTexture` (27), `:99`, `:307/314` matrices (27), `:362` `outputTexture`. Temporal Apple7, interpolation Apple5.
- Header: scalers encode into our command buffer; `fence` synchronizes untracked resources. The default creation returns fast and runs a slower upscaler until compiling ends. Interpolator output must be private.
- Ours: give each effect a fence and update/wait it in the neighbouring passes. Set synchronous initialization for benchmarks. New only against what docs/graphics-layer/hardware.md lists: interpolator history can be kept internally, and it takes camera matrices.

### 13. Presenting ourselves
`MTL4CommandQueue.h:308` `waitForDrawable:`, `:294` `signalDrawable:`; `CAMetalLayer.h:108` `maximumDrawableCount`, `:152` `allowsNextDrawableTimeout`; `MTLDrawable.h:45` `addPresentedHandler:`; `CAMetalDisplayLink.h` (macOS 14). Family not stated.
- Header: wait before committing work on the drawable; signal after committing it; then present. 2 or 3 drawables. `nextDrawable` blocks up to 1 s, then nil.
- Ours: `presentedTime` gives the real on-screen time, useful to check frame-generation pacing.

### 14. MTLIO for streaming
`MTLIOCommandBuffer.h:56` `loadBuffer:`, `:67` `loadTexture:`, `:100` `tryCancel`, `:139` `signalEvent:`; `MTLIOCommandQueue.h:144` `priority`, `:158` `maxCommandsInFlight`; `MTLDevice.h:1057,1091`. macOS 13/14, Apple2.
- Header: loads files straight into buffers and textures, optionally compressed (`MTLIOCompressor.h:40`), with priorities and shared events.
- Ours: a later replacement for streaming uploads. Loading into sparse textures is not mentioned either way.

### 15. Per-pass GPU time
`MTL4CommandBuffer.h:174` `writeTimestampIntoHeap:`, `:208` `resolveCounterHeap:`, `MTL4RenderCommandEncoder.h:648`, `MTL4Counters.h:40-49`; `MTL4CommitFeedback.h:37-40`; `MTLDevice.h:1543` `queryTimestampFrequency`. macOS 26, Apple7; 32 heaps per process.
- Header: timestamps into a heap; commit feedback gives errors and GPU start/end. `Precise` may split encoders. Resolve runs in the Blit stage.
- Ours: use `Relaxed` in normal runs so measuring does not change the passes.

## Traps for a recorder
Barriers
- `None` visibility does not flush caches (`MTL4CommandEncoder.h:21-22`); aliases need `ResourceAlias` (:27-32).
- Queue barriers are not for order inside a pass (:55, :241). Encoder barriers may name only stages this encoder can encode (:230-233).
- Fence update and wait must be on the same queue (:275).
- Counter resolve needs a Blit-stage barrier before the result is read (`MTL4CommandBuffer.h:188-196`).
Lifetimes and allocators
- One command buffer per allocator at a time (`MTL4CommandBuffer.h:59`). After `endCommandBuffer` the allocator may take another (:63), but `reset` only when the GPU has finished all of them (`MTL4CommandAllocator.h:49`).
- `beginCommandBufferWithAllocator:` drops earlier `useResidencySet:` calls (`MTL4CommandBuffer.h:66-68`).
- Shared storage is coherent only at command buffer boundaries (`MTLResource.h:119-121`).
Residency and indirect
- Indirect records and index buffers must be resident (`MTL4ComputeCommandEncoder.h:99`, render encoder comments above :446/:487), and pipelines named inside an ICB too (`:124`).
- ICB pipelines must be built with `supportIndirectCommandBuffers` (`MTL4RenderPipeline.h:228`, `MTL4ComputePipeline.h:61`).
Sparse, presenting, textures
- Barrier `MTLStageResourceState` after mapping updates (`MTL4CommandQueue.h:92, 359`).
- `signalDrawable:` once, before any present call; command buffers committed after it may not run before the present (:282-291).
- A drawable copied to or from needs `framebufferOnly` = NO (`MTL4ComputeCommandEncoder.h:178-188`, `CAMetalLayer.h:80-87`).
- `minLOD`: a read below `floor(minLOD)` returns the out-of-bounds value (`MTLTexture.h:587-595`).
- Lossy compression excludes PixelFormatView, ShaderWrite, ShaderAtomic (`MTLTexture.h:242`); `allowGPUOptimizedContents = NO` also drops lossless (:244).
- Visibility result offset is a multiple of 8 (`MTL4RenderCommandEncoder.h:227`); accumulation across passes must be asked for (`MTLRenderPass.h:57-64`).

## docs/graphics-layer/hardware.md against headers and tables
- "A barrier inside a render pass cannot wait for the fragment stage (note 3)": note 3 names only `MTLRenderCommandEncoder.memoryBarrier(...)` (the Metal 3 calls). It says nothing about Metal 4 `barrierAfterEncoderStages:`, and `MTL4RenderCommandEncoder.h` / `MTL4CommandEncoder.h` state no such limit. Keep the rule as caution, but it is not proven for Metal 4. The note covers Apple3 to Apple11.
- View pool "also of a buffer": true, but through `setTextureViewFromBuffer:` (`MTLTextureViewPool.h:60`), not the method named there.
- Nothing else found that contradicts it.

## Not read, not settled
- Skipped: MetalPerformanceShaders and Graph; shading language headers.
- Index: all Metal, MetalFX and QuartzCore lines were gone through in a shortened form (declarations cut at 110 characters; pixel formats and non-Metal QuartzCore classes only skimmed). Header comments were read only for what is reported. Ray tracing, tensor and ML parts were not checked in the headers.
- Tables: per-pixel-format pages barely read.
- Not stated in what I read: whether Metal 4 command buffers retain resources (assume not until proven); whether dispatches in one compute encoder can overlap without a barrier (assume they can); which stage a barrier must name to cover indirect-argument reads; what a texture needs to get universal compression (Apple10; the headers do not mention it); whether a view pool entry needs its parent texture resident; the MetalFX fence stages in Metal 4.
