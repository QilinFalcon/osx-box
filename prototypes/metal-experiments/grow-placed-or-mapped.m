// A texture grows by one bigger level: what do 16 to 2,048 of them (above 128 the same textures again) in one frame cost?
//   mapped: today's way, one sparse texture for life; its new level's tiles, whose bytes the CPU wrote, are mapped by a call on the drawing queue, the GPU's next work right behind.
//   placed: a new ordinary texture in a shared heap; the CPU writes the new level and copies the smaller ones from the old place (one memcpy, same order).
// Both write the same bytes (BC7, 512x512 level over a chain from 256). Given: CPU time of the thread, and from commit to the end of a small piece of GPU
// work behind it, less the same work with nothing in front. 8 rounds, the ways in turn, medians.
#import <Metal/Metal.h>
#import <mach/mach_time.h>
static double now(void) { static mach_timebase_info_data_t t; if (!t.denom) mach_timebase_info(&t); return mach_absolute_time() * (double)t.numer / t.denom / 1e6; }
static int cmp(const void *a, const void *b) { double x = *(double *)a - *(double *)b; return x < 0 ? -1 : x > 0; }
enum { MOST = 128, ROUNDS = 8, LEVEL = 262144, CHAIN = 349952, REST = 87808 };
int main(void) { @autoreleasepool {
  id<MTLDevice> d = MTLCreateSystemDefaultDevice(); id<MTL4CommandQueue> q = [d newMTL4CommandQueue]; id<MTL4CommandAllocator> al = [d newCommandAllocator]; id<MTLSharedEvent> done = [d newSharedEvent]; __block uint64_t turn = 0; NSError *er = nil;
  size_t room = (size_t)MOST * 2 * 393216; MTLHeapDescriptor *hd = [MTLHeapDescriptor new]; hd.type = MTLHeapTypePlacement; hd.storageMode = MTLStorageModeShared; hd.size = room; hd.hazardTrackingMode = MTLHazardTrackingModeUntracked; id<MTLHeap> placed = [d newHeapWithDescriptor:hd];
  hd.maxCompatiblePlacementSparsePageSize = MTLSparsePageSize16; id<MTLHeap> tiles = [d newHeapWithDescriptor:hd];
  id<MTLBuffer> pm = [placed newBufferWithLength:room options:MTLResourceStorageModeShared | MTLResourceHazardTrackingModeUntracked offset:0], tm = [tiles newBufferWithLength:room options:MTLResourceStorageModeShared | MTLResourceHazardTrackingModeUntracked offset:0], a = [d newBufferWithLength:1 << 20 options:MTLResourceStorageModeShared];
  id<MTLResidencySet> set = [d newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:&er]; for (id<MTLAllocation> x in @[placed, tiles, a]) [set addAllocation:x]; [set commit]; [set requestResidency]; [q addResidencySet:set]; memset(pm.contents, 1, room); memset(tm.contents, 1, room);
  uint8_t *fresh = malloc(LEVEL); memset(fresh, 7, LEVEL);
  MTLTextureDescriptor *t = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBC7_RGBAUnorm width:512 height:512 mipmapped:YES]; t.usage = MTLTextureUsageShaderRead; t.hazardTrackingMode = MTLHazardTrackingModeUntracked; t.storageMode = MTLStorageModeShared; MTLTextureDescriptor *st = [t copy]; st.storageMode = MTLStorageModePrivate; st.placementSparsePageSize = MTLSparsePageSize16;
  NSMutableArray<id<MTLTexture>> *sparse = [NSMutableArray new]; for (int i = 0; i < MOST; i++) { id<MTLTexture> s = [d newTextureWithDescriptor:st]; if (!s) { printf("no sparse texture\n"); return 1; } [sparse addObject:s]; }
  double (^behind)(void) = ^{ [al reset]; id<MTL4CommandBuffer> cb = [d newCommandBuffer]; [cb beginCommandBufferWithAllocator:al]; id<MTL4ComputeCommandEncoder> e = [cb computeCommandEncoder]; [e barrierAfterQueueStages:MTLStageResourceState beforeStages:MTLStageBlit visibilityOptions:MTL4VisibilityOptionDevice]; [e fillBuffer:a range:NSMakeRange(0, 4096) value:1]; [e endEncoding]; [cb endCommandBuffer]; double b = now(); [q commit:&cb count:1]; [q signalEvent:done value:++turn]; if (![done waitUntilSignaledValue:turn timeoutMS:3000]) { printf("GPU did not finish\n"); exit(1); } return now() - b; };
  int counts[] = {16, 128, 512, 2048}; for (int c = 0; c < 4; c++) { int n = counts[c]; static double v[5][ROUNDS]; for (int r = 0; r < ROUNDS; r++) { @autoreleasepool {
      v[0][r] = behind();
      double b = now(); for (int i = 0; i < n; i++) memcpy((uint8_t *)tm.contents + (size_t)(i % MOST * 2 + (r & 1)) * 262144, fresh, LEVEL); double bytes = now() - b;
      b = now(); for (int i = 0; i < n; i++) { MTL4UpdateSparseTextureMappingOperation op = {.mode = MTLSparseTextureMappingModeMap, .textureRegion = MTLRegionMake3D(0, 0, 0, 4, 4, 1), .textureLevel = 0, .textureSlice = 0, .heapOffset = (NSUInteger)(i % MOST * 2 + ((r + i / MOST) & 1)) * 16}; [q updateTextureMappings:sparse[i % MOST] heap:tiles operations:&op count:1]; }
      v[1][r] = now() - b; v[2][r] = behind();
      NSMutableArray *made = [NSMutableArray new]; b = now(); for (int i = 0; i < n; i++) { size_t to = (size_t)(i % MOST * 2 + (r & 1)) * 393216, was = (size_t)(i % MOST * 2 + !(r & 1)) * 393216; id<MTLTexture> x = [placed newTextureWithDescriptor:t offset:to]; if (!x) { printf("refused\n"); return 1; } [made addObject:x]; memcpy((uint8_t *)pm.contents + to, fresh, LEVEL); memcpy((uint8_t *)pm.contents + to + LEVEL, (uint8_t *)pm.contents + was, REST); }
      v[3][r] = now() - b - bytes; v[4][r] = behind(); } }
    for (int k = 0; k < 5; k++) qsort(v[k], ROUNDS, sizeof(double), cmp); int m = ROUNDS / 2;
    printf("%4d growing: mapped CPU %.3f ms, next work later by %.3f (worst %.3f) | placed CPU %.3f ms over the bytes alone, next work later by %.3f (worst %.3f) | nothing: %.3f\n", n, v[1][m], v[2][m] - v[0][m], v[2][ROUNDS - 1] - v[0][m], v[3][m], v[4][m] - v[0][m], v[4][ROUNDS - 1] - v[0][m], v[0][m]); }
} }
