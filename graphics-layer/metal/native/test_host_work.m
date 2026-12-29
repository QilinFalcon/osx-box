#import "test_host_work.h"
#import "metal4_work.h"

enum { SHARED_BYTE_COUNT = 64 << 10, TEXTURE_SIDE = 4 };

static NSString *const source = @"#include <metal_stdlib>\n"
                                 "struct Arguments { device uint *value; uint number; };\n"
                                 "kernel void step(constant Arguments &arguments [[buffer(2)]]) {\n"
                                 "    *arguments.value = *arguments.value * 3 + arguments.number;\n"
                                 "}\n";

API_AVAILABLE(macos(26.0))
@interface SeamsTestWorkState : NSObject {
  @public
    SeamsWorkQueue *works;
    id<MTLComputePipelineState> pipeline;
    id<MTLBuffer> shared;
    id<MTLTexture> target;
}
@end
@implementation SeamsTestWorkState
@end

static id<MTLComputePipelineState> pipelineOf(void *context, uint64_t handle) {
    return handle == 1 ? ((__bridge SeamsTestWorkState *)context)->pipeline : nil;
}
static id<MTLBuffer> bufferOf(void *context, uint64_t handle) {
    return handle == 2 ? ((__bridge SeamsTestWorkState *)context)->shared : nil;
}
static id<MTLTexture> textureOf(void *context, uint64_t handle) {
    return handle == 3 ? ((__bridge SeamsTestWorkState *)context)->target : nil;
}
static id<MTLRenderPipelineState> noRenderPipeline(void *context, uint64_t handle) {
    (void)context, (void)handle;
    return nil;
}
static id<MTLDepthStencilState> noDepthStencilState(void *context, uint64_t handle) {
    (void)context, (void)handle;
    return nil;
}

static id<MTLAccelerationStructure> noStructure(void *context, uint64_t handle) {
    (void)context, (void)handle;
    return nil;
}

SeamsTestWorkScene graphics_layer_test_work_open(void) {
    SeamsTestWorkScene none = {0};
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    SeamsQueue *queue = [[SeamsQueue alloc] initWithDevice:device];
    if (!queue) return none;
    SeamsTestWorkState *state = [SeamsTestWorkState new];
    id<MTLLibrary> library = [device newLibraryWithSource:source options:nil error:nil];
    id<MTLFunction> function = [library newFunctionWithName:@"step"];
    if (!function) return none;
    state->pipeline = [device newComputePipelineStateWithFunction:function error:nil];
    state->shared = [device newBufferWithLength:SHARED_BYTE_COUNT options:MTLResourceStorageModeShared];
    MTLTextureDescriptor *descriptor = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm
                                                                                          width:TEXTURE_SIDE
                                                                                         height:TEXTURE_SIDE
                                                                                      mipmapped:NO];
    descriptor.usage = MTLTextureUsageRenderTarget;
    descriptor.storageMode = MTLStorageModePrivate;
    state->target = [device newTextureWithDescriptor:descriptor];
    if (!state->pipeline || !state->shared || !state->target) return none;
    memset(state->shared.contents, 0, SHARED_BYTE_COUNT);
    [queue makeResident:state->shared];
    [queue makeResident:state->target];
    SeamsObjects objects = {(__bridge void *)state, pipelineOf, noRenderPipeline, noDepthStencilState, textureOf, bufferOf, noStructure};
    state->works = [[SeamsWorkQueue alloc] initWithDevice:device queue:queue objects:objects];
    if (!state->works) return none;
    return (SeamsTestWorkScene){(void *)CFBridgingRetain(state), state->shared.gpuAddress, state->shared.contents};
}

int32_t graphics_layer_test_work_commit(void *opaque, const SeamsTestWork *works, size_t count, uint64_t *commit) {
    SeamsTestWorkState *state = (__bridge SeamsTestWorkState *)opaque;
    _Static_assert(sizeof(SeamsTestWork) == sizeof(SeamsWork), "the same fields");
    SeamsCommitResult result = [state->works commit:(const SeamsWork *)works count:count timed:false where:NULL];
    *commit = result.commit;
    return (int32_t)result.status;
}

int32_t graphics_layer_test_work_finish(void *opaque, uint32_t timeoutMilliseconds) {
    SeamsQueue *queue = ((__bridge SeamsTestWorkState *)opaque)->works.queue;
    if (![queue waitForCommit:queue.lastCommit milliseconds:timeoutMilliseconds]) return 1;
    return queue.firstError ? 2 : 0;
}

void graphics_layer_test_work_close(void *opaque) {
    SeamsTestWorkState *state = CFBridgingRelease(opaque);
    // The objects hold the state's bare address.
    state->works = nil;
}
