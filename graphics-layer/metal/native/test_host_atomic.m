#import "test_host_atomic.h"
#import <Metal/Metal.h>
#import "metal4_queue.h"

static NSString *const source = @"#include <metal_stdlib>\n"
                                 "using namespace metal;\n"
                                 "kernel void addOne(texture2d<uint, access::read_write> counted [[texture(0)]]) {\n"
                                 "    counted.atomic_fetch_add(uint2(0, 0), uint4(1));\n"
                                 "}\n";

SeamsAtomicTestAnswers graphics_layer_atomic_test_run(uint32_t timeoutMilliseconds) {
    SeamsAtomicTestAnswers answers = {0};
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    SeamsQueue *queue = device ? [[SeamsQueue alloc] initWithDevice:device] : nil;
    if (!queue) {
        answers.stopped = GRAPHICS_LAYER_ATOMIC_TEST_NO_DEVICE;
        return answers;
    }
    MTLTextureDescriptor *described = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatR32Uint
                                                                                         width:1
                                                                                        height:1
                                                                                     mipmapped:NO];
    described.usage = MTLTextureUsageShaderRead | MTLTextureUsageShaderWrite | MTLTextureUsageShaderAtomic;
    described.storageMode = MTLStorageModePrivate;
    id<MTLTexture> counted = [device newTextureWithDescriptor:described];
    id<MTLBuffer> nought = [device newBufferWithLength:4 options:MTLResourceStorageModeShared];
    id<MTLBuffer> read = [device newBufferWithLength:4 options:MTLResourceStorageModeShared];
    MTL4ArgumentTableDescriptor *tableDescribed = [MTL4ArgumentTableDescriptor new];
    tableDescribed.maxTextureBindCount = 1;
    id<MTL4ArgumentTable> table = [device newArgumentTableWithDescriptor:tableDescribed error:nil];
    id<MTL4Compiler> compiler = [device newCompilerWithDescriptor:[MTL4CompilerDescriptor new] error:nil];
    if (!counted || !nought || !read || !table || !compiler) {
        answers.stopped = GRAPHICS_LAYER_ATOMIC_TEST_SOMETHING_WAS_NOT_MADE;
        return answers;
    }
    answers.usageReported = (uint32_t)counted.usage;
    id<MTLLibrary> library = [device newLibraryWithSource:source options:nil error:nil];
    MTL4LibraryFunctionDescriptor *function = [MTL4LibraryFunctionDescriptor new];
    function.library = library;
    function.name = @"addOne";
    MTL4ComputePipelineDescriptor *pipelineDescribed = [MTL4ComputePipelineDescriptor new];
    pipelineDescribed.computeFunctionDescriptor = function;
    id<MTLComputePipelineState> pipeline = library ? [compiler newComputePipelineStateWithDescriptor:pipelineDescribed
                                                                                 compilerTaskOptions:nil
                                                                                               error:nil]
                                                   : nil;
    if (!pipeline) {
        answers.stopped = GRAPHICS_LAYER_ATOMIC_TEST_PROGRAM_NOT_COMPILED;
        return answers;
    }
    memset(nought.contents, 0, 4);
    memset(read.contents, 0xFF, 4);
    [queue makeResident:counted];
    [queue makeResident:nought];
    [queue makeResident:read];
    [table setTexture:counted.gpuResourceID atIndex:0];

    SeamsOpenCommandBuffer *open = [queue openCommandBuffer];
    id<MTL4ComputeCommandEncoder> encoder = [open.commandBuffer computeCommandEncoder];
    const MTLOrigin origin = MTLOriginMake(0, 0, 0);
    const MTLSize one = MTLSizeMake(1, 1, 1);
    [encoder copyFromBuffer:nought
               sourceOffset:0
          sourceBytesPerRow:4
        sourceBytesPerImage:4
                 sourceSize:one
                  toTexture:counted
           destinationSlice:0
           destinationLevel:0
          destinationOrigin:origin];
    [encoder barrierAfterEncoderStages:MTLStageBlit beforeEncoderStages:MTLStageDispatch visibilityOptions:MTL4VisibilityOptionNone];
    [encoder setComputePipelineState:pipeline];
    [encoder setArgumentTable:table];
    [encoder dispatchThreads:MTLSizeMake(64, 64, 1) threadsPerThreadgroup:MTLSizeMake(8, 8, 1)];
    [encoder barrierAfterEncoderStages:MTLStageDispatch beforeEncoderStages:MTLStageBlit visibilityOptions:MTL4VisibilityOptionNone];
    [encoder copyFromTexture:counted
                 sourceSlice:0
                 sourceLevel:0
                sourceOrigin:origin
                  sourceSize:one
                    toBuffer:read
           destinationOffset:0
      destinationBytesPerRow:4
    destinationBytesPerImage:4];
    [encoder endEncoding];
    uint64_t commit = [queue commit:open];
    if (![queue waitForCommit:commit milliseconds:timeoutMilliseconds]) {
        answers.stopped = GRAPHICS_LAYER_ATOMIC_TEST_OUT_OF_TIME;
        return answers;
    }
    if (queue.firstError) {
        answers.stopped = GRAPHICS_LAYER_ATOMIC_TEST_GPU_ERROR;
        return answers;
    }
    memcpy(&answers.sum, read.contents, 4);
    return answers;
}
