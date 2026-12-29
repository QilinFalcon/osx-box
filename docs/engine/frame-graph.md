# Frame graph

**Correction, 2026-12-23:** ray tracing was OFF in these captures (WinMac default stand-in lighting, `RAYS=0`). In a later capture with the same
settings all 1,256 CS_RaytracingResolve dispatches over two frames were empty. So the 28.5% share below is not real shading cost: it is mostly
the overhead of timing each empty dispatch alone. Every other share is distorted by the same effect. Do not rank work by this table.
A capture with ray tracing on is needed for how the game behaves as shipped.

Two street frames recorded 2026-12-23 at the console interface: `frames/street-1.txt`, `street-2.txt` (raw), `street-1-passes.txt` (pass list).
Settings: 1280x720 output, 736x416 rendering, async compute off (WinMac default on Mac).
Rerun: `node frames/graph.js <capture> <log> -v`. [C] confirmed in the capture, [L] likely.

## One frame (street-1)
204 command lists (1 not captured), 109 render passes with 6,025 draw calls (indirect included), 2,118 dispatches, 3,065 barrier records. [C]

## GPU time by group
24 five-second reports of gameplay, about 640 frames. The timers split the work so each shader is measured alone. That roughly doubles
GPU time per frame (about 136 ms, against 65-70 ms normally) and inflates groups made of many small dispatches. Use the shares as a ranking only.

| Share | Group |
|---|---|
| 28.5% | Material resolve (CS_RaytracingResolve, CS_DummyResolve) |
| 23.5% | Render passes, about two thirds of it in the 736x416 passes |
| 9.1% | Other compute |
| 7.4% | Compute the timer did not list |
| 7.2% | Neural network (matrix operations) |
| 5.8% | Meshlet culling |
| 5.7% | Ray tracing: tracing, probes, irradiance cache, bins |
| 5.5% | Clouds, fog, volumes |
| 2.6% | WinMac's own shaders |
| 2.5% | Skinning, hair, cloth |
| 1.2% | Shadow masks |
| 0.9% | Particles |

Groups are made by shader name, so the edges are approximate.

## Material resolve
- 633 dispatches a frame from only 17 shaders, in three blocks (irradiance cache, screen probes, reflections/transparency [L]). [C]
- Every one is indirect with max 1. Arguments sit 32 bytes apart in buffers of about 361 entries, so it is one dispatch per material bin. [L]
- Only 2 barriers a frame inside the whole group: the dispatches do not wait on each other. [C]
- With ray tracing off, all of them are empty (0 groups). With it on: not measured yet.

## Empty indirect commands (street, rays off, two frames)
- 7,600 of 11,962 indirect commands were empty (64%), read from the argument buffers when the GPU work finished. [C]
- PS_DeferredTextured draws: 2,274 of 3,404 empty. Meshlet cascade shadow draws: 586 of 748. The culling shaders zero them; the CPU still records them.
- Vehicle livery draws: 222 of 222 empty in this view.

## Ray tracing
- Tracing runs in compute: CS_RaytraceVBuffer_*, CS_RaytraceShadows_Mixed, CS_ScreenProbes_TraceRays_*. [C]
- Every list method called in the run is accounted for and none is a separate ray dispatch. [C for this run]

## Unread outputs
- Only 4 textures were written with no later read seen in either frame. The game wastes little; savings must come from doing work smaller or less often. [C]

## Interface
- The HUD draws into its own 3840x2160 target whatever the output size: 20 draws. Small cost here. [C]

## Pass markers matched to shaders
Shaders that follow each marker in its list. The first five are shown.

