// buffer-mapping-stall.m: how long the GPU stands still between two commits of one queue when tiles of a placement heap are
// mapped into a sparse buffer (the layer's ranges of the game's addresses, metal4_memory.m) in between, by where and when the
// mapping is handed in:
//   as today      same queue, directly in front of the second commit
//   early         same queue, directly behind the FIRST commit, while the GPU still works on it; the second commit 2 ms later
//   other queue   a second queue, in front of the second commit, nothing orders the two
//   other+event   a second queue, which then signals an event the first queue waits for in front of the second commit
//   one run       as today, but the same tiles as ONE operation over a run of tiles (does Metal charge by operation or by tile?)
// Then, once for each way: is the mapping there when the list behind it runs? A list writes 7 into the first float of every
// tile through a range never mapped before; the bytes are read back from the section. "256 of 256" is whole.
// Bounded: 6 counts x 5 ways x 12 rounds of two commits of a few ms, 64 MB of heap, stops at the first error or late answer.
// xcrun clang -O1 -fobjc-arc -framework Metal -framework QuartzCore -framework Foundation buffer-mapping-stall.m -o /tmp/buffer-mapping-stall
// NOT RUN YET (the game was running when it was written).
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#import <unistd.h>
enum { TILES = 512, TILE = 65536, ROUNDS = 12, WAYS = 5 };
static const char *const names[WAYS] = {"as today", "early", "other queue", "other+event", "one run"};
static id<MTLDevice> d;
static id<MTLBuffer> section, range;
static id<MTL4CommandQueue> q, other;
static id<MTLSharedEvent> mapped;
static uint64_t mappedValue;
static NSUInteger turn;

// `count` operations of one tile each in one call, as the layer's `seamsMapTiles` hands them in; mapped over, never unmapped.
static void map(id<MTL4CommandQueue> queue, id<MTLBuffer> into, int count, bool asOneRun) {
    if (!count) return;
    if (asOneRun) {
        MTL4UpdateSparseBufferMappingOperation run = {.mode = MTLSparseTextureMappingModeMap, .bufferRange = NSMakeRange(0, count), .heapOffset = (turn & 1) * (2 * TILES - count)};
        [queue updateBufferMappings:into heap:section.heap operations:&run count:1];
        return;
    }
    MTL4UpdateSparseBufferMappingOperation *o = calloc(count, sizeof *o);
    for (int i = 0; i < count; i++) {
        o[i] = (MTL4UpdateSparseBufferMappingOperation){.mode = MTLSparseTextureMappingModeMap, .bufferRange = NSMakeRange(i, 1), .heapOffset = (i + turn) % TILES};
    }
    [queue updateBufferMappings:into heap:section.heap operations:o count:count];
    free(o);
}

// The mapping of the way, at the moment `before` (in front of the second commit) or not (behind the first).
static void mapTheWay(int way, bool before, id<MTLBuffer> into, int count) {
    if (way == 1 ? before : !before) return;
    map(way == 2 || way == 3 ? other : q, into, count, way == 4);
    if (way == 3 && count) {
        [other signalEvent:mapped value:++mappedValue];
        [q waitForEvent:mapped value:mappedValue];
    }
}

static int byValue(const void *x, const void *y) {
    double u = *(const double *)x, v = *(const double *)y;
    return (u > v) - (u < v);
}

