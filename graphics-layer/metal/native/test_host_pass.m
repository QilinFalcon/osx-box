#import "test_host_pass.h"
#import "metal4_depth_stencil.h"
#import "metal4_pass_encoder.h"
#import "test_host_state.h"

static const MTLPixelFormat colourFormat = MTLPixelFormatRGBA8Unorm;
static const MTLPixelFormat unsignedColourFormat = MTLPixelFormatRGBA8Uint;
static const MTLPixelFormat depthAndStencilFormat = MTLPixelFormatDepth32Float_Stencil8;
enum { COLOUR_PIXEL_BYTE_COUNT = 4, DEPTH_AND_STENCIL_PIXEL_BYTE_COUNT = 8, DEPTH_PIXEL_BYTE_COUNT = 4 };
enum { OBJECT_PAYLOAD_BYTE_COUNT = 24, MOST_MESH_THREADGROUPS_OF_A_GRID = 4 };
static const MTLStages everyRenderStage = MTLStageVertex | MTLStageFragment | MTLStageObject | MTLStageMesh;

bool seamsTestMakePassState(SeamsTestHostState *state) {
    NSMutableArray<id<MTL4ArgumentTable>> *stageTables = [NSMutableArray new];
    for (NSUInteger stage = 0; stage < GRAPHICS_LAYER_RENDER_STAGE_COUNT; stage++) {
        MTL4ArgumentTableDescriptor *descriptor = [MTL4ArgumentTableDescriptor new];
        bool isVertexStage = stage == GRAPHICS_LAYER_RENDER_STAGE_VERTEX;
        bool readsGeometryPlaces = stage == GRAPHICS_LAYER_RENDER_STAGE_OBJECT || stage == GRAPHICS_LAYER_RENDER_STAGE_MESH;
        descriptor.maxBufferBindCount = isVertexStage         ? GRAPHICS_LAYER_TEST_VERTEX_TABLE_BUFFER_BINDING_COUNT
                                        : readsGeometryPlaces ? GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT_WITH_GEOMETRY
                                                              : GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT;
        descriptor.maxTextureBindCount = stage == GRAPHICS_LAYER_RENDER_STAGE_FRAGMENT ? GRAPHICS_LAYER_TEST_FRAGMENT_TABLE_TEXTURE_BINDING_COUNT : 0;
        descriptor.supportAttributeStrides = isVertexStage;
        id<MTL4ArgumentTable> table = [state.device newArgumentTableWithDescriptor:descriptor error:nil];
        if (!table) return false;
        [stageTables addObject:table];
    }
    state.stageTables = stageTables;
    state.textures = [NSMutableArray new];
    state.renderPipelines = [NSMutableArray new];
    state.depthStencilStates = [NSMutableArray new];
    state.passFence = [state.device newFence];
    id<MTLDevice> device = state.device;
    id<MTLResidencySet> residencySet = state.residencySet;
    state.passSteps = [[SeamsPassSteps alloc] initWithDevice:device
                                              memoryForSteps:^(size_t byteCount) {
                                                  id<MTLBuffer> memory = [device newBufferWithLength:byteCount options:MTLResourceStorageModeShared];
                                                  [residencySet addAllocation:memory];
                                                  [residencySet commit];
                                                  return (SeamsMemoryOfSteps){memory.contents, memory.gpuAddress};
                                              }];
    if (!seamsTestTakeMemory(state, GRAPHICS_LAYER_SAMPLE_COUNT_PLACES * sizeof(uint64_t))) return false;
    state.sampleCounts = [[SeamsSampleCounts alloc] initWithDevice:state.device];
    return state.passFence != nil && state.passSteps != nil && state.sampleCounts != nil;
}

