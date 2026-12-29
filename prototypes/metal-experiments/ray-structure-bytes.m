// ray-structure-bytes.m: can a built bottom level be kept as bytes? One mesh is built at several places of a private placement
// heap (Metal allows no other) and in a second heap; the GPU copies the bytes out through a buffer over the heap, the CPU compares. Nothing copied by hand is ever traced. Then: how long builds take by usage.
#import <Metal/Metal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static id<MTLDevice> device; static id<MTL4CommandQueue> queue; static id<MTL4CommandAllocator> allocator; static id<MTLResidencySet> set; static id<MTLSharedEvent> event; static uint64_t at;
static double run(void (^work)(id<MTL4ComputeCommandEncoder>)) {
    [set commit]; [allocator reset]; id<MTL4CommandBuffer> list = [device newCommandBuffer]; [list beginCommandBufferWithAllocator:allocator]; [list useResidencySet:set];
    id<MTL4ComputeCommandEncoder> e = [list computeCommandEncoder]; work(e); [e endEncoding]; [list endCommandBuffer];
    __block double seconds = -1; __block NSError *failed = nil; dispatch_semaphore_t done = dispatch_semaphore_create(0);
    MTL4CommitOptions *o = [MTL4CommitOptions new]; [o addFeedbackHandler:^(id<MTL4CommitFeedback> f) { seconds = f.GPUEndTime - f.GPUStartTime; failed = f.error; dispatch_semaphore_signal(done); }];
    [queue commit:&list count:1 options:o]; if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 5 * NSEC_PER_SEC))) { puts("no answer in 5 s: stopped"); exit(1); }
    if (failed) { printf("GPU error, stopped: %s\n", failed.localizedDescription.UTF8String); exit(1); } return seconds * 1e3; }
