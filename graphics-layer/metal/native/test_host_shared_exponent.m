#import "test_host_shared_exponent.h"
#import <Metal/Metal.h>
#import "metal4_queue.h"

static NSString *const source =
    @"#include <metal_stdlib>\n"
     "using namespace metal;\n"
     "kernel void flat(texture2d<float, access::read> seen [[texture(0)]], texture2d<float, access::write> found [[texture(1)]]) {\n"
     "    found.write(seen.read(uint2(1, 0)), uint2(0, 0));\n"
     "}\n"
     "kernel void cube(texturecube<float, access::read> seen [[texture(0)]], texture2d<float, access::write> found [[texture(1)]]) {\n"
     "    found.write(seen.read(uint2(1, 0), 1), uint2(0, 0));\n"
     "}\n"
     "kernel void volume(texture3d<float, access::read> seen [[texture(0)]], texture2d<float, access::write> found [[texture(1)]]) {\n"
     "    found.write(seen.read(uint3(1, 0, 1)), uint2(0, 0));\n"
     "}\n";

enum { SIDE = 2, TEXEL_BYTES = 4, IMAGE_BYTES = SIDE * SIDE * TEXEL_BYTES, FOUND_BYTES = 16 };

typedef struct Shape {
    NSString *program;
    MTLTextureType made, seen;
    NSUInteger layers, depth;
} Shape;