uint64_t graphics_layer_test_host_texture(SeamsTestHost *host, const SeamsTestTexture *texture) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    static const MTLPixelFormat formats[] = {
        [GRAPHICS_LAYER_TEST_TEXTURE_COLOUR] = colourFormat,
        [GRAPHICS_LAYER_TEST_TEXTURE_DEPTH_AND_STENCIL] = depthAndStencilFormat,
        [GRAPHICS_LAYER_TEST_TEXTURE_DEPTH] = MTLPixelFormatDepth32Float,
        [GRAPHICS_LAYER_TEST_TEXTURE_UNSIGNED_COLOUR] = unsignedColourFormat,
        [GRAPHICS_LAYER_TEST_TEXTURE_WIDE_UNSIGNED] = MTLPixelFormatRGBA32Uint,
        [GRAPHICS_LAYER_TEST_TEXTURE_BLOCKS] = MTLPixelFormatBC3_RGBA,
        [GRAPHICS_LAYER_TEST_TEXTURE_DEPTH_OF_16_BITS] = MTLPixelFormatDepth16Unorm,
        [GRAPHICS_LAYER_TEST_TEXTURE_NUMBERS_OF_16_BITS] = MTLPixelFormatR16Unorm,
        [GRAPHICS_LAYER_TEST_TEXTURE_FLOATS] = MTLPixelFormatR32Float,
        [GRAPHICS_LAYER_TEST_TEXTURE_NUMBERS_OF_8_BITS] = MTLPixelFormatR8Uint,
    };
    static const uint64_t pixelByteCounts[] = {
        [GRAPHICS_LAYER_TEST_TEXTURE_COLOUR] = COLOUR_PIXEL_BYTE_COUNT,
        [GRAPHICS_LAYER_TEST_TEXTURE_DEPTH_AND_STENCIL] = DEPTH_AND_STENCIL_PIXEL_BYTE_COUNT,
        [GRAPHICS_LAYER_TEST_TEXTURE_DEPTH] = DEPTH_PIXEL_BYTE_COUNT,
        [GRAPHICS_LAYER_TEST_TEXTURE_UNSIGNED_COLOUR] = COLOUR_PIXEL_BYTE_COUNT,
        [GRAPHICS_LAYER_TEST_TEXTURE_WIDE_UNSIGNED] = 16,
        [GRAPHICS_LAYER_TEST_TEXTURE_BLOCKS] = 1,
        [GRAPHICS_LAYER_TEST_TEXTURE_DEPTH_OF_16_BITS] = 2,
        [GRAPHICS_LAYER_TEST_TEXTURE_NUMBERS_OF_16_BITS] = 2,
        [GRAPHICS_LAYER_TEST_TEXTURE_FLOATS] = 4,
        [GRAPHICS_LAYER_TEST_TEXTURE_NUMBERS_OF_8_BITS] = 1,
    };
    bool isMultisampled = texture->sampleCount > 1;
    if (texture->format > GRAPHICS_LAYER_TEST_TEXTURE_NUMBERS_OF_8_BITS || texture->sampleCount == 0 || (isMultisampled && texture->layerCount)) return 0;
    bool isOfBlocks = texture->format == GRAPHICS_LAYER_TEST_TEXTURE_BLOCKS;
    if (isOfBlocks && (texture->isRenderTarget || isMultisampled || !state.device.supportsBCTextureCompression)) return 0;
    uint64_t sampleCountOfAPixel = (uint64_t)MAX(texture->layerCount, 1u) * texture->sampleCount;
    uint64_t byteCount = (uint64_t)texture->width * texture->height * sampleCountOfAPixel * pixelByteCounts[texture->format];
    if (!seamsTestTakeMemory(state, byteCount)) return 0;

    MTLTextureDescriptor *descriptor = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:formats[texture->format]
                                                                                           width:texture->width
                                                                                          height:texture->height
                                                                                       mipmapped:NO];
    if (texture->layerCount) {
        descriptor.textureType = MTLTextureType2DArray;
        descriptor.arrayLength = texture->layerCount;
    } else if (isMultisampled) {
        descriptor.textureType = MTLTextureType2DMultisample;
        descriptor.sampleCount = texture->sampleCount;
    }
    // Only a colour texture and a wide one that are not multisampled are read back by the test.
    bool isOfAFormatReadBack = texture->format == GRAPHICS_LAYER_TEST_TEXTURE_COLOUR || texture->format == GRAPHICS_LAYER_TEST_TEXTURE_WIDE_UNSIGNED;
    bool isReadBack = isOfAFormatReadBack && !isMultisampled;
    descriptor.storageMode = isReadBack ? MTLStorageModeShared : MTLStorageModePrivate;
    descriptor.usage = (texture->isNotReadByShaders ? 0 : MTLTextureUsageShaderRead) |
                       (texture->isRenderTarget ? MTLTextureUsageRenderTarget : 0) |
                       (texture->isViewedInOtherFormats ? MTLTextureUsagePixelFormatView : 0);
    id<MTLTexture> made = [state.device newTextureWithDescriptor:descriptor];
    if (!made) return 0;
    [state.textures addObject:made];
    [state.residencySet addAllocation:made];
    [state.residencySet commit];
    return state.textures.count;
}

