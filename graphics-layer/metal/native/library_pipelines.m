#import "library_pipelines.h"
#import "library_archives.h"

static id<MTLDevice> device;

BOOL graphics_layer_library_pipelines_use(id<MTLDevice> theDevice) {
    device = theDevice;
    // The game waits for its pipelines, and its watchdog ends a run that waits too long.
    device.shouldMaximizeConcurrentCompilation = YES;
    return graphics_layer_library_archives_use(device);
}

static MTL4LibraryFunctionDescriptor *functionOf(uint64_t bytes, uint64_t byteCount, uint64_t name, NSError **error) {
    // The library copies what it is made from.
    dispatch_data_t data = dispatch_data_create((const void *)bytes, byteCount, NULL, DISPATCH_DATA_DESTRUCTOR_DEFAULT);
    id<MTLLibrary> library = [device newLibraryWithData:data error:error];
    if (!library) return nil;
    MTL4LibraryFunctionDescriptor *function = [MTL4LibraryFunctionDescriptor new];
    function.library = library;
    function.name = @((const char *)name);
    return function;
}

// Nil without an error: the pipeline has no such stage.
static MTL4FunctionDescriptor *stageOf(const SeamsProgram *program, NSError **error) {
    if (!program->library) return nil;
    MTL4LibraryFunctionDescriptor *function =
        functionOf(program->library, program->libraryByteCount, program->name, error);
    if (!function || !program->vertexOutputByteCount) return function;
    MTLFunctionConstantValues *constants = [MTLFunctionConstantValues new];
    BOOL tessellates = NO;
    int32_t vertexOutputByteCount = (int32_t)program->vertexOutputByteCount;
    [constants setConstantValue:&tessellates type:MTLDataTypeBool withName:@"tessellationEnabled"];
    [constants setConstantValue:&vertexOutputByteCount type:MTLDataTypeInt withName:@"vertex_shader_output_size_fc"];
    MTL4SpecializedFunctionDescriptor *specialized = [MTL4SpecializedFunctionDescriptor new];
    specialized.functionDescriptor = function;
    specialized.constantValues = constants;
    return specialized;
}

static MTL4StaticLinkingDescriptor *linkedInto(const SeamsProgram *program, NSError **error) {
    if (!program->linkedLibrary) return nil;
    MTL4FunctionDescriptor *function =
        functionOf(program->linkedLibrary, program->linkedLibraryByteCount, program->linkedName, error);
    if (!function) return nil;
    MTL4StaticLinkingDescriptor *linking = [MTL4StaticLinkingDescriptor new];
    linking.functionDescriptors = @[ function ];
    return linking;
}

static void setColours(MTL4RenderPipelineColorAttachmentDescriptorArray *descriptors, const SeamsPipelineColour *colours) {
    for (NSUInteger slot = 0; slot < GRAPHICS_LAYER_PIPELINE_MOST_COLOURS; slot++) {
        const SeamsPipelineColour *colour = &colours[slot];
        if (!colour->pixelFormat) continue;
        MTL4RenderPipelineColorAttachmentDescriptor *descriptor = descriptors[slot];
        descriptor.pixelFormat = (MTLPixelFormat)colour->pixelFormat;
        descriptor.writeMask = (MTLColorWriteMask)colour->writeMask;
        if (!colour->blends) continue;
        descriptor.blendingState = MTL4BlendStateEnabled;
        descriptor.sourceRGBBlendFactor = (MTLBlendFactor)colour->colour[0];
        descriptor.destinationRGBBlendFactor = (MTLBlendFactor)colour->colour[1];
        descriptor.rgbBlendOperation = (MTLBlendOperation)colour->colour[2];
        descriptor.sourceAlphaBlendFactor = (MTLBlendFactor)colour->alpha[0];
        descriptor.destinationAlphaBlendFactor = (MTLBlendFactor)colour->alpha[1];
        descriptor.alphaBlendOperation = (MTLBlendOperation)colour->alpha[2];
    }
}

static MTLVertexDescriptor *vertexDescriptorOf(const SeamsVertexAttribute *attributes, uint64_t count) {
    if (!count) return nil;
    MTLVertexDescriptor *descriptor = [MTLVertexDescriptor vertexDescriptor];
    for (uint64_t index = 0; index < count; index++) {
        const SeamsVertexAttribute *attribute = &attributes[index];
        MTLVertexAttributeDescriptor *place = descriptor.attributes[attribute->attribute];
        place.format = (MTLVertexFormat)attribute->format;
        place.offset = attribute->offset;
        place.bufferIndex = attribute->buffer;
        MTLVertexBufferLayoutDescriptor *layout = descriptor.layouts[attribute->buffer];
        layout.stride = MTLBufferLayoutStrideDynamic;
        layout.stepFunction = (MTLVertexStepFunction)attribute->stepFunction;
        layout.stepRate = attribute->stepRate;
    }
    return descriptor;
}

