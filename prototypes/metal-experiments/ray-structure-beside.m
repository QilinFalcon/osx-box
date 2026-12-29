// ray-structure-beside.m: can ray structures be built BESIDE the work that comes behind them on one Metal 4 queue?
//   clang -fobjc-arc -O2 -framework Metal -framework Foundation ray-structure-beside.m -o ... && ./...   (only with the game closed)
// One commit: 48 bottom levels, then a top level of 4,000 instances over them, then five encoders of other work, each behind its own
// queue barrier as the layer's pieces are, then 65,536 rays at the top level behind a barrier that names the building stage.
//   "waits for all"     every encoder waits for every stage before it (the layer up to run 81)
//   "not for builds"    the five wait for every stage but MTLStageAccelerationStructure; the rays wait for it too
// The other work: a program that only reckons, one that streams memory, shadow maps of many small triangles, or none.
// The hits of both ways are held against each other. Middle of nine; stops at the first GPU error.
#import <Metal/Metal.h>
#include <stdio.h>
#include <stdlib.h>
typedef id<MTL4ComputeCommandEncoder> E;
typedef id<MTLAccelerationStructure> S;
static id<MTLDevice> device; static id<MTL4CommandQueue> queue; static id<MTL4CommandAllocator> allocator; static id<MTLResidencySet> set;
enum { COUNT = 48, TOP = 4000, OTHERS = 5, SHADOW = 2048 };
static const MTLStages builds = MTLStageAccelerationStructure, ofCompute = MTLStageDispatch | MTLStageBlit | MTLStageAccelerationStructure, ofRender = MTLStageVertex | MTLStageFragment;
static double once(void (^work)(id<MTL4CommandBuffer>)) {
    [set commit]; [allocator reset]; id<MTL4CommandBuffer> list = [device newCommandBuffer]; [list beginCommandBufferWithAllocator:allocator]; [list useResidencySet:set]; work(list); [list endCommandBuffer];
    __block double s = -1; __block NSError *bad = nil; dispatch_semaphore_t done = dispatch_semaphore_create(0); MTL4CommitOptions *o = [MTL4CommitOptions new];
    [o addFeedbackHandler:^(id<MTL4CommitFeedback> f) { s = f.GPUEndTime - f.GPUStartTime; bad = f.error; dispatch_semaphore_signal(done); }]; [queue commit:&list count:1 options:o];
    if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 5 * NSEC_PER_SEC))) { puts("no answer in 5 s, stopped"); exit(1); }
    if (bad) { printf("GPU error, stopped: %s\n", bad.localizedDescription.UTF8String); exit(1); }
    return s * 1e3;
}
static int byValue(const void *a, const void *b) { double x = *(double *)a, y = *(double *)b; return (x > y) - (x < y); }
static double middle(void (^work)(id<MTL4CommandBuffer>)) { double t[9]; for (int i = 0; i < 9; i++) t[i] = once(work); qsort(t, 9, 8, byValue); return t[4]; }
static id<MTLBuffer> buffer(NSUInteger n) { id<MTLBuffer> b = [device newBufferWithLength:n options:0]; memset(b.contents, 0, n); [set addAllocation:b]; return b; }
static S structure(NSUInteger n) { S s = [device newAccelerationStructureWithSize:n]; [set addAllocation:s]; return s; }
static NSUInteger up(NSUInteger n) { return (n + 255) / 256 * 256; }
static NSString *const source = @"#include <metal_stdlib>\nusing namespace metal; using namespace raytracing;\n"
    "kernel void reckon(device float *out [[buffer(0)]], uint i [[thread_position_in_grid]]) { float x = i; for (uint k = 0; k < 600; k++) x = fma(x, 1.0000001f, sin(x)); out[i & 65535] = x; }\n"
    "kernel void stream(device float4 *out [[buffer(0)]], uint i [[thread_position_in_grid]]) { out[i + (1 << 21)] = out[i] + 1; }\n"
    "struct Hit { uint instance, primitive; float distance; };\n"
    "kernel void rays(instance_acceleration_structure s [[buffer(1)]], device Hit *out [[buffer(0)]], uint i [[thread_position_in_grid]]) {\n"
    " ray r(float3((i % 256) * 16 + 0.3, (i / 256) * 16 + 0.7, 200), normalize(float3(0.1, 0.07, -1)), 0, 1000); intersector<triangle_data, instancing> t; auto h = t.intersect(r, s); bool none = h.type == intersection_type::none; out[i] = Hit{none ? ~0u : h.instance_id, none ? ~0u : h.primitive_id, none ? 0 : h.distance}; }\n"
    "vertex float4 corner(uint v [[vertex_id]]) { uint t = v / 3; float2 at = float2(t % 1024, t / 1024 % 1024) / 512 - 1; return float4(at + float2(v % 3 == 1, v % 3 == 2) / 300, float(t % 97) / 97, 1); }\n";