int main(void) {
    @autoreleasepool {
        d = MTLCreateSystemDefaultDevice();
        NSError *e = nil;
        id<MTLLibrary> l = [d newLibraryWithSource:@"#include <metal_stdlib>\nusing namespace metal;\n"
                                                    "kernel void work(device float *b [[buffer(0)]], uint i [[thread_position_in_grid]]) { float x = b[i]; for (int n = 0; n < 200; n++) x = x * 1.0001f + 0.5f; b[i] = x; }\n"
                                                    "kernel void mark(device float *r [[buffer(0)]], uint i [[thread_position_in_grid]]) { r[i * 16384] = 7.0f; }"
                                           options:nil
                                             error:&e];
        id<MTLComputePipelineState> work = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"work"] error:&e];
        id<MTLComputePipelineState> mark = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"mark"] error:&e];
        id<MTLBuffer> b = [d newBufferWithLength:4 << 20 options:MTLResourceStorageModePrivate];
        MTLHeapDescriptor *h = [MTLHeapDescriptor new];
        h.type = MTLHeapTypePlacement;
        h.storageMode = MTLStorageModeShared;
        h.hazardTrackingMode = MTLHazardTrackingModeUntracked;
        h.maxCompatiblePlacementSparsePageSize = MTLSparsePageSize64;
        h.size = (NSUInteger)2 * TILES * TILE;
        section = [[d newHeapWithDescriptor:h] newBufferWithLength:h.size options:MTLResourceStorageModeShared | MTLResourceHazardTrackingModeUntracked offset:0];
        id<MTLBuffer> (^aRange)(void) = ^{
            return [d newBufferWithLength:(NSUInteger)TILES * TILE options:MTLResourceStorageModePrivate | MTLResourceHazardTrackingModeUntracked placementSparsePageSize:MTLSparsePageSize64];
        };
        range = aRange();
        if (!work || !mark || !b || !section || !range) {
            printf("not made: %s\n", e.description.UTF8String ?: "a buffer or the heap");
            return 1;
        }
        q = [d newMTL4CommandQueue];
        other = [d newMTL4CommandQueue];
        mapped = [d newSharedEvent];
        id<MTLResidencySet> r = [d newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:&e];
        [r addAllocation:b];
        [r addAllocation:section.heap];
        [r addAllocation:range];
        [r commit];
        [q addResidencySet:r];
        [other addResidencySet:r];
        MTL4ArgumentTableDescriptor *ad = [MTL4ArgumentTableDescriptor new];
        ad.maxBufferBindCount = 1;
        id<MTL4ArgumentTable> a = [d newArgumentTableWithDescriptor:ad error:&e];
        id<MTLSharedEvent> done = [d newSharedEvent];
        __block uint64_t n = 0;
        __block NSError *failed = nil;
        static double from[2], to[2];

        // One commit of `dispatches` of the pipeline over the buffer at `address`; its times go to place `w`.
        bool (^commit)(id<MTLComputePipelineState>, MTLGPUAddress, NSUInteger, int, int, dispatch_group_t) =
            ^bool(id<MTLComputePipelineState> pipeline, MTLGPUAddress address, NSUInteger threads, int dispatches, int w, dispatch_group_t g) {
              id<MTL4CommandAllocator> al = [d newCommandAllocator];
              id<MTL4CommandBuffer> cb = [d newCommandBuffer];
              [cb beginCommandBufferWithAllocator:al];
              id<MTL4ComputeCommandEncoder> en = [cb computeCommandEncoder];
              [en setComputePipelineState:pipeline];
              [a setAddress:address atIndex:0];
              [en setArgumentTable:a];
              for (int s = 0; s < dispatches; s++) [en dispatchThreads:MTLSizeMake(threads, 1, 1) threadsPerThreadgroup:MTLSizeMake(256, 1, 1)];
              [en endEncoding];
              [cb endCommandBuffer];
              MTL4CommitOptions *o = [MTL4CommitOptions new];
              dispatch_group_enter(g);
              [o addFeedbackHandler:^(id<MTL4CommitFeedback> f) {
                  if (f.error) failed = f.error;
                  from[w] = f.GPUStartTime;
                  to[w] = f.GPUEndTime;
                  dispatch_group_leave(g);
              }];
              [q commit:&cb count:1 options:o];
              [q signalEvent:done value:++n];
              return true;
            };

        int counts[] = {0, 16, 64, 128, 256, 512};
        printf("%-13s", "operations");
        for (int c = 0; c < 6; c++) printf("%9d", counts[c]);
        puts("\nGPU idle between the two commits, ms (middle of 12); the first commit's own time in brackets at 0 operations");
        for (int way = 0; way < WAYS; way++) {
            printf("%-13s", names[way]);
            for (int c = 0; c < 6; c++) {
                double gaps[ROUNDS], first = 0;
                for (int k = 0; k < ROUNDS; k++) {
                    turn += 1;
                    dispatch_group_t g = dispatch_group_create();
                    commit(work, b.gpuAddress, 1 << 20, 8, 0, g);
                    mapTheWay(way, false, range, counts[c]);
                    // What the layer does between two commits: about the time it encodes a list of the game.
                    usleep(2000);
                    mapTheWay(way, true, range, counts[c]);
                    commit(work, b.gpuAddress, 1 << 20, 8, 1, g);
                    if (![done waitUntilSignaledValue:n timeoutMS:4000] || dispatch_group_wait(g, dispatch_time(DISPATCH_TIME_NOW, 4 * NSEC_PER_SEC)) || failed) {
                        printf("\nstopped: %s\n", failed ? failed.description.UTF8String : "no answer in 4 s");
                        return 1;
                    }
                    gaps[k] = (from[1] - to[0]) * 1e3;
                    first = (to[0] - from[0]) * 1e3;
                }
                qsort(gaps, ROUNDS, sizeof *gaps, byValue);
                printf("%9.3f", gaps[ROUNDS / 2]);
                if (c == 0) printf(" [%.1f]", first);
            }
            puts("");
        }

        puts("is the mapping there when the list directly behind it runs? tiles marked, of 256");
        for (int way = 0; way < WAYS; way++) {
            id<MTLBuffer> fresh = aRange();
            [r addAllocation:fresh];
            [r commit];
            memset(section.contents, 0, section.length);
            turn = 0;
            dispatch_group_t g = dispatch_group_create();
            commit(work, b.gpuAddress, 1 << 20, 8, 0, g);
            mapTheWay(way, false, fresh, 256);
            mapTheWay(way, true, fresh, 256);
            commit(mark, fresh.gpuAddress, 256, 1, 1, g);
            if (![done waitUntilSignaledValue:n timeoutMS:4000] || dispatch_group_wait(g, dispatch_time(DISPATCH_TIME_NOW, 4 * NSEC_PER_SEC)) || failed) {
                printf("stopped: %s\n", failed ? failed.description.UTF8String : "no answer in 4 s");
                return 1;
            }
            int marked = 0;
            for (int i = 0; i < 256; i++) marked += ((const float *)section.contents)[(size_t)i * 16384] == 7.0f;
            printf("%-13s%9d\n", names[way], marked);
        }
        return 0;
    }
}