id<MTLTexture> seamsTestTexture(SeamsTestHostState *state, uint64_t handle) {
    if (handle == 0 || handle > state.textures.count) return nil;
    return state.textures[handle - 1];
}

uint64_t graphics_layer_test_host_id_for_programs(SeamsTestHost *host, uint64_t handle, bool ofItsStencilPlane) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    id<MTLTexture> read = seamsTestTexture(state, handle);
    if (read && ofItsStencilPlane) {
        if (read.pixelFormat != depthAndStencilFormat || !(read.usage & MTLTextureUsagePixelFormatView)) return 0;
        read = [read newTextureViewWithPixelFormat:MTLPixelFormatX32_Stencil8];
        // Kept as the textures are: an entry names it for as long as the host lives.
        if (read) [state.textures addObject:read];
    }
    return read ? read.gpuResourceID._impl : 0;
}

static id<MTLTexture> texture(void *context, uint64_t handle) { return seamsTestTexture((__bridge SeamsTestHostState *)context, handle); }

bool graphics_layer_test_host_read_colour(SeamsTestHost *host, uint64_t handle, uint32_t layer, uint8_t *pixels, size_t pixelByteCount) {
    id<MTLTexture> colour = texture((__bridge void *)seamsTestStateOf(host), handle);
    if (!colour || colour.pixelFormat != colourFormat || colour.sampleCount != 1 || layer >= colour.arrayLength) return false;
    NSUInteger rowByteCount = colour.width * COLOUR_PIXEL_BYTE_COUNT;
    if (pixelByteCount != rowByteCount * colour.height) return false;
    [colour getBytes:pixels
          bytesPerRow:rowByteCount
        bytesPerImage:pixelByteCount
           fromRegion:MTLRegionMake2D(0, 0, colour.width, colour.height)
          mipmapLevel:0
                slice:layer];
    return true;
}

bool graphics_layer_test_host_read_wide_unsigned(SeamsTestHost *host, uint64_t handle, uint8_t *pixels, size_t pixelByteCount) {
    id<MTLTexture> wide = texture((__bridge void *)seamsTestStateOf(host), handle);
    if (!wide || wide.pixelFormat != MTLPixelFormatRGBA32Uint || wide.sampleCount != 1 || wide.arrayLength != 1) return false;
    NSUInteger rowByteCount = wide.width * 16;
    if (pixelByteCount != rowByteCount * wide.height) return false;
    [wide getBytes:pixels
          bytesPerRow:rowByteCount
        bytesPerImage:pixelByteCount
           fromRegion:MTLRegionMake2D(0, 0, wide.width, wide.height)
          mipmapLevel:0
                slice:0];
    return true;
}