int main(void) { @autoreleasepool {
    device = MTLCreateSystemDefaultDevice(); queue = [device newMTL4CommandQueue]; allocator = [device newCommandAllocator]; set = [device newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:nil];
    MTLAccelerationStructureUsage uses[] = {MTLAccelerationStructureUsageNone, MTLAccelerationStructureUsagePreferFastBuild, MTLAccelerationStructureUsagePreferFastIntersection, MTLAccelerationStructureUsageRefit}; const char *names[] = {"none", "fast build", "fast intersection", "refit"};
    for (int side = 16; side <= 256; side *= 4) { int triangles = side * side * 2; id<MTLBuffer> v = [device newBufferWithLength:triangles * 36 options:0]; float *p = v.contents; srand(7);
        float *h = malloc((side + 1) * (side + 1) * 4); for (int i = 0; i < (side + 1) * (side + 1); i++) h[i] = rand() / (float)RAND_MAX;
        for (int y = 0; y < side; y++) for (int x = 0; x < side; x++) { int c[6][2] = {{x, y}, {x + 1, y}, {x, y + 1}, {x + 1, y}, {x + 1, y + 1}, {x, y + 1}}; for (int k = 0; k < 6; k++) { *p++ = c[k][0]; *p++ = h[c[k][1] * (side + 1) + c[k][0]]; *p++ = c[k][1]; } } free(h);
        [set addAllocation:v];
        for (int u = 0; u < 4; u++) { MTL4AccelerationStructureTriangleGeometryDescriptor *g = [MTL4AccelerationStructureTriangleGeometryDescriptor new]; g.vertexBuffer = MTL4BufferRangeMake(v.gpuAddress, v.length); g.vertexStride = 12; g.vertexFormat = MTLAttributeFormatFloat3; g.triangleCount = triangles; g.opaque = YES;
            MTL4PrimitiveAccelerationStructureDescriptor *d = [MTL4PrimitiveAccelerationStructureDescriptor new]; d.geometryDescriptors = @[ g ]; d.usage = uses[u];
            MTLAccelerationStructureSizes z = [device accelerationStructureSizesWithDescriptor:d]; MTLSizeAndAlign n = [device heapAccelerationStructureSizeAndAlignWithSize:z.accelerationStructureSize]; NSUInteger step = (n.size + n.align - 1) / n.align * n.align;
            MTLHeapDescriptor *hd = [MTLHeapDescriptor new]; hd.type = MTLHeapTypePlacement; hd.storageMode = MTLStorageModePrivate; hd.size = step * 3; id<MTLHeap> a = [device newHeapWithDescriptor:hd], b = [device newHeapWithDescriptor:hd]; if (!a || !b) { puts("no placement heap"); return 0; }
            id<MTLBuffer> scratch = [device newBufferWithLength:z.buildScratchBufferSize + 256 options:MTLResourceStorageModePrivate], ba = [a newBufferWithLength:step * 3 options:MTLResourceStorageModePrivate offset:0], bb = [b newBufferWithLength:step * 3 options:MTLResourceStorageModePrivate offset:0], out = [device newBufferWithLength:step options:0];
            id<MTLAccelerationStructure> s[4] = {[a newAccelerationStructureWithSize:z.accelerationStructureSize offset:0], [a newAccelerationStructureWithSize:z.accelerationStructureSize offset:step], [b newAccelerationStructureWithSize:z.accelerationStructureSize offset:step * 2], [a newAccelerationStructureWithSize:z.accelerationStructureSize offset:0]};
            if (!s[0] || !s[1] || !s[2] || !ba || !bb) { puts("the heap takes no ray structure"); return 0; }
            for (id x in @[ a, b, scratch, out ]) [set addAllocation:x]; run(^(id<MTL4ComputeCommandEncoder> e) { [e fillBuffer:ba range:NSMakeRange(0, step * 3) value:0]; [e fillBuffer:bb range:NSMakeRange(0, step * 3) value:0]; }); double ms[4]; unsigned char *got[4];
            for (int i = 0; i < 4; i++) { id<MTLAccelerationStructure> one = s[i]; ms[i] = run(^(id<MTL4ComputeCommandEncoder> e) { [e buildAccelerationStructure:one descriptor:d scratchBuffer:MTL4BufferRangeMake(scratch.gpuAddress, scratch.length)]; }); id<MTLBuffer> from = i == 2 ? bb : ba; NSUInteger where = (i == 1 ? 1 : i == 2 ? 2 : 0) * step; run(^(id<MTL4ComputeCommandEncoder> e) { [e copyFromBuffer:from sourceOffset:where toBuffer:out destinationOffset:0 size:step]; }); got[i] = malloc(step); memcpy(got[i], out.contents, step); }
            unsigned char *first = got[0], *w[3] = {got[1], got[2], got[3]}; const char *wn[3] = {"other place", "other heap", "same place again"}; NSUInteger used = 0; for (NSUInteger i = 0; i < z.accelerationStructureSize; i++) used += first[i] != 0;
            printf("%6d triangles, %-17s size %8lu, not zero %8lu, build ms %.2f %.2f %.2f %.2f |", triangles, names[u], (unsigned long)z.accelerationStructureSize, (unsigned long)used, ms[0], ms[1], ms[2], ms[3]);
            for (int i = 0; i < 3; i++) { NSUInteger bad = 0, words = 0; long long delta = 0; int same = 1; for (NSUInteger k = 0; k + 8 <= z.accelerationStructureSize; k += 8) { unsigned long long A, B; memcpy(&A, first + k, 8); memcpy(&B, w[i] + k, 8); if (A != B) { if (words && (long long)(B - A) != delta) same = 0; delta = B - A; words++; } } for (NSUInteger k = 0; k < z.accelerationStructureSize; k++) bad += first[k] != w[i][k]; printf(" %s: %lu bytes differ in %lu words%s;", wn[i], (unsigned long)bad, (unsigned long)words, words && same ? " by one distance" : ""); }
            puts("");
            if (triangles == 512) { printf("    addresses: heaps %llx %llx, step %lx, ids %llx %llx %llx, scratch %llx, vertices %llx\n", ba.gpuAddress, bb.gpuAddress, (unsigned long)step, s[0].gpuResourceID._impl, s[1].gpuResourceID._impl, s[2].gpuResourceID._impl, scratch.gpuAddress, v.gpuAddress);
                for (NSUInteger k = 0; k + 8 <= z.accelerationStructureSize; k += 8) { unsigned long long q[4]; int unlike = 0; for (int i = 0; i < 4; i++) { memcpy(&q[i], got[i] + k, 8); unlike |= q[i] != q[0]; } if (unlike) printf("    at %5lx: %016llx %016llx %016llx %016llx\n", (unsigned long)k, q[0], q[1], q[2], q[3]); }
                // Words that look like an address in the heap although they are alike in all: none may be missed.
                int near = 0; for (NSUInteger k = 0; k + 8 <= z.accelerationStructureSize; k += 4) { unsigned long long q; memcpy(&q, got[0] + k, 8); near += q >= ba.gpuAddress && q < ba.gpuAddress + step * 3; near += q >= v.gpuAddress && q < v.gpuAddress + v.length; } printf("    words that are an address in the heap or the vertices: %d\n", near); }
            for (int i = 0; i < 4; i++) free(got[i]); for (id x in @[ a, b, scratch, out ]) [set removeAllocation:x]; }
        [set removeAllocation:v]; } } return 0; }