int main(void) { @autoreleasepool {
    device = MTLCreateSystemDefaultDevice(); queue = [device newMTL4CommandQueue]; allocator = [device newCommandAllocator]; set = [device newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:nil]; NSError *error = nil;
    id<MTLLibrary> library = [device newLibraryWithSource:source options:nil error:&error]; if (!library) { puts(error.localizedDescription.UTF8String); return 1; }
    id<MTLComputePipelineState> reckon = [device newComputePipelineStateWithFunction:[library newFunctionWithName:@"reckon"] error:&error], stream = [device newComputePipelineStateWithFunction:[library newFunctionWithName:@"stream"] error:&error], rays = [device newComputePipelineStateWithFunction:[library newFunctionWithName:@"rays"] error:&error];
    MTLRenderPipelineDescriptor *rd = [MTLRenderPipelineDescriptor new]; rd.vertexFunction = [library newFunctionWithName:@"corner"]; rd.depthAttachmentPixelFormat = MTLPixelFormatDepth32Float; id<MTLRenderPipelineState> shadow = [device newRenderPipelineStateWithDescriptor:rd error:&error];
    if (!reckon || !stream || !rays || !shadow) { puts(error.localizedDescription.UTF8String); return 1; }
    MTLDepthStencilDescriptor *dd = [MTLDepthStencilDescriptor new]; dd.depthCompareFunction = MTLCompareFunctionLess; dd.depthWriteEnabled = YES; id<MTLDepthStencilState> depth = [device newDepthStencilStateWithDescriptor:dd];
    MTLTextureDescriptor *xd = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatDepth32Float width:SHADOW height:SHADOW mipmapped:NO]; xd.storageMode = MTLStorageModePrivate; xd.usage = MTLTextureUsageRenderTarget; id<MTLTexture> map = [device newTextureWithDescriptor:xd]; [set addAllocation:map];
    MTL4ArgumentTableDescriptor *td = [MTL4ArgumentTableDescriptor new]; td.maxBufferBindCount = 2; id<MTL4ArgumentTable> table = [device newArgumentTableWithDescriptor:td error:nil], ofRays = [device newArgumentTableWithDescriptor:td error:nil];
    id<MTLBuffer> room = buffer((1 << 22) * 16), hits = buffer(65536 * 12); [table setAddress:room.gpuAddress atIndex:0];

    static NSUInteger first[COUNT + 1]; NSUInteger *at = calloc(COUNT + 2, 8); srand(5); for (int i = 0; i < COUNT; i++) first[i + 1] = first[i] + 200 + (i % 8 == 0 ? 5800 : rand() % 1800);
    id<MTLBuffer> triangles = buffer(first[COUNT] * 36); float *p = triangles.contents; for (NSUInteger t = 0; t < first[COUNT]; t++) { float c[3]; for (int k = 0; k < 3; k++) c[k] = rand() % 4096 / 64.f; for (int k = 0; k < 9; k++) *p++ = c[k % 3] + rand() % 256 / 128.f; }
    NSMutableArray *shapes = [NSMutableArray new]; NSMutableArray<S> *built = [NSMutableArray new];
    for (int i = 0; i < COUNT; i++) { MTL4AccelerationStructureTriangleGeometryDescriptor *g = [MTL4AccelerationStructureTriangleGeometryDescriptor new]; g.vertexBuffer = MTL4BufferRangeMake(triangles.gpuAddress + first[i] * 36, (first[i + 1] - first[i]) * 36); g.vertexFormat = MTLAttributeFormatFloat3; g.vertexStride = 12; g.triangleCount = first[i + 1] - first[i]; g.opaque = YES;
        MTL4PrimitiveAccelerationStructureDescriptor *d = [MTL4PrimitiveAccelerationStructureDescriptor new]; d.geometryDescriptors = @[ g ]; [shapes addObject:d]; MTLAccelerationStructureSizes z = [device accelerationStructureSizesWithDescriptor:d]; [built addObject:structure(z.accelerationStructureSize)]; at[i + 1] = at[i] + up(z.buildScratchBufferSize); }
    id<MTLBuffer> records = buffer(TOP * sizeof(MTLIndirectAccelerationStructureInstanceDescriptor)), count = buffer(4); *(uint32_t *)count.contents = TOP; MTLIndirectAccelerationStructureInstanceDescriptor *r = records.contents;
    for (int k = 0; k < TOP; k++) { r[k].transformationMatrix.columns[0].x = r[k].transformationMatrix.columns[1].y = r[k].transformationMatrix.columns[2].z = 1; r[k].transformationMatrix.columns[3] = (MTLPackedFloat3){{{rand() % 4096, rand() % 4096, rand() % 64}}}; r[k].mask = 0xff; r[k].accelerationStructureID = built[k % COUNT].gpuResourceID; }
    MTL4IndirectInstanceAccelerationStructureDescriptor *t = [MTL4IndirectInstanceAccelerationStructureDescriptor new]; t.instanceDescriptorBuffer = MTL4BufferRangeMake(records.gpuAddress, records.length); t.instanceDescriptorStride = sizeof *r; t.instanceDescriptorType = MTLAccelerationStructureInstanceDescriptorTypeIndirect; t.maxInstanceCount = TOP; t.instanceCountBuffer = MTL4BufferRangeMake(count.gpuAddress, 4);
    MTLAccelerationStructureSizes z = [device accelerationStructureSizesWithDescriptor:t]; S top = structure(z.accelerationStructureSize); at[COUNT + 1] = at[COUNT] + up(z.buildScratchBufferSize); id<MTLBuffer> scratch = buffer(at[COUNT + 1]);
    [ofRays setAddress:hits.gpuAddress atIndex:0]; [ofRays setResource:top.gpuResourceID atBufferIndex:1];

    void (^structures)(id<MTL4CommandBuffer>) = ^(id<MTL4CommandBuffer> list) { for (int part = 0; part < 2; part++) { E e = [list computeCommandEncoder]; [e barrierAfterQueueStages:MTLStageAll beforeStages:ofCompute visibilityOptions:MTL4VisibilityOptionDevice];
        if (part) [e buildAccelerationStructure:top descriptor:t scratchBuffer:MTL4BufferRangeMake(scratch.gpuAddress + at[COUNT], at[COUNT + 1] - at[COUNT])];
        else for (int i = 0; i < COUNT; i++) [e buildAccelerationStructure:built[i] descriptor:shapes[i] scratchBuffer:MTL4BufferRangeMake(scratch.gpuAddress + at[i], at[i + 1] - at[i])]; [e endEncoding]; } };
    void (^others)(id<MTL4CommandBuffer>, int, MTLStages) = ^(id<MTL4CommandBuffer> list, int kind, MTLStages after) { for (int i = 0; i < OTHERS && kind; i++) {
        if (kind == 3) { MTL4RenderPassDescriptor *pd = [MTL4RenderPassDescriptor new]; pd.depthAttachment.texture = map; pd.depthAttachment.loadAction = MTLLoadActionClear; pd.depthAttachment.storeAction = MTLStoreActionStore; id<MTL4RenderCommandEncoder> e = [list renderCommandEncoderWithDescriptor:pd]; [e barrierAfterQueueStages:after beforeStages:ofRender visibilityOptions:MTL4VisibilityOptionDevice]; [e setRenderPipelineState:shadow]; [e setDepthStencilState:depth]; [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3 << 19]; [e endEncoding]; }
        else { E e = [list computeCommandEncoder]; [e barrierAfterQueueStages:after beforeStages:ofCompute visibilityOptions:MTL4VisibilityOptionDevice]; [e setComputePipelineState:kind == 1 ? reckon : stream]; [e setArgumentTable:table]; [e dispatchThreads:MTLSizeMake(kind == 1 ? 1 << 20 : 1 << 21, 1, 1) threadsPerThreadgroup:MTLSizeMake(64, 1, 1)]; [e endEncoding]; } } };
    void (^trace)(id<MTL4CommandBuffer>) = ^(id<MTL4CommandBuffer> list) { E e = [list computeCommandEncoder]; [e barrierAfterQueueStages:MTLStageAll beforeStages:ofCompute visibilityOptions:MTL4VisibilityOptionDevice]; [e setComputePipelineState:rays]; [e setArgumentTable:ofRays]; [e dispatchThreads:MTLSizeMake(65536, 1, 1) threadsPerThreadgroup:MTLSizeMake(64, 1, 1)]; [e endEncoding]; };
    const char *names[] = {"none", "reckoning", "streaming", "shadow maps"};
    for (int kind = 0; kind < 4; kind++) {
        double other = kind ? middle(^(id<MTL4CommandBuffer> list) { others(list, kind, MTLStageAll); }) : 0, all, beside; NSData *hitAll, *hitBeside;
        memset(hits.contents, 0x5a, hits.length); all = middle(^(id<MTL4CommandBuffer> list) { structures(list); others(list, kind, MTLStageAll); trace(list); }); hitAll = [NSData dataWithBytes:hits.contents length:hits.length];
        memset(hits.contents, 0x5a, hits.length); beside = middle(^(id<MTL4CommandBuffer> list) { structures(list); others(list, kind, MTLStageAll & ~builds); trace(list); }); hitBeside = [NSData dataWithBytes:hits.contents length:hits.length];
        printf("%-12s alone %6.3f ms; with structures and rays: waits for all %6.3f, not for builds %6.3f; hits alike: %s\n", names[kind], other, all, beside, [hitAll isEqual:hitBeside] ? "yes" : "NO"); fflush(stdout); }
    return 0; } }