// The colour targets of a pipeline of the host, the first blended as the pipeline says, and
// its depth target if it has one.
static void describeColourTargets(MTLRenderPipelineColorAttachmentDescriptorArray *colours, const SeamsTestRenderPipeline *pipeline) {
    for (uint32_t slot = 0; slot < pipeline->colourTargetCount; slot++) colours[slot].pixelFormat = colourFormat;
    if (pipeline->firstColourIsUnsigned) colours[0].pixelFormat = unsignedColourFormat;
    if (pipeline->blending == GRAPHICS_LAYER_TEST_BLENDING_NONE) return;
    bool withTheBlendColour = pipeline->blending == GRAPHICS_LAYER_TEST_BLENDING_WITH_THE_BLEND_COLOUR;
    MTLRenderPipelineColorAttachmentDescriptor *colour = colours[0];
    colour.blendingEnabled = YES;
    colour.sourceRGBBlendFactor = withTheBlendColour ? MTLBlendFactorBlendColor : MTLBlendFactorOne;
    colour.sourceAlphaBlendFactor = withTheBlendColour ? MTLBlendFactorBlendAlpha : MTLBlendFactorOne;
    colour.destinationRGBBlendFactor = withTheBlendColour ? MTLBlendFactorZero : MTLBlendFactorOne;
    colour.destinationAlphaBlendFactor = withTheBlendColour ? MTLBlendFactorZero : MTLBlendFactorOne;
}

static MTLPixelFormat depthFormatOf(const SeamsTestRenderPipeline *pipeline) {
    if (pipeline->hasNoDepthTarget) return MTLPixelFormatInvalid;
    if (!pipeline->depthTargetHasNoStencil) return depthAndStencilFormat;
    return pipeline->depthTargetIsOf16Bits ? MTLPixelFormatDepth16Unorm : MTLPixelFormatDepth32Float;
}

static MTLPixelFormat stencilFormatOf(const SeamsTestRenderPipeline *pipeline) {
    return pipeline->hasNoDepthTarget || pipeline->depthTargetHasNoStencil ? MTLPixelFormatInvalid : depthAndStencilFormat;
}

static id<MTLRenderPipelineState> vertexPipeline(id<MTLDevice> device, id<MTLLibrary> library, const SeamsTestRenderPipeline *pipeline,
                                                 NSError **problem) {
    MTLRenderPipelineDescriptor *descriptor = [MTLRenderPipelineDescriptor new];
    descriptor.vertexFunction = [library newFunctionWithName:@(pipeline->vertexFunction)];
    descriptor.fragmentFunction = [library newFunctionWithName:@(pipeline->fragmentFunction)];
    if (!descriptor.vertexFunction || !descriptor.fragmentFunction) return nil;
    if (!pipeline->readsNoVertexBuffer) {
        MTLVertexDescriptor *vertices = [MTLVertexDescriptor new];
        vertices.attributes[0].format = MTLVertexFormatFloat2;
        vertices.attributes[0].bufferIndex = pipeline->vertexBufferBinding;
        vertices.layouts[pipeline->vertexBufferBinding].stride = MTLBufferLayoutStrideDynamic;
        descriptor.vertexDescriptor = vertices;
    }
    if (pipeline->isLayered) descriptor.inputPrimitiveTopology = MTLPrimitiveTopologyClassTriangle;
    describeColourTargets(descriptor.colorAttachments, pipeline);
    descriptor.rasterSampleCount = pipeline->sampleCount;
    descriptor.depthAttachmentPixelFormat = depthFormatOf(pipeline);
    descriptor.stencilAttachmentPixelFormat = stencilFormatOf(pipeline);
    return [device newRenderPipelineStateWithDescriptor:descriptor error:problem];
}

static id<MTLRenderPipelineState> meshPipeline(id<MTLDevice> device, id<MTLLibrary> library, const SeamsTestRenderPipeline *pipeline,
                                               NSError **problem) {
    MTLMeshRenderPipelineDescriptor *descriptor = [MTLMeshRenderPipelineDescriptor new];
    descriptor.meshFunction = [library newFunctionWithName:@(pipeline->meshFunction)];
    descriptor.fragmentFunction = [library newFunctionWithName:@(pipeline->fragmentFunction)];
    if (!descriptor.meshFunction || !descriptor.fragmentFunction) return nil;
    if (pipeline->objectFunction) {
        descriptor.objectFunction = [library newFunctionWithName:@(pipeline->objectFunction)];
        if (!descriptor.objectFunction) return nil;
        descriptor.payloadMemoryLength = OBJECT_PAYLOAD_BYTE_COUNT;
        descriptor.maxTotalThreadsPerObjectThreadgroup = 1;
        descriptor.maxTotalThreadgroupsPerMeshGrid = MOST_MESH_THREADGROUPS_OF_A_GRID;
    }
    describeColourTargets(descriptor.colorAttachments, pipeline);
    descriptor.rasterSampleCount = pipeline->sampleCount;
    descriptor.depthAttachmentPixelFormat = depthFormatOf(pipeline);
    descriptor.stencilAttachmentPixelFormat = stencilFormatOf(pipeline);
    return [device newRenderPipelineStateWithMeshDescriptor:descriptor options:MTLPipelineOptionNone reflection:nil error:problem];
}

