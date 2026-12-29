// two-addresses.m: one memory at two GPU addresses: written at one, read at the other, behind each sort of barrier. How many words come back stale. Metal 4, bounded: 64 rounds a case, no loops in the kernels.
// clang -fobjc-arc -O2 -framework Metal -framework Foundation two-addresses.m -o /tmp/x
#import <Metal/Metal.h>
int main(void) { @autoreleasepool {
  id<MTLDevice> d = MTLCreateSystemDefaultDevice(); NSError *e = nil; id<MTL4CommandQueue> q = [d newMTL4CommandQueue]; const NSUInteger SIZE = 16 << 20, WORDS = SIZE / 4;
  id<MTLLibrary> l = [d newLibraryWithSource:@"#include <metal_stdlib>\nusing namespace metal;\nkernel void put(device uint *a [[buffer(0)]], constant uint &v [[buffer(3)]], uint i [[thread_position_in_grid]]) { a[i] = v + i; }\nkernel void look(device uint *a [[buffer(0)]], device atomic_uint *n [[buffer(1)]], constant uint &v [[buffer(3)]], uint i [[thread_position_in_grid]]) { if (a[i] != v + i) atomic_fetch_add_explicit(n, 1, memory_order_relaxed); }\n" options:nil error:&e]; if (!l) { NSLog(@"%@", e); return 1; }
  id<MTLComputePipelineState> put = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"put"] error:nil], look = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"look"] error:nil];
  MTLHeapDescriptor *hd = [MTLHeapDescriptor new]; hd.type = MTLHeapTypePlacement; hd.storageMode = MTLStorageModeShared; hd.hazardTrackingMode = MTLHazardTrackingModeUntracked; hd.maxCompatiblePlacementSparsePageSize = MTLSparsePageSize64; hd.size = SIZE; id<MTLHeap> h = [d newHeapWithDescriptor:hd];
  id<MTLBuffer> own = [h newBufferWithLength:SIZE options:MTLResourceStorageModeShared | MTLResourceHazardTrackingModeUntracked offset:0];
  id<MTLBuffer> x[2]; for (int i = 0; i < 2; i++) { x[i] = [d newBufferWithLength:SIZE options:MTLResourceStorageModePrivate | MTLResourceHazardTrackingModeUntracked placementSparsePageSize:MTLSparsePageSize64]; MTL4UpdateSparseBufferMappingOperation o = {.mode = MTLSparseTextureMappingModeMap, .bufferRange = NSMakeRange(0, SIZE >> 16), .heapOffset = 0}; [q updateBufferMappings:x[i] heap:h operations:&o count:1]; }
  id<MTLBuffer> c = [d newBufferWithLength:1 << 16 options:MTLResourceStorageModeShared];
  id<MTLResidencySet> rs = [d newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:nil]; [rs addAllocation:h]; [rs addAllocation:own]; [rs addAllocation:x[0]]; [rs addAllocation:x[1]]; [rs addAllocation:c]; [rs commit]; [q addResidencySet:rs];
  MTL4ArgumentTableDescriptor *ad = [MTL4ArgumentTableDescriptor new]; ad.maxBufferBindCount = 4; id<MTL4ArgumentTable> t = [d newArgumentTableWithDescriptor:ad error:nil]; id<MTL4CommandAllocator> al = [d newCommandAllocator];
  const char *names[] = {"no barrier", "order only", "device", "device + alias"}; const char *pairs[] = {"range to range", "range to section's own", "same address"};
  for (int pair = 0; pair < 3; pair++) for (int k = 0; k < 4; k++) { uint32_t *n = c.contents; n[0] = 0; [al reset]; id<MTL4CommandBuffer> cb = [d newCommandBuffer]; [cb beginCommandBufferWithAllocator:al]; id<MTL4ComputeCommandEncoder> en = [cb computeCommandEncoder]; [en setArgumentTable:t];
    void (^wait)(MTL4VisibilityOptions) = ^(MTL4VisibilityOptions v) { [en barrierAfterEncoderStages:MTLStageDispatch beforeEncoderStages:MTLStageDispatch visibilityOptions:v]; };
    [t setAddress:c.gpuAddress atIndex:1]; id<MTLBuffer> from = x[0], to = pair == 0 ? x[1] : pair == 1 ? own : x[0];
    for (int r = 0; r < 64; r++) { NSUInteger words = r % 4 == 0 ? 256 : r % 4 == 1 ? 16384 : r % 4 == 2 ? 262144 : WORDS; n[64 + r] = r * 7919 + k * 65537 + pair * 99991; [t setAddress:c.gpuAddress + (64 + r) * 4 atIndex:3];
      // The reader's address has the old words in the caches first.
      [en setComputePipelineState:look]; [t setAddress:to.gpuAddress atIndex:0]; [t setAddress:c.gpuAddress + 4 atIndex:1]; [en dispatchThreads:MTLSizeMake(words, 1, 1) threadsPerThreadgroup:MTLSizeMake(256, 1, 1)]; wait(MTL4VisibilityOptionDevice | MTL4VisibilityOptionResourceAlias);
      [en setComputePipelineState:put]; [t setAddress:from.gpuAddress atIndex:0]; [en dispatchThreads:MTLSizeMake(words, 1, 1) threadsPerThreadgroup:MTLSizeMake(256, 1, 1)];
      if (k) wait(k == 1 ? MTL4VisibilityOptionNone : k == 2 ? MTL4VisibilityOptionDevice : MTL4VisibilityOptionDevice | MTL4VisibilityOptionResourceAlias);
      [en setComputePipelineState:look]; [t setAddress:to.gpuAddress atIndex:0]; [t setAddress:c.gpuAddress atIndex:1]; [en dispatchThreads:MTLSizeMake(words, 1, 1) threadsPerThreadgroup:MTLSizeMake(256, 1, 1)]; wait(MTL4VisibilityOptionDevice | MTL4VisibilityOptionResourceAlias); }
    [en endEncoding]; [cb endCommandBuffer]; dispatch_semaphore_t s = dispatch_semaphore_create(0); __block bool bad = false; MTL4CommitOptions *o = [MTL4CommitOptions new]; [o addFeedbackHandler:^(id<MTL4CommitFeedback> f) { bad = f.error != nil; if (f.error) NSLog(@"%@", f.error); dispatch_semaphore_signal(s); }];
    [q commit:&cb count:1 options:o]; if (dispatch_semaphore_wait(s, dispatch_time(DISPATCH_TIME_NOW, 4 * NSEC_PER_SEC)) || bad) { puts("GPU error or too long"); return 1; }
    printf("%-24s %-16s stale words %u\n", pairs[pair], names[k], n[0]); }
} return 0; }