| Marker | Shaders | First ones |
|---|---|---|
| 65555136 | 14 | CS_FormulaOperation, CS_ClampOperation, CS_ZeroOperation, CS_GatherOperation, CS_SliceCopyTechnique |
| 80677909 | 3 | CS_GenerateShaderBinOffsets, CS_ClearShaderBinCoordCounts, CS_IrradianceCache_GenerateShaderBins |
| 29a5ee15 | 4 | CS_Emit_AppendClearCountBuffer, CS_DefragHeap_ProcessFreeRequests, CS_DefragHeap_ComputeRelocations, CS_RelocateVfxStartIndexLocation |
| fb6d2b63 | 0 | (none before the next marker) |
| 7d7134f2 | 12 | CS_BatchCullInitArgs, CS_BatchCullMeshlets, CS_BatchCullPreSkinnedMeshlets, PS_DeferredTextured, PS_Cable_Deferred |
| 7ed12bea | 9 | PS_DeferredTextured, CS_BatchCullInitArgs, CS_BatchCullMeshlets, CS_BatchCullPreSkinnedMeshlets, PS_PropFoliageDeferredTo_GBuffer |
| d6a800af | 1 | PS_DeferredTexturedStdNC |
| 265bd524 | 1 | PS_DeferredTextured |
| 47d250e2 | 5 | CS_BatchCullInitArgs, CS_BatchCullMeshlets, CS_BatchCullPreSkinnedMeshlets, PS_DeferredTextured, PS_TexturedDeferred |
| 6e1d6e96 | 5 | CS_BatchCullInitArgs, CS_BatchCullMeshlets, CS_BatchCullPreSkinnedMeshlets, PS_TexturedDeferred, PS_DeferredTextured |
| d45947ab | 6 | CS_BatchCullInitArgs, CS_BatchCullMeshlets, CS_BatchCullPreSkinnedMeshlets, PS_TexturedDeferred, PS_DeferredTextured |
| 1064448b | 7 | CS_ClearEyeCapFlagBuffer, CS_2GBufFixupAndClearTemp, PS_DeferredTextured_AlphaClip, PS_DeferredTextured, PS_Textured_deferred |
| 6a5d7011 | 4 | CS_ResetTiles, CS_DepthProcessingHBO, CS_InitDepthPyramid3x4, CS_DepthPyramid4 |
| 4f975521 | 11 | CS_BatchCullInitArgs, CS_BatchCullMeshlets_ParaboloidShadows, CS_BatchCullPreSkinnedMeshlets_ParaboloidShadows, MS_VS_CascadeShadows_draw, MS_VS_CascadeShadows_drawskinned |
| 06fb43ea | 13 | CS_BatchCullInitArgs, CS_BatchCullMeshlets_ParaboloidShadows, CS_BatchCullPreSkinnedMeshlets_ParaboloidShadows, MS_VS_CascadeShadows_draw, MS_VS_CascadeShadows_drawskinned |
| f43b1e6a | 12 | CS_BatchCullInitArgs, CS_BatchCullMeshlets_ParaboloidShadows, CS_BatchCullPreSkinnedMeshlets_ParaboloidShadows, MS_VS_CascadeShadows_draw, MS_VS_CascadeShadows_drawskinned |
| 07504498 | 10 | CS_BatchCullInitArgs, CS_BatchCullMeshlets_ParaboloidShadows, CS_BatchCullPreSkinnedMeshlets_ParaboloidShadows, MS_VS_CascadeShadows_draw, MS_VS_CascadeShadows_drawskinned |
| 143b9230 | 0 | (none before the next marker) |
| d4b09cdf | 66 | CS_ClassifyWeatheringTiles, CS_GenerateWeatheringIndirectArgs, PS_TiledWeathering_SpecialFeaturesEnabled_WEATHERING_TILETYPE_ID_DEFAULT, PS_TiledWeathering_SpecialFeaturesEnabled_WEATHERING_TILETYPE_ID_WET, PS_TiledWeathering_SpecialFeaturesEnabled_WEATHERING_TILETYPE_ID_UNDERWATER |
| 14734b8b | 21 | CS_InitFrameCompute, CS_EmitCounts_AddCountsFromAppend, CS_UpdateParticles, CS_Visibility, CS_Emit_AppendGenerateIndirectDispatchArgs |
| a728068f | 3 | CS_ScreenProbes_DownsampleDepthCoordMinMaxBuffer, CS_ScreenProbes_ActivateProbes, CS_ClearRayBins |
| 6bf8beec | 1 | CS_ScreenProbes_ActivateRays |
| 8369aa68 | 1 | CS_ScreenProbes_EvaluateRayRequests_RayBinning |
| 56b0d537 | 11 | CS_GenerateRayBinOffsets, CS_ClearRayCounts, CS_ScreenProbes_GenerateRayBins, CS_ClearShaderBins, CS_Tiling_Clear |
| e82421b7 | 1 | CS_RaytraceVBuffer_RayBinning_ShaderBinning_Mixed_WithFar |
| 0f16e0fc | 39 | CS_Primary_GatherVBuffer_WithFar, CS_LightMixer_ActivateIrradianceCache, CS_ScreenProbes_TraceRays_RayBinning_BVH_Mixed_ShaderBinning_WithFar, CS_ScreenSpaceBentConesCheckerboard, LightMixOutputCS_Scene_Lights |
| 1eb5d7d0 | 2 | CS_Alpha_Schedule, CS_Alpha_GenerateArgs |
| dc2c52fb | 15 | CS_GatherAlphaVBuffer_WithFar, CS_SkyRadianceCache_Camera_Gather, CS_ClearScatteringTransmittanceVolumes, CS_ClearFogVolumeGridTexture, CS_RaytraceShadows_Mixed |
| 5dc53c37 | 21 | CS_ShadowRenderTiledCascades, CS_ShadowRenderTiledMisc, CS_ShadowRenderTiledCascadesCB, CS_ShadowRenderTiledMiscCB, CS_ShadowRenderTiledCascadesAlpha |
| 5c94ea69 | 2 | CS_GenerateShaderBinOffsets, CS_ClearShaderBinCoordCounts |
| f781717b | 7 | CS_Primary_GenerateShaderBins, CS_IrradianceCache_ShadeVerify, CS_RaytracingResolve, CS_DummyResolve, CS_Primary_GatherCopy |
| 6e09c1aa | 6 | CS_Primary_Shade, CS_Primary_ShadeCopy, CS_Primary_EstimateProbeShadingChange, CS_Primary_PropagateProbeShadingSignal, CS_Primary_ConsumeProbeShadingSignal |
| 811755da | 6 | CS_Primary_SpatialFilter, CS_Primary_PrefilterAndIntegrateIrradianceSH, CS_GenerateShaderBinOffsets, CS_ClearShaderBinCoordCounts, CS_ScreenProbes_GenerateShaderBins |
| 2be0f391 | 2 | CS_GenerateShaderBinOffsets, CS_ClearShaderBinCoordCounts |
| 499b246b | 5 | CS_Alpha_GenerateShaderBins, CS_RaytracingResolve, CS_DummyResolve, CS_RayMiss, CS_ResolveScreenSpace |
| 0fb32528 | 3 | CS_RaytracingResolve, CS_DummyResolve, CS_ScreenProbe_RayMiss |
| fcdaef09 | 4 | CS_ScreenProbes_Inject, CS_ScreenProbes_RadianceSpatialFilter, CS_ScreenProbes_ResponsivenessSpatialFilter, CS_ScreenProbes_PrefilterRadianceMips |
| 0fd5f581 | 3 | CS_ShadeAlpha, CS_VarianceFilterAlpha, CS_SpatialFilterAlpha |
| 70f4058f | 3 | CS_FinalGather_0_1_1_0, CS_FinalGather_1_1_1_0, CS_ScreenSpaceBentCones_DisocclusionDilate |
| 7f8659b0 | 1 | CS_ScreenProbes_TemporalResolve_ReflectiveCaustics |
| c55e3905 | 2 | CS_SpatialFilter_Std, CS_SpatialFilter |
| 43e82c36 | 2 | CS_BilateralBlurTilingClear, CS_TemporalResolve2_Opaque_FrameStatistics |
| 3222c69c | 2 | CS_BilateralBlur, CS_UpdateHistory |
| ebb4df24 | 180 | TL_PS_PBR_MATERIAL_STANDARD, TL_PS_NoDir_PBR_MATERIAL_STANDARD, TL_PS_PBR_MATERIAL_STANDARD_WETNESS, TL_PS_NoDir_PBR_MATERIAL_STANDARD_WETNESS, TL_PS_PBR_MATERIAL_STANDARD_UNDERWATER |
| 2f3633ca | 1 | PS_FogVolumeProxy |
| 4f62ba02 | 2 | CS_RaytraceVBuffer_RayBinning_ShaderBinning_Mixed_WithFar, CS_DeferredFallbacksAlpha_SkyProbe |
| dc51ca51 | 73 | CS_SortRayTiles, CS_Gather_Classified_31, CS_Gather_Classified_30, CS_Gather_Classified_29, CS_Gather_Classified_28 |
| 408e4129 | 14 | CS_AccumulateLocalLightInscatteringVolume, CS_CombineVelocityTextures, CS_RaytraceShadows_Mixed, CS_ReconstructRaymarchClassifiedFull, CS_ReconstructRaymarchClassifiedNoAlpha |
| b8b4f5dd | 1 | CS_TemporalResolve1_Alpha |
| ab728afb | 0 | (none before the next marker) |
| c5447aac | 1 | PS_CompositeNMB |
| 944fa9d9 | 1 | PS_Clear |