uint64_t graphics_layer_test_host_render_pipeline(SeamsTestHost *host, const SeamsTestRenderPipeline *pipeline, char *error,
                                         size_t errorCapacity) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    NSError *problem = nil;
    bool targetsAreOfTheHost = pipeline->colourTargetCount <= GRAPHICS_LAYER_TEST_MOST_COLOUR_TARGETS && pipeline->sampleCount >= 1;
    id<MTLLibrary> library =
        targetsAreOfTheHost ? [state.device newLibraryWithSource:@(pipeline->source) options:nil error:&problem] : nil;
    id<MTLRenderPipelineState> made = nil;
    if (library && pipeline->vertexFunction && !pipeline->meshFunction && !pipeline->objectFunction)
        made = vertexPipeline(state.device, library, pipeline, &problem);
    else if (library && pipeline->meshFunction && !pipeline->vertexFunction)
        made = meshPipeline(state.device, library, pipeline, &problem);
    if (!made) {
        seamsTestCopyMessage(problem, error, errorCapacity);
        return 0;
    }
    [state.renderPipelines addObject:made];
    return state.renderPipelines.count;
}

static id<MTLRenderPipelineState> renderPipeline(void *context, uint64_t handle) {
    SeamsTestHostState *state = (__bridge SeamsTestHostState *)context;
    if (handle == 0 || handle > state.renderPipelines.count) return nil;
    return state.renderPipelines[handle - 1];
}

uint64_t graphics_layer_test_host_depth_stencil_state(SeamsTestHost *host, const uint64_t *words) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    SeamsDepthStencilStatus status;
    id<MTLDepthStencilState> made = seamsMakeDepthStencilState(state.device, words, &status);
    if (!made) return 0;
    [state.depthStencilStates addObject:made];
    return state.depthStencilStates.count;
}

static id<MTLDepthStencilState> depthStencilState(void *context, uint64_t handle) {
    SeamsTestHostState *state = (__bridge SeamsTestHostState *)context;
    if (handle == 0 || handle > state.depthStencilStates.count) return nil;
    return state.depthStencilStates[handle - 1];
}

static void passOpened(void *context, id<MTL4RenderCommandEncoder> encoder) {
    SeamsTestHostState *state = (__bridge SeamsTestHostState *)context;
    SeamsTestPassOrder order = state.passOrder;
    if (order.openedCount != order.endedCount) order.outOfTurn = true;
    order.openedCount += 1;
    state.passOrder = order;
    [encoder waitForFence:state.passFence beforeEncoderStages:everyRenderStage];
}

static void passEnds(void *context, id<MTL4RenderCommandEncoder> encoder) {
    SeamsTestHostState *state = (__bridge SeamsTestHostState *)context;
    SeamsTestPassOrder order = state.passOrder;
    if (order.openedCount != order.endedCount + 1) order.outOfTurn = true;
    order.endedCount += 1;
    state.passOrder = order;
    [encoder updateFence:state.passFence afterEncoderStages:everyRenderStage];
}

SeamsTestPassOrder graphics_layer_test_host_pass_order(SeamsTestHost *host) { return seamsTestStateOf(host).passOrder; }