SeamsSharedExponentTestAnswers graphics_layer_shared_exponent_test_run(uint32_t timeoutMilliseconds) {
    SeamsSharedExponentTestAnswers answers = {0};
    const Shape shapes[GRAPHICS_LAYER_SHARED_EXPONENT_TEST_SHAPE_COUNT] = {
        {@"flat", MTLTextureType2D, MTLTextureType2D, 1, 1},
        {@"cube", MTLTextureType2DArray, MTLTextureTypeCube, 6, 1},
        {@"volume", MTLTextureType3D, MTLTextureType3D, 1, 2},
    };
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    SeamsQueue *queue = device ? [[SeamsQueue alloc] initWithDevice:device] : nil;
    if (!queue) {
        answers.stopped = GRAPHICS_LAYER_SHARED_EXPONENT_TEST_NO_DEVICE;
        return answers;
    }
    id<MTLLibrary> library = [device newLibraryWithSource:source options:nil error:nil];
    id<MTL4Compiler> compiler = [device newCompilerWithDescriptor:[MTL4CompilerDescriptor new] error:nil];
    MTLTextureDescriptor *foundDescribed = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA32Float
                                                                                              width:1
                                                                                             height:1
                                                                                          mipmapped:NO];
    foundDescribed.usage = MTLTextureUsageShaderRead | MTLTextureUsageShaderWrite;
    foundDescribed.storageMode = MTLStorageModePrivate;
    MTL4ArgumentTableDescriptor *tableDescribed = [MTL4ArgumentTableDescriptor new];
    tableDescribed.maxTextureBindCount = 2;

    SeamsOpenCommandBuffer *open = [queue openCommandBuffer];
    id<MTL4ComputeCommandEncoder> encoder = [open.commandBuffer computeCommandEncoder];
    const MTLOrigin origin = MTLOriginMake(0, 0, 0);
    id<MTLBuffer> read[GRAPHICS_LAYER_SHARED_EXPONENT_TEST_SHAPE_COUNT];
    // Kept until the command buffer has run.
    NSMutableArray *kept = [NSMutableArray array];
    for (uint32_t which = 0; which < GRAPHICS_LAYER_SHARED_EXPONENT_TEST_SHAPE_COUNT; which++) {
        const Shape shape = shapes[which];
        answers.shape = which;
        MTLTextureDescriptor *described = [MTLTextureDescriptor new];
        described.textureType = shape.made;
        described.pixelFormat = MTLPixelFormatR32Uint;
        described.width = SIDE;
        described.height = SIDE;
        described.depth = shape.depth;
        described.arrayLength = shape.layers;
        // As the layer makes a texture of this format that programs write.
        described.usage =
            MTLTextureUsageShaderRead | MTLTextureUsageShaderWrite | MTLTextureUsagePixelFormatView | MTLTextureUsageShaderAtomic;
        described.storageMode = MTLStorageModePrivate;
        id<MTLTexture> numbers = [device newTextureWithDescriptor:described];
        id<MTLTexture> found = [device newTextureWithDescriptor:foundDescribed];
        NSUInteger slices = shape.layers * shape.depth;
        id<MTLBuffer> brought = [device newBufferWithLength:IMAGE_BYTES * slices options:MTLResourceStorageModeShared];
        read[which] = [device newBufferWithLength:FOUND_BYTES options:MTLResourceStorageModeShared];
        id<MTL4ArgumentTable> table = [device newArgumentTableWithDescriptor:tableDescribed error:nil];
        if (!numbers || !found || !brought || !read[which] || !table || !compiler) {
            answers.stopped = GRAPHICS_LAYER_SHARED_EXPONENT_TEST_SOMETHING_WAS_NOT_MADE;
            return answers;
        }
        id<MTLTexture> seen = [numbers newTextureViewWithPixelFormat:MTLPixelFormatRGB9E5Float
                                                         textureType:shape.seen
                                                              levels:NSMakeRange(0, 1)
                                                              slices:NSMakeRange(0, shape.layers)];
        if (!seen) {
            answers.stopped = GRAPHICS_LAYER_SHARED_EXPONENT_TEST_NO_VIEW;
            return answers;
        }
        MTL4LibraryFunctionDescriptor *function = [MTL4LibraryFunctionDescriptor new];
        function.library = library;
        function.name = shape.program;
        MTL4ComputePipelineDescriptor *pipelineDescribed = [MTL4ComputePipelineDescriptor new];
        pipelineDescribed.computeFunctionDescriptor = function;
        id<MTLComputePipelineState> pipeline = library ? [compiler newComputePipelineStateWithDescriptor:pipelineDescribed
                                                                                     compilerTaskOptions:nil
                                                                                                   error:nil]
                                                       : nil;
        if (!pipeline) {
            answers.stopped = GRAPHICS_LAYER_SHARED_EXPONENT_TEST_PROGRAM_NOT_COMPILED;
            return answers;
        }
        uint32_t *words = brought.contents;
        for (uint32_t slice = 0; slice < slices; slice++)
            for (uint32_t y = 0; y < SIDE; y++)
                for (uint32_t x = 0; x < SIDE; x++) words[(slice * SIDE + y) * SIDE + x] = seamsSharedExponentTestWord(x, y, slice);
        memset(read[which].contents, 0xFF, FOUND_BYTES);
        [queue makeResident:numbers];
        [queue makeResident:found];
        [queue makeResident:brought];
        [queue makeResident:read[which]];
        [table setTexture:seen.gpuResourceID atIndex:0];
        [table setTexture:found.gpuResourceID atIndex:1];
        [kept addObjectsFromArray:@[numbers, seen, found, brought, table, pipeline]];

        // A volume takes its slices of depth in one copy, layers one by one.
        for (NSUInteger layer = 0; layer < shape.layers; layer++) {
            [encoder copyFromBuffer:brought
                       sourceOffset:IMAGE_BYTES * layer
                  sourceBytesPerRow:SIDE * TEXEL_BYTES
                sourceBytesPerImage:IMAGE_BYTES
                         sourceSize:MTLSizeMake(SIDE, SIDE, shape.depth)
                          toTexture:numbers
                   destinationSlice:layer
                   destinationLevel:0
                  destinationOrigin:origin];
        }
        [encoder barrierAfterEncoderStages:MTLStageBlit beforeEncoderStages:MTLStageDispatch visibilityOptions:MTL4VisibilityOptionNone];
        [encoder setComputePipelineState:pipeline];
        [encoder setArgumentTable:table];
        [encoder dispatchThreads:MTLSizeMake(1, 1, 1) threadsPerThreadgroup:MTLSizeMake(1, 1, 1)];
        [encoder barrierAfterEncoderStages:MTLStageDispatch beforeEncoderStages:MTLStageBlit visibilityOptions:MTL4VisibilityOptionNone];
        [encoder copyFromTexture:found
                     sourceSlice:0
                     sourceLevel:0
                    sourceOrigin:origin
                      sourceSize:MTLSizeMake(1, 1, 1)
                        toBuffer:read[which]
               destinationOffset:0
          destinationBytesPerRow:FOUND_BYTES
        destinationBytesPerImage:FOUND_BYTES];
    }
    [encoder endEncoding];
    uint64_t commit = [queue commit:open];
    if (![queue waitForCommit:commit milliseconds:timeoutMilliseconds]) {
        answers.stopped = GRAPHICS_LAYER_SHARED_EXPONENT_TEST_OUT_OF_TIME;
        return answers;
    }
    if (queue.firstError) {
        answers.stopped = GRAPHICS_LAYER_SHARED_EXPONENT_TEST_GPU_ERROR;
        return answers;
    }
    for (uint32_t which = 0; which < GRAPHICS_LAYER_SHARED_EXPONENT_TEST_SHAPE_COUNT; which++)
        memcpy(answers.read[which], read[which].contents, FOUND_BYTES);
    answers.shape = 0;
    return answers;
}
