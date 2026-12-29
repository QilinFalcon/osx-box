// mapping-stall.m: how much longer two commits of one queue take together when textures get their memory in between,
// on the same queue, on a second one, or none at all: ordinary textures placed in a shared heap, written by the CPU ("placed").
// Argument: the page's KiB, 16 or 64. xcrun clang -O1 -fobjc-arc -framework Metal -framework Foundation
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
enum { KEPT = 256, SIDE = 1024, ROUNDS = 12 }; static MTLSparsePageSize PS = MTLSparsePageSize64; static NSUInteger PB = 65536; static id<MTLHeap> plain; static id<MTLBuffer> bytes; static MTLTextureDescriptor *pd; static double cpu;
static double from[2], to[2]; static id<MTLDevice> d; static id<MTLHeap> heap; static id<MTLTexture> t[KEPT]; static NSUInteger tiles, at;
static void map(id<MTL4CommandQueue> q, int n) { for (int i = 0; i < n; i++) {
  MTLSize s = [d sparseTileSizeWithTextureType:MTLTextureType2D pixelFormat:MTLPixelFormatBC7_RGBAUnorm sampleCount:1 sparsePageSize:PS];
  MTL4UpdateSparseTextureMappingOperation o = {.mode = MTLSparseTextureMappingModeMap, .textureRegion = MTLRegionMake2D(0, 0, SIDE / s.width, SIDE / s.height), .heapOffset = (at % KEPT) * tiles};
  [q updateTextureMappings:t[at++ % KEPT] heap:heap operations:&o count:1]; } }
static void place(int n) { @autoreleasepool { double b = CACurrentMediaTime(); for (int i = 0; i < n; i++) { NSUInteger o = (at++ % KEPT) << 20; id<MTLTexture> x = [plain newTextureWithDescriptor:pd offset:o]; if (!x) { puts("refused"); exit(1); } ((uint8_t *)bytes.contents)[o] = (uint8_t)i; } cpu = CACurrentMediaTime() - b; } }
int main(int argc, char **argv) { @autoreleasepool { if (argc > 1 && atoi(argv[1]) == 16) { PS = MTLSparsePageSize16; PB = 16384; } d = MTLCreateSystemDefaultDevice(); NSError *e = nil;
  id<MTLLibrary> l = [d newLibraryWithSource:@"#include <metal_stdlib>\nusing namespace metal; kernel void k(device float *b [[buffer(0)]], uint i [[thread_position_in_grid]]) { float x = b[i]; for (int n = 0; n < 200; n++) x = x * 1.0001f + 0.5f; b[i] = x; }" options:nil error:&e];
  id<MTLComputePipelineState> p = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"k"] error:&e]; id<MTLBuffer> b = [d newBufferWithLength:4 << 20 options:MTLResourceStorageModePrivate];
  tiles = SIDE * SIDE / PB; MTLHeapDescriptor *h = [MTLHeapDescriptor new]; h.type = MTLHeapTypePlacement; h.storageMode = MTLStorageModePrivate; h.size = KEPT * tiles * PB; h.maxCompatiblePlacementSparsePageSize = PS; heap = [d newHeapWithDescriptor:h];
  MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBC7_RGBAUnorm width:SIDE height:SIDE mipmapped:NO]; td.storageMode = MTLStorageModePrivate; td.placementSparsePageSize = PS;
  MTLHeapDescriptor *ph = [MTLHeapDescriptor new]; ph.type = MTLHeapTypePlacement; ph.storageMode = MTLStorageModeShared; ph.size = (NSUInteger)KEPT << 20; plain = [d newHeapWithDescriptor:ph]; bytes = [plain newBufferWithLength:ph.size options:MTLResourceStorageModeShared offset:0]; pd = [td copy]; pd.placementSparsePageSize = 0; pd.storageMode = MTLStorageModeShared; pd.usage = MTLTextureUsageShaderRead;
  for (int i = 0; i < KEPT; i++) t[i] = [d newTextureWithDescriptor:td]; if (!heap || !t[0]) { puts("no heap or texture"); return 1; }
  id<MTL4CommandQueue> q = [d newMTL4CommandQueue], other = [d newMTL4CommandQueue]; id<MTLResidencySet> r = [d newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:&e]; [r addAllocation:b]; [r addAllocation:heap]; [r addAllocation:plain]; [r commit]; [q addResidencySet:r]; [other addResidencySet:r];
  MTL4ArgumentTableDescriptor *ad = [MTL4ArgumentTableDescriptor new]; ad.maxBufferBindCount = 1; id<MTL4ArgumentTable> a = [d newArgumentTableWithDescriptor:ad error:&e]; [a setAddress:b.gpuAddress atIndex:0];
  id<MTLSharedEvent> done = [d newSharedEvent]; __block uint64_t n = 0; int counts[] = {0, 8, 64, 128, 512, 2048};
  printf("%-14s", "textures"); for (int c = 0; c < 6; c++) printf("%9d", counts[c]); puts("\nfrom the first work's start to the second's end, ms (middle of 12)");
  for (int way = 0; way < 3; way++) { printf("%-14s", way == 2 ? "placed" : way ? "second queue" : "same queue"); for (int c = 0; c < 6; c++) { double gaps[ROUNDS];
    for (int k = 0; k < ROUNDS; k++) { dispatch_group_t g = dispatch_group_create();
      for (int w = 0; w < 2; w++) { id<MTL4CommandAllocator> al = [d newCommandAllocator]; id<MTL4CommandBuffer> cb = [d newCommandBuffer]; [cb beginCommandBufferWithAllocator:al]; id<MTL4ComputeCommandEncoder> en = [cb computeCommandEncoder];
        [en setComputePipelineState:p]; [en setArgumentTable:a]; for (int s = 0; s < 8; s++) [en dispatchThreads:MTLSizeMake(1 << 20, 1, 1) threadsPerThreadgroup:MTLSizeMake(256, 1, 1)]; [en endEncoding]; [cb endCommandBuffer];
        MTL4CommitOptions *o = [MTL4CommitOptions new]; dispatch_group_enter(g); [o addFeedbackHandler:^(id<MTL4CommitFeedback> f) { from[w] = f.GPUStartTime; to[w] = f.GPUEndTime; dispatch_group_leave(g); }];
        if (w) { if (way == 2) place(counts[c]); else map(way ? other : q, counts[c]); } [q commit:&cb count:1 options:o]; [q signalEvent:done value:++n]; if (![done waitUntilSignaledValue:w ? n : 0 timeoutMS:4000]) { puts("not done"); return 1; } }
      if (dispatch_group_wait(g, dispatch_time(DISPATCH_TIME_NOW, 4 * NSEC_PER_SEC))) { puts("no feedback"); return 1; } gaps[k] = (to[1] - from[0]) * 1e3; }
    qsort_b(gaps, ROUNDS, sizeof *gaps, ^(const void *x, const void *y) { double u = *(double *)x, v = *(double *)y; return (u > v) - (u < v); }); printf("%9.3f", gaps[ROUNDS / 2]); } puts(""); } printf("placed: %.3f ms of CPU for the last 2048\n", cpu * 1e3); return 0; } }