SeamsTestRun graphics_layer_test_host_resolve_colour(SeamsTestHost *host, uint64_t multisampledHandle, uint64_t resolvedHandle,
                                            uint32_t timeoutMilliseconds) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    SeamsTestRun run = {0};
    id<MTLTexture> multisampled = texture((__bridge void *)state, multisampledHandle);
    id<MTLTexture> resolved = texture((__bridge void *)state, resolvedHandle);
    bool fit = multisampled && resolved && multisampled.sampleCount > 1 && resolved.sampleCount == 1 &&
               multisampled.pixelFormat == colourFormat && resolved.pixelFormat == colourFormat &&
               multisampled.width == resolved.width && multisampled.height == resolved.height &&
               (resolved.usage & MTLTextureUsageRenderTarget);
    if (!fit) return run;
    MTL4RenderPassDescriptor *descriptor = [MTL4RenderPassDescriptor new];
    descriptor.colorAttachments[0].texture = multisampled;
    descriptor.colorAttachments[0].loadAction = MTLLoadActionLoad;
    descriptor.colorAttachments[0].storeAction = MTLStoreActionMultisampleResolve;
    descriptor.colorAttachments[0].resolveTexture = resolved;

    [state.commandBuffer beginCommandBufferWithAllocator:state.allocator];
    id<MTL4RenderCommandEncoder> encoder = [state.commandBuffer renderCommandEncoderWithDescriptor:descriptor];
    [encoder waitForFence:state.passFence beforeEncoderStages:everyRenderStage];
    [encoder updateFence:state.passFence afterEncoderStages:everyRenderStage];
    [encoder endEncoding];
    [state.commandBuffer endCommandBuffer];
    seamsTestCommitAndWait(state, timeoutMilliseconds, &run);
    return run;
}

static bool gpuHasDepthBoundsTest(SeamsTestHostState *state) { return graphics_layer_metal4_gpu_has_depth_bounds_test(state.device); }

bool graphics_layer_test_host_gpu_has_depth_bounds_test(SeamsTestHost *host) { return gpuHasDepthBoundsTest(seamsTestStateOf(host)); }

void graphics_layer_test_host_say_the_gpu_has_no_depth_bounds_test(SeamsTestHost *host, bool saysSo) {
    seamsTestStateOf(host).saysTheGpuHasNoDepthBoundsTest = saysSo;
}

void graphics_layer_test_host_give_no_steps(SeamsTestHost *host, bool givesNone) { seamsTestStateOf(host).givesNoSteps = givesNone; }

uint32_t graphics_layer_test_host_cut_draw_count(SeamsTestHost *host) { return seamsTestStateOf(host).passSteps.cutDrawCount; }

uint32_t graphics_layer_test_host_rows_above_the_watched_count(SeamsTestHost *host) {
    return seamsTestStateOf(host).passSteps.rowsAboveTheWatchedCount;
}

uint32_t graphics_layer_test_host_records_over_the_bound_count(SeamsTestHost *host) {
    return seamsTestStateOf(host).passSteps.recordsOverTheBoundCount;
}

uint64_t graphics_layer_test_host_sample_count(SeamsTestHost *host, uint32_t place) {
    return ((const uint64_t *)seamsTestStateOf(host).sampleCounts.buffer.contents)[place];
}

SeamsPassHost seamsTestPassHost(SeamsTestHostState *state) {
    return (SeamsPassHost){
        .context = (__bridge void *)state,
        .texture = texture,
        .renderPipeline = renderPipeline,
        .depthStencilState = depthStencilState,
        .device = state.device,
        .vertexTableBufferBindingCount = GRAPHICS_LAYER_TEST_VERTEX_TABLE_BUFFER_BINDING_COUNT,
        .stageTableTextureBindingCount = {[GRAPHICS_LAYER_RENDER_STAGE_FRAGMENT] = GRAPHICS_LAYER_TEST_FRAGMENT_TABLE_TEXTURE_BINDING_COUNT},
        .passOpened = passOpened,
        .passEnds = passEnds,
        .hasMeshDrawsByABuffer = graphics_layer_metal4_gpu_has_mesh_draws_by_a_buffer(state.device),
        .hasDepthBoundsTest = !state.saysTheGpuHasNoDepthBoundsTest && gpuHasDepthBoundsTest(state),
        .steps = state.givesNoSteps ? nil : state.passSteps,
        .sampleCounts = state.sampleCounts,
    };
}