static MTLSize sizeOf(const uint64_t threads[3]) {
    return MTLSizeMake(threads[0], threads[1], threads[2]);
}

static MTL4AlphaToCoverageState alphaToCoverageOf(const SeamsLibraryRenderPipeline *asked) {
    return asked->alphaToCoverage ? MTL4AlphaToCoverageStateEnabled : MTL4AlphaToCoverageStateDisabled;
}

static MTL4PipelineDescriptor *descriptorWithAVertexStage(const SeamsLibraryRenderPipeline *asked, NSError **error) {
    MTL4RenderPipelineDescriptor *descriptor = [MTL4RenderPipelineDescriptor new];
    descriptor.vertexFunctionDescriptor = stageOf(&asked->vertex, error);
    if (!*error) descriptor.fragmentFunctionDescriptor = stageOf(&asked->fragment, error);
    descriptor.vertexDescriptor =
        vertexDescriptorOf((const SeamsVertexAttribute *)asked->attributes, asked->attributeCount);
    descriptor.inputPrimitiveTopology = (MTLPrimitiveTopologyClass)asked->topology;
    descriptor.rasterSampleCount = asked->rasterSampleCount;
    descriptor.alphaToCoverageState = alphaToCoverageOf(asked);
    setColours(descriptor.colorAttachments, asked->colours);
    return descriptor;
}

static MTL4PipelineDescriptor *descriptorWithAMeshStage(const SeamsLibraryRenderPipeline *asked, NSError **error) {
    MTL4MeshRenderPipelineDescriptor *descriptor = [MTL4MeshRenderPipelineDescriptor new];
    descriptor.meshFunctionDescriptor = stageOf(&asked->mesh, error);
    if (!*error) descriptor.objectFunctionDescriptor = stageOf(&asked->object, error);
    if (!*error) descriptor.objectStaticLinkingDescriptor = linkedInto(&asked->object, error);
    if (!*error) descriptor.fragmentFunctionDescriptor = stageOf(&asked->fragment, error);
    if (asked->threadsPerMeshThreadgroup[0])
        descriptor.requiredThreadsPerMeshThreadgroup = sizeOf(asked->threadsPerMeshThreadgroup);
    descriptor.rasterSampleCount = asked->rasterSampleCount;
    descriptor.alphaToCoverageState = alphaToCoverageOf(asked);
    setColours(descriptor.colorAttachments, asked->colours);
    return descriptor;
}

static void say(char *message, NSError *error) {
    strlcpy(message, error ? error.localizedDescription.UTF8String : "Metal gave no reason", GRAPHICS_LAYER_PIPELINE_MESSAGE_BYTE_COUNT);
}

int32_t graphics_layer_library_compute_pipeline(void *words) {
    SeamsLibraryComputePipeline *asked = words;
    asked->pipeline = 0;
    @autoreleasepool {
        NSError *error = nil;
        MTL4ComputePipelineDescriptor *descriptor = [MTL4ComputePipelineDescriptor new];
        descriptor.computeFunctionDescriptor = stageOf(&asked->program, &error);
        descriptor.requiredThreadsPerThreadgroup = sizeOf(asked->threadsPerThreadgroup);
        id<MTLComputePipelineState> made =
            error ? nil : graphics_layer_finished_compute_pipeline(descriptor, &error);
        if (made) asked->pipeline = (uint64_t)CFBridgingRetain(made);
        else say(asked->message, error);
    }
    return 0;
}

int32_t graphics_layer_library_render_pipeline(void *words) {
    SeamsLibraryRenderPipeline *asked = words;
    asked->pipeline = 0;
    asked->mostThreadsPerObjectThreadgroup = 0;
    @autoreleasepool {
        NSError *error = nil;
        MTL4PipelineDescriptor *descriptor =
            asked->mesh.library ? descriptorWithAMeshStage(asked, &error) : descriptorWithAVertexStage(asked, &error);
        id<MTLRenderPipelineState> made =
            error ? nil : graphics_layer_finished_render_pipeline(descriptor, &error);
        if (made) {
            asked->mostThreadsPerObjectThreadgroup = made.maxTotalThreadsPerObjectThreadgroup;
            asked->pipeline = (uint64_t)CFBridgingRetain(made);
        } else {
            say(asked->message, error);
        }
    }
    return 0;
}
