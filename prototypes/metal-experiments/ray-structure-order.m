// ray-structure-order.m: what the ORDER of ray structure work costs on the GPU, for one frame's worth of builds as run 81 lists them.
//   clang -fobjc-arc -O2 -framework Metal -framework Foundation ray-structure-order.m -o /tmp/... && ./...   (only with the game closed)
// Bottom levels: 48 of 200 to 6,000 triangles, each with a dispatch that makes its triangles in front, in four orders:
//   "in turn"      dispatch, barrier, build, and so on (the layer up to run 81)
//   "sixteen"      sixteen dispatches, barrier, sixteen builds, barrier, three times
//   "together"     all dispatches, one barrier, all builds
//   "all waits"    as "together", but each build waits for the one before: what overlap is worth
// Top levels: five as the game builds them (4,000, 2,000, 100, 60, 2 instances), copies between or in front, room for the next
// power of two or for exactly the count, the count read on the GPU or told, and refitted.
// Middle of nine, short commits one after the other, stops at the first GPU error or after 5 s without an answer.
#import <Metal/Metal.h>
#include <stdio.h>
#include <stdlib.h>
typedef id<MTL4ComputeCommandEncoder> E;
typedef id<MTLAccelerationStructure> S;
static id<MTLDevice> device; static id<MTL4CommandQueue> queue; static id<MTL4CommandAllocator> allocator; static id<MTLResidencySet> set;
enum { D = MTLStageDispatch, B = MTLStageBlit, A = MTLStageAccelerationStructure, COUNT = 48, TOPS = 5 };
static double once(void (^work)(E)) {
    [set commit]; [allocator reset];
    id<MTL4CommandBuffer> list = [device newCommandBuffer]; [list beginCommandBufferWithAllocator:allocator]; [list useResidencySet:set];
    E e = [list computeCommandEncoder]; work(e); [e endEncoding]; [list endCommandBuffer];
    __block double s = -1; __block NSError *bad = nil; dispatch_semaphore_t done = dispatch_semaphore_create(0);
    MTL4CommitOptions *o = [MTL4CommitOptions new];
    [o addFeedbackHandler:^(id<MTL4CommitFeedback> f) { s = f.GPUEndTime - f.GPUStartTime; bad = f.error; dispatch_semaphore_signal(done); }];
    [queue commit:&list count:1 options:o];
    if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 5 * NSEC_PER_SEC))) { puts("no answer in 5 s, stopped"); exit(1); }
    if (bad) { printf("GPU error, stopped: %s\n", bad.localizedDescription.UTF8String); exit(1); }
    return s * 1e3;
}
static int byValue(const void *a, const void *b) { double x = *(double *)a, y = *(double *)b; return (x > y) - (x < y); }
static void timed(const char *what, void (^work)(E)) {
    double t[9]; for (int i = 0; i < 9; i++) t[i] = once(work);
    qsort(t, 9, 8, byValue); printf("%-52s %.3f ms (%.3f to %.3f)\n", what, t[4], t[0], t[8]); fflush(stdout);
}
static id<MTLBuffer> buffer(NSUInteger n) { id<MTLBuffer> b = [device newBufferWithLength:n options:0]; memset(b.contents, 0, n); [set addAllocation:b]; return b; }
static S structure(NSUInteger n) { S s = [device newAccelerationStructureWithSize:n]; [set addAllocation:s]; return s; }
static void waits(E e, MTLStages after, MTLStages before) { [e barrierAfterEncoderStages:after beforeEncoderStages:before visibilityOptions:MTL4VisibilityOptionDevice]; }
static NSUInteger up(NSUInteger n) { return (n + 255) / 256 * 256; }