SeamsTestDescribedPass graphics_layer_test_host_describe_pass_list(SeamsTestHost *host, SeamsTestList list, uint64_t firstColourHandle) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    SeamsPassHost passHost = seamsTestPassHost(state);
    SeamsTestDescribedPass described = {0};
    SeamsCheckedPassList checked;
    described.listStatus = graphics_layer_metal4_check_pass_list(list.words, list.wordCount, list.uploadByteCount, &passHost, &checked);
    if (described.listStatus != GRAPHICS_LAYER_LIST_OK) return described;
    MTL4RenderPassDescriptor *descriptor = graphics_layer_metal4_descriptor_of_pass_list(&checked, &passHost);
    for (NSUInteger slot = 0; slot < GRAPHICS_LAYER_MOST_COLOUR_TARGETS; slot++) {
        if (descriptor.colorAttachments[slot].texture) described.colourTargetCount += 1;
    }
    described.hasDepthTarget = descriptor.depthAttachment.texture != nil;
    id<MTLTexture> firstColour = descriptor.colorAttachments[0].texture;
    described.firstColourIsTheTexture = firstColour && firstColour == texture((__bridge void *)state, firstColourHandle);
    return described;
}

// Encodes a pass list into the host's command buffer, which has begun, and notes its status
// and what it left out in `run`.
void seamsTestEncodePassList(SeamsTestHostState *state, SeamsTestList list, SeamsListUpload upload, SeamsTestRun *run) {
    SeamsPassHost passHost = seamsTestPassHost(state);
    id<MTL4ArgumentTable> const stageTables[GRAPHICS_LAYER_RENDER_STAGE_COUNT] = {
        state.stageTables[GRAPHICS_LAYER_RENDER_STAGE_VERTEX],
        state.stageTables[GRAPHICS_LAYER_RENDER_STAGE_FRAGMENT],
        state.stageTables[GRAPHICS_LAYER_RENDER_STAGE_MESH],
        state.stageTables[GRAPHICS_LAYER_RENDER_STAGE_OBJECT],
    };
    size_t skippedDrawCount = 0;
    SeamsCheckedPassList checked;
    run->listStatus = graphics_layer_metal4_check_pass_list(list.words, list.wordCount, upload.byteCount, &passHost, &checked);
    if (run->listStatus == GRAPHICS_LAYER_LIST_OK)
        run->listStatus =
            graphics_layer_metal4_encode_pass_list(state.commandBuffer, stageTables, &checked, upload.gpuAddress, &passHost, &skippedDrawCount);
    run->skippedCount = (uint32_t)skippedDrawCount;
}

// Ends the host's command buffer and, if every list was sound, sends it to the GPU and waits.
void seamsTestEndAndRun(SeamsTestHostState *state, uint32_t timeoutMilliseconds, SeamsTestRun *run) {
    [state.commandBuffer endCommandBuffer];
    if (run->listStatus != GRAPHICS_LAYER_LIST_OK) {
        [state.allocator reset];
        return;
    }
    seamsTestCommitAndWait(state, timeoutMilliseconds, run);
}

SeamsTestRun graphics_layer_test_host_run_pass_list(SeamsTestHost *host, SeamsTestList list, uint32_t timeoutMilliseconds) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    SeamsTestRun run = {0};
    SeamsListUpload upload;
    if (!seamsTestPlaceListUpload(state, list, 0, &run, &upload)) return run;

    [state.commandBuffer beginCommandBufferWithAllocator:state.allocator];
    seamsTestEncodePassList(state, list, upload, &run);
    seamsTestEndAndRun(state, timeoutMilliseconds, &run);
    return run;
}

