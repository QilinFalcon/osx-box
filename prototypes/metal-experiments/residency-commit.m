// residency-commit.m: what makes `-[MTLResidencySet commit]` slow, on the thread that calls it. One set on one Metal 4 queue,
// as the layer's (metal4_queue.m); an empty list is committed first so that the set is in use. Timed, middle of 5:
//   150 stagings      150 shared buffers of 64 KiB added, then removed (what a driving frame's texture uploads do today)
//   150 sparse        150 placement sparse textures without memory added, then removed (streamed textures)
//   1 heap            one private placement heap of 256 MiB added, then removed (a new heap of tiles)
// and the first two again with 20,000 sparse textures already in the set (the game holds about 32,000).
// Bounded: no shader runs; at most 256 MiB + 10 MiB held at once, given back before the next round; ends in seconds.
// xcrun clang -O1 -fobjc-arc -framework Metal -framework QuartzCore -framework Foundation residency-commit.m -o /tmp/residency-commit
// NOT RUN YET (the game was running when it was written). Run only with the game closed and little memory wired.
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
enum { ROUNDS = 5, MANY = 150, STANDING = 20000 };
static id<MTLDevice> d;
static id<MTLResidencySet> set;

static int byValue(const void *x, const void *y) {
    double u = *(const double *)x, v = *(const double *)y;
    return (u > v) - (u < v);
}

static double committed(void) {
    double from = CACurrentMediaTime();
    [set commit];
    return (CACurrentMediaTime() - from) * 1e3;
}

static id<MTLAllocation> staging(void) { return [d newBufferWithLength:65536 options:MTLResourceStorageModeShared]; }

static id<MTLAllocation> sparse(void) {
    MTLTextureDescriptor *t = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBC7_RGBAUnorm width:1024 height:1024 mipmapped:YES];
    t.storageMode = MTLStorageModePrivate;
    t.usage = MTLTextureUsageShaderRead;
    t.placementSparsePageSize = MTLSparsePageSize64;
    return [d newTextureWithDescriptor:t];
}

static id<MTLAllocation> heap(void) {
    MTLHeapDescriptor *h = [MTLHeapDescriptor new];
    h.type = MTLHeapTypePlacement;
    h.storageMode = MTLStorageModePrivate;
    h.maxCompatiblePlacementSparsePageSize = MTLSparsePageSize64;
    h.size = 256 << 20;
    return [d newHeapWithDescriptor:h];
}

// Adds `count` of what `make` gives and commits, removes them and commits: the middle of both times.
static bool timed(const char *name, id<MTLAllocation> (*make)(void), int count) {
    double adding[ROUNDS], removing[ROUNDS];
    for (int k = 0; k < ROUNDS; k++) {
        @autoreleasepool {
            NSMutableArray<id<MTLAllocation>> *made = [NSMutableArray new];
            for (int i = 0; i < count; i++) {
                id<MTLAllocation> one = make();
                if (!one) {
                    printf("%s: the device made none\n", name);
                    return false;
                }
                [made addObject:one];
            }
            for (id<MTLAllocation> one in made) [set addAllocation:one];
            adding[k] = committed();
            for (id<MTLAllocation> one in made) [set removeAllocation:one];
            removing[k] = committed();
        }
    }
    qsort(adding, ROUNDS, sizeof *adding, byValue);
    qsort(removing, ROUNDS, sizeof *removing, byValue);
    printf("%-16s commit after adding %8.3f ms (most %8.3f), after removing %8.3f ms (most %8.3f)\n", name, adding[ROUNDS / 2], adding[ROUNDS - 1],
           removing[ROUNDS / 2], removing[ROUNDS - 1]);
    return true;
}

int main(void) {
    @autoreleasepool {
        d = MTLCreateSystemDefaultDevice();
        NSError *e = nil;
        set = [d newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:&e];
        id<MTL4CommandQueue> q = [d newMTL4CommandQueue];
        if (!set || !q) {
            puts("no set or no queue");
            return 1;
        }
        [q addResidencySet:set];
        // An empty list, so that the queue has used the set once.
        id<MTL4CommandAllocator> al = [d newCommandAllocator];
        id<MTL4CommandBuffer> cb = [d newCommandBuffer];
        id<MTLSharedEvent> done = [d newSharedEvent];
        [cb beginCommandBufferWithAllocator:al];
        [cb endCommandBuffer];
        [q commit:&cb count:1];
        [q signalEvent:done value:1];
        if (![done waitUntilSignaledValue:1 timeoutMS:4000]) {
            puts("the empty list did not run");
            return 1;
        }
        printf("set of %lu\n", (unsigned long)set.allocationCount);
        if (!timed("150 stagings", staging, MANY) || !timed("150 sparse", sparse, MANY) || !timed("1 heap", heap, 1)) return 1;

        NSMutableArray<id<MTLAllocation>> *standing = [NSMutableArray new];
        for (int i = 0; i < STANDING; i++) {
            id<MTLAllocation> one = sparse();
            if (!one) {
                printf("only %d sparse textures were made\n", i);
                break;
            }
            [standing addObject:one];
            [set addAllocation:one];
        }
        printf("set of %lu, commit of all of them %.3f ms\n", (unsigned long)set.allocationCount, committed());
        if (!timed("150 stagings", staging, MANY) || !timed("150 sparse", sparse, MANY)) return 1;
        return 0;
    }
}