int main(void) { @autoreleasepool {
    device = MTLCreateSystemDefaultDevice(); queue = [device newMTL4CommandQueue]; allocator = [device newCommandAllocator];
    set = [device newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:nil]; NSError *error = nil;
    id<MTLLibrary> library = [device newLibraryWithSource:@"#include <metal_stdlib>\nusing namespace metal;\n"
        "kernel void make(device const packed_float3 *in [[buffer(0)]], device packed_float3 *out [[buffer(1)]], uint i [[thread_position_in_grid]]) { for (uint k = 0; k < 3; k++) out[i * 3 + k] = in[i * 3 + k]; }" options:nil error:&error];
    id<MTLComputePipelineState> make = library ? [device newComputePipelineStateWithFunction:[library newFunctionWithName:@"make"] error:&error] : nil;
    if (!make) { puts(error.localizedDescription.UTF8String); return 1; }
    MTL4ArgumentTableDescriptor *td = [MTL4ArgumentTableDescriptor new]; td.maxBufferBindCount = 2; id<MTL4ArgumentTable> table = [device newArgumentTableWithDescriptor:td error:nil];

    static NSUInteger triangles[COUNT], first[COUNT + 1]; srand(5); first[0] = 0;
    for (int i = 0; i < COUNT; i++) { triangles[i] = 200 + (i % 8 == 0 ? 5800 : rand() % 1800); first[i + 1] = first[i] + triangles[i]; }
    id<MTLBuffer> source = buffer(first[COUNT] * 36), pool = buffer(first[COUNT] * 36); float *p = source.contents;
    for (NSUInteger t = 0; t < first[COUNT]; t++) { float at[3]; for (int k = 0; k < 3; k++) at[k] = rand() % 4096 / 64.f; for (int c = 0; c < 9; c++) *p++ = at[c % 3] + rand() % 256 / 256.f; }
    printf("%d bottom levels, %lu triangles\n", COUNT, (unsigned long)first[COUNT]);
    void (^makes)(E, int) = ^(E e, int i) {
        [table setAddress:source.gpuAddress + first[i] * 36 atIndex:0]; [table setAddress:pool.gpuAddress + first[i] * 36 atIndex:1];
        [e setComputePipelineState:make]; [e setArgumentTable:table]; [e dispatchThreads:MTLSizeMake(triangles[i], 1, 1) threadsPerThreadgroup:MTLSizeMake(64, 1, 1)]; };
    NSMutableArray<S> *bottoms = nil;
    MTLAccelerationStructureUsage usages[] = {MTLAccelerationStructureUsageNone, MTLAccelerationStructureUsagePreferFastBuild, MTLAccelerationStructureUsagePreferFastIntersection, MTLAccelerationStructureUsageRefit | MTLAccelerationStructureUsagePreferFastBuild};
    const char *names[] = {"no preference", "fast build", "fast intersection", "fast build, may refit"};
    for (int u = 0; u < 4; u++) {
        NSMutableArray *shapes = [NSMutableArray new]; NSMutableArray<S> *built = [NSMutableArray new]; NSUInteger *at = calloc(COUNT + 1, 8); // kept until the end
        for (int i = 0; i < COUNT; i++) {
            MTL4AccelerationStructureTriangleGeometryDescriptor *g = [MTL4AccelerationStructureTriangleGeometryDescriptor new];
            g.vertexBuffer = MTL4BufferRangeMake(pool.gpuAddress + first[i] * 36, triangles[i] * 36); g.vertexFormat = MTLAttributeFormatFloat3; g.vertexStride = 12; g.triangleCount = triangles[i]; g.opaque = YES;
            MTL4PrimitiveAccelerationStructureDescriptor *d = [MTL4PrimitiveAccelerationStructureDescriptor new]; d.geometryDescriptors = @[ g ]; d.usage = usages[u]; [shapes addObject:d];
            MTLAccelerationStructureSizes z = [device accelerationStructureSizesWithDescriptor:d]; [built addObject:structure(z.accelerationStructureSize)]; at[i + 1] = at[i] + up(MAX(z.buildScratchBufferSize, z.refitScratchBufferSize)); }
        id<MTLBuffer> scratch = buffer(at[COUNT]); if (!u) bottoms = built;
        void (^fits)(E, int, BOOL) = ^(E e, int i, BOOL refits) { MTL4BufferRange room = MTL4BufferRangeMake(scratch.gpuAddress + at[i], at[i + 1] - at[i]);
            if (refits) [e refitAccelerationStructure:built[i] descriptor:shapes[i] destination:nil scratchBuffer:room]; else [e buildAccelerationStructure:built[i] descriptor:shapes[i] scratchBuffer:room]; };
        for (int refits = 0; refits <= (u == 3); refits++) { char said[96];
#define SAY(order) (snprintf(said, 96, "%s, %s, %s", refits ? "refit" : "build", names[u], order), said)
            timed(SAY("in turn"), ^(E e) { for (int i = 0; i < COUNT; i++) { makes(e, i); waits(e, D, A); fits(e, i, refits); } });
            timed(SAY("sixteen"), ^(E e) { for (int from = 0; from < COUNT; from += 16) { for (int i = from; i < from + 16; i++) makes(e, i); waits(e, D, A); for (int i = from; i < from + 16; i++) fits(e, i, refits); waits(e, D | B | A, D | B | A); } });
            timed(SAY("together"), ^(E e) { for (int i = 0; i < COUNT; i++) makes(e, i); waits(e, D, A); for (int i = 0; i < COUNT; i++) fits(e, i, refits); });
            timed(SAY("all waits"), ^(E e) { for (int i = 0; i < COUNT; i++) makes(e, i); waits(e, D, A); for (int i = 0; i < COUNT; i++) { fits(e, i, refits); waits(e, A, A); } });
        } }
    timed("the dispatches alone", ^(E e) { for (int i = 0; i < COUNT; i++) makes(e, i); });

    static int counts[TOPS] = {4000, 2000, 100, 60, 2};
    for (int kind = 0; kind < 4; kind++) { // 0 room for the power of two, count on the GPU; 1 exact room, count on the GPU; 2 count told; 3 as 0, may refit
        NSMutableArray *shapes = [NSMutableArray new]; NSMutableArray<S> *built = [NSMutableArray new]; NSUInteger at[TOPS + 1] = {0}; NSUInteger *ats = calloc(TOPS + 1, 8); id<MTLBuffer> count = buffer(256 * TOPS), copied = buffer(1 << 20);
        for (int i = 0; i < TOPS; i++) { NSUInteger room = 64; if (kind == 1 || kind == 2) room = counts[i]; else while (room < (NSUInteger)counts[i]) room *= 2;
            id<MTLBuffer> records = buffer(room * sizeof(MTLIndirectAccelerationStructureInstanceDescriptor)); MTLIndirectAccelerationStructureInstanceDescriptor *r = records.contents;
            for (int k = 0; k < counts[i]; k++) { r[k].transformationMatrix.columns[0].x = r[k].transformationMatrix.columns[1].y = r[k].transformationMatrix.columns[2].z = 1; r[k].transformationMatrix.columns[3] = (MTLPackedFloat3){{{rand() % 4096, rand() % 4096, rand() % 64}}}; r[k].mask = 0xff; r[k].userID = k; r[k].accelerationStructureID = bottoms[k % COUNT].gpuResourceID; }
            ((uint32_t *)count.contents)[i * 64] = counts[i]; id d;
            if (kind == 2) { MTL4InstanceAccelerationStructureDescriptor *t = [MTL4InstanceAccelerationStructureDescriptor new]; t.instanceDescriptorBuffer = MTL4BufferRangeMake(records.gpuAddress, records.length); t.instanceDescriptorStride = sizeof *r; t.instanceDescriptorType = MTLAccelerationStructureInstanceDescriptorTypeIndirect; t.instanceCount = counts[i]; d = t; }
            else { MTL4IndirectInstanceAccelerationStructureDescriptor *t = [MTL4IndirectInstanceAccelerationStructureDescriptor new]; t.instanceDescriptorBuffer = MTL4BufferRangeMake(records.gpuAddress, records.length); t.instanceDescriptorStride = sizeof *r; t.instanceDescriptorType = MTLAccelerationStructureInstanceDescriptorTypeIndirect; t.maxInstanceCount = room; t.instanceCountBuffer = MTL4BufferRangeMake(count.gpuAddress + i * 256, 4); d = t; if (kind == 3) t.usage = MTLAccelerationStructureUsageRefit; }
            [shapes addObject:d]; MTLAccelerationStructureSizes z = [device accelerationStructureSizesWithDescriptor:d]; [built addObject:structure(z.accelerationStructureSize)]; ats[i + 1] = at[i + 1] = at[i] + up(MAX(z.buildScratchBufferSize, z.refitScratchBufferSize)); }
        id<MTLBuffer> scratch = buffer(at[TOPS]); const char *kinds[] = {"room 2^n, count on the GPU", "room exact, count on the GPU", "count told", "room 2^n, may refit"}; char said[96];
        void (^top)(E, int) = ^(E e, int i) { [e buildAccelerationStructure:built[i] descriptor:shapes[i] scratchBuffer:MTL4BufferRangeMake(scratch.gpuAddress + ats[i], ats[i + 1] - ats[i])]; };
        void (^copies)(E, int) = ^(E e, int i) { [e copyFromBuffer:source sourceOffset:0 toBuffer:copied destinationOffset:i * 65536 size:counts[i] * 8 + 128]; };
#define TOP(order) (snprintf(said, 96, "tops, %s, %s", kinds[kind], order), said)
        timed(TOP("copies between"), ^(E e) { for (int i = 0; i < TOPS; i++) { copies(e, i); top(e, i); } });
        timed(TOP("copies in front"), ^(E e) { for (int i = 0; i < TOPS; i++) copies(e, i); for (int i = 0; i < TOPS; i++) top(e, i); });
        timed(TOP("all waits"), ^(E e) { for (int i = 0; i < TOPS; i++) { top(e, i); waits(e, A, A); } });
        if (kind == 0) for (int i = 0; i < TOPS; i++) { snprintf(said, 96, "  the one of %d alone", counts[i]); timed(said, ^(E e) { top(e, i); }); }
        if (kind == 3) timed(TOP("refitted"), ^(E e) { for (int i = 0; i < TOPS; i++) [e refitAccelerationStructure:built[i] descriptor:shapes[i] destination:nil scratchBuffer:MTL4BufferRangeMake(scratch.gpuAddress + ats[i], ats[i + 1] - ats[i])]; });
    }
    return 0; } }