SeamsTestRun graphics_layer_test_host_run_two_pass_lists(SeamsTestHost *host, SeamsTestList first, SeamsTestList second,
                                               uint32_t timeoutMilliseconds) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    SeamsTestRun run = {0};
    SeamsListUpload firstUpload, secondUpload;
    size_t alignment = GRAPHICS_LAYER_UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT;
    size_t secondUploadOffset = (first.uploadByteCount + alignment - 1) / alignment * alignment;
    if (!seamsTestPlaceListUpload(state, first, 0, &run, &firstUpload)) return run;
    if (!seamsTestPlaceListUpload(state, second, secondUploadOffset, &run, &secondUpload)) return run;

    [state.commandBuffer beginCommandBufferWithAllocator:state.allocator];
    seamsTestEncodePassList(state, first, firstUpload, &run);
    uint32_t skippedByTheFirst = run.skippedCount;
    if (run.listStatus == GRAPHICS_LAYER_LIST_OK) seamsTestEncodePassList(state, second, secondUpload, &run);
    run.skippedCount += skippedByTheFirst;
    seamsTestEndAndRun(state, timeoutMilliseconds, &run);
    return run;
}

SeamsTestRun graphics_layer_test_host_run_compute_list_then_pass_list(SeamsTestHost *host, SeamsTestList computeList, SeamsTestList passList,
                                                             uint32_t timeoutMilliseconds) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    SeamsTestRun run = {0};
    SeamsListUpload computeUpload, passUpload;
    size_t alignment = GRAPHICS_LAYER_UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT;
    size_t passUploadOffset = (computeList.uploadByteCount + alignment - 1) / alignment * alignment;
    if (!seamsTestPlaceListUpload(state, computeList, 0, &run, &computeUpload)) return run;
    if (!seamsTestPlaceListUpload(state, passList, passUploadOffset, &run, &passUpload)) return run;
    SeamsHost computeHost = seamsTestComputeHost(state);

    [state.commandBuffer beginCommandBufferWithAllocator:state.allocator];
    id<MTL4ComputeCommandEncoder> encoder = [state.commandBuffer computeCommandEncoder];
    [encoder waitForFence:state.passFence beforeEncoderStages:MTLStageDispatch];
    size_t skippedDispatchCount;
    run.listStatus = graphics_layer_metal4_encode_compute_list(encoder, state.argumentTable, computeList.words, computeList.wordCount,
                                                      computeUpload, &computeHost, &skippedDispatchCount);
    [encoder updateFence:state.passFence afterEncoderStages:MTLStageDispatch];
    [encoder endEncoding];
    if (run.listStatus == GRAPHICS_LAYER_LIST_OK) seamsTestEncodePassList(state, passList, passUpload, &run);
    run.skippedCount += (uint32_t)skippedDispatchCount;
    seamsTestEndAndRun(state, timeoutMilliseconds, &run);
    return run;
}

SeamsTestRun graphics_layer_test_host_run_pass_list_then_compute_list(SeamsTestHost *host, SeamsTestList passList, SeamsTestList computeList,
                                                             uint32_t timeoutMilliseconds) {
    SeamsTestHostState *state = seamsTestStateOf(host);
    SeamsTestRun run = {0};
    SeamsListUpload passUpload, computeUpload;
    size_t alignment = GRAPHICS_LAYER_UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT;
    size_t computeUploadOffset = (passList.uploadByteCount + alignment - 1) / alignment * alignment;
    if (!seamsTestPlaceListUpload(state, passList, 0, &run, &passUpload)) return run;
    if (!seamsTestPlaceListUpload(state, computeList, computeUploadOffset, &run, &computeUpload)) return run;
    SeamsHost computeHost = seamsTestComputeHost(state);

    [state.commandBuffer beginCommandBufferWithAllocator:state.allocator];
    seamsTestEncodePassList(state, passList, passUpload, &run);
    if (run.listStatus == GRAPHICS_LAYER_LIST_OK) {
        id<MTL4ComputeCommandEncoder> encoder = [state.commandBuffer computeCommandEncoder];
        size_t skippedDispatchCount;
        run.listStatus = graphics_layer_metal4_encode_compute_list(encoder, state.argumentTable, computeList.words, computeList.wordCount,
                                                          computeUpload, &computeHost, &skippedDispatchCount);
        [encoder endEncoding];
        run.skippedCount += (uint32_t)skippedDispatchCount;
    }
    seamsTestEndAndRun(state, timeoutMilliseconds, &run);
    return run;
}

bool graphics_layer_test_host_gpu_has_bc_textures(SeamsTestHost *host) { return seamsTestStateOf(host).device.supportsBCTextureCompression; }
