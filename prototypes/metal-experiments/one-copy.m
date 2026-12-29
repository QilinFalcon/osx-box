// one-copy.m: can the game's own pages BE the texture? One shared placement heap stands for the game's memory; its pages are shown a
// second time at another address (mach_vm_remap), as the game maps them. For each texture: its bytes in Apple's order (taken from a
// normally filled texture's pages, as a converted pack would hold them) are written by the CPU through that second address, into 16 KiB
// pages scattered over the heap, the tail first, then one level after the other, each mapped to a sparse texture when it comes. After
// every step all levels there are copied out by the GPU and held against the picture. No copy into the texture is ever made.
// Bounded: 256 MiB, copies only, every wait 3 s, 50 s in all. xcrun clang -O1 -fobjc-arc -framework Metal -framework Foundation
#import <Metal/Metal.h>
#import <mach/mach.h>
#import <mach/mach_vm.h>
enum { PAGE = 16384, PAGES = 8192, REF = 4096 };
static id<MTLDevice> d; static id<MTL4CommandQueue> q; static id<MTLSharedEvent> ev; static uint64_t turn; static id<MTL4CommandAllocator> al;
static id<MTLHeap> heap, refHeap; static id<MTLBuffer> all, refAll, pic, out; static uint8_t *game; static bool used[PAGES]; static id<MTLResidencySet> rs;
static void run(void (^f)(id<MTL4ComputeCommandEncoder>)) { [al reset]; id<MTL4CommandBuffer> cb = [d newCommandBuffer]; [cb beginCommandBufferWithAllocator:al]; id<MTL4ComputeCommandEncoder> e = [cb computeCommandEncoder];
  [e barrierAfterQueueStages:MTLStageResourceState | MTLStageBlit beforeStages:MTLStageBlit visibilityOptions:MTL4VisibilityOptionDevice]; f(e); [e endEncoding]; [cb endCommandBuffer]; __block NSError *bad = nil;
  MTL4CommitOptions *o = [MTL4CommitOptions new]; [o addFeedbackHandler:^(id<MTL4CommitFeedback> x) { bad = x.error; }]; [q commit:&cb count:1 options:o]; [q signalEvent:ev value:++turn];
  if (![ev waitUntilSignaledValue:turn timeoutMS:3000]) { printf("TIMEOUT\n"); exit(1); } usleep(2000); if (bad) { printf("GPU ERROR %s\n", bad.description.UTF8String); exit(1); } }
static size_t rows(uint32_t w, uint32_t h, uint32_t l, uint32_t b, uint32_t *bw) { *bw = (MAX(1, w >> l) + 3) / 4; return (size_t)*bw * ((MAX(1, h >> l) + 3) / 4) * b; }
static int test(const char *name, MTLPixelFormat f, uint32_t b, uint32_t w, uint32_t h, bool spoil) {
  uint32_t n = 32 - __builtin_clz(MAX(w, h)); MTLTextureDescriptor *t = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:f width:w height:h mipmapped:YES]; t.mipmapLevelCount = n; t.storageMode = MTLStorageModePrivate; t.usage = MTLTextureUsageShaderRead; t.placementSparsePageSize = MTLSparsePageSize16;
  id<MTLTexture> ref = [d newTextureWithDescriptor:t], one = [d newTextureWithDescriptor:t]; if (!ref || !one) { printf("%s %ux%u: not made\n", name, w, h); return 1; } [rs addAllocation:ref]; [rs addAllocation:one]; [rs commit];
  MTLSize ts = [d sparseTileSizeWithTextureType:MTLTextureType2D pixelFormat:f sampleCount:1 sparsePageSize:MTLSparsePageSize16]; uint32_t tail = (uint32_t)one.firstMipmapInTail, steps = MIN(tail, n - 1) + 1;
  static uint32_t across[16], down[16]; static size_t first[16], at[16]; size_t sum = 0, pages = 0;
  for (uint32_t l = 0; l < n; l++) { uint32_t bw; at[l] = sum; sum += rows(w, h, l, b, &bw); }
  for (uint32_t l = 0; l < steps; l++) { bool isTail = l == tail; across[l] = isTail ? (uint32_t)(one.tailSizeInBytes / PAGE) : (uint32_t)((MAX(1, w >> l) + ts.width - 1) / ts.width); down[l] = isTail ? 1 : (uint32_t)((MAX(1, h >> l) + ts.height - 1) / ts.height); first[l] = pages; pages += across[l] * down[l]; }
  if (pages > REF) return 1; for (uint32_t l = 0; l < steps; l++) { MTL4UpdateSparseTextureMappingOperation o = {.mode = MTLSparseTextureMappingModeMap, .textureRegion = MTLRegionMake2D(0, 0, across[l], down[l]), .textureLevel = l, .heapOffset = first[l]}; [q updateTextureMappings:ref heap:refHeap operations:&o count:1]; }
  memset(refAll.contents, 0, pages * PAGE);
  run(^(id<MTL4ComputeCommandEncoder> e) { for (uint32_t l = 0; l < n; l++) { uint32_t bw; size_t s = rows(w, h, l, b, &bw); [e copyFromBuffer:pic sourceOffset:at[l] sourceBytesPerRow:bw * b sourceBytesPerImage:s sourceSize:MTLSizeMake(MAX(1, w >> l), MAX(1, h >> l), 1) toTexture:ref destinationSlice:0 destinationLevel:l destinationOrigin:MTLOriginMake(0, 0, 0)]; } });
  size_t wrong = 0; int looks = 0;
  for (int l = (int)steps - 1; l >= 0; l--) { uint32_t count = across[l] * down[l]; MTL4UpdateSparseTextureMappingOperation *o = calloc(count, sizeof *o);
    for (uint32_t p = 0; p < count; p++) { uint32_t to; do to = arc4random_uniform(PAGES); while (used[to]); used[to] = true; memcpy(game + (size_t)to * PAGE, (uint8_t *)refAll.contents + (first[l] + p) * PAGE, PAGE); if (spoil && l == 0 && p == 0) memset(game + (size_t)to * PAGE, 0, 64);
      o[p] = (MTL4UpdateSparseTextureMappingOperation){.mode = MTLSparseTextureMappingModeMap, .textureRegion = MTLRegionMake2D(p % across[l], p / across[l], 1, 1), .textureLevel = l, .heapOffset = to}; }
    [q updateTextureMappings:one heap:heap operations:o count:count]; free(o); memset(out.contents, 0xEE, sum);
    run(^(id<MTL4ComputeCommandEncoder> e) { for (uint32_t v = l; v < n; v++) { uint32_t bw; size_t s = rows(w, h, v, b, &bw); [e copyFromTexture:one sourceSlice:0 sourceLevel:v sourceOrigin:MTLOriginMake(0, 0, 0) sourceSize:MTLSizeMake(MAX(1, w >> v), MAX(1, h >> v), 1) toBuffer:out destinationOffset:at[v] destinationBytesPerRow:bw * b destinationBytesPerImage:s]; } });
    looks++; for (size_t i = at[l]; i < sum; i += b) wrong += memcmp((uint8_t *)out.contents + i, (uint8_t *)pic.contents + i, b) != 0; }
  printf("%-4s %4u x %-4u %2u levels, tail from %u, came in %d steps on %4zu scattered pages: %zu wrong blocks%s\n", name, w, h, n, tail, looks, pages, wrong, spoil ? "  (64 bytes spoiled on purpose)" : ""); [rs removeAllocation:ref]; [rs removeAllocation:one]; [rs commit]; return spoil ? wrong == 0 : wrong != 0; }
int main(void) { @autoreleasepool { alarm(50); d = MTLCreateSystemDefaultDevice(); q = [d newMTL4CommandQueue]; ev = [d newSharedEvent]; al = [d newCommandAllocator]; NSError *er = nil;
  MTLHeapDescriptor *hd = [MTLHeapDescriptor new]; hd.type = MTLHeapTypePlacement; hd.storageMode = MTLStorageModeShared; hd.maxCompatiblePlacementSparsePageSize = MTLSparsePageSize16; hd.size = (size_t)PAGES * PAGE; heap = [d newHeapWithDescriptor:hd]; hd.size = (size_t)REF * PAGE; refHeap = [d newHeapWithDescriptor:hd];
  all = [heap newBufferWithLength:heap.size options:MTLResourceStorageModeShared offset:0]; refAll = [refHeap newBufferWithLength:refHeap.size options:MTLResourceStorageModeShared offset:0]; pic = [d newBufferWithLength:32 << 20 options:MTLResourceStorageModeShared]; out = [d newBufferWithLength:32 << 20 options:MTLResourceStorageModeShared];
  if (!heap || !refHeap || !all || !refAll || !pic || !out) { printf("not made\n"); return 1; } arc4random_buf(pic.contents, pic.length);
  mach_vm_address_t a = 0; vm_prot_t c, m; if (mach_vm_allocate(mach_task_self(), &a, heap.size, VM_FLAGS_ANYWHERE) || mach_vm_remap(mach_task_self(), &a, heap.size, 0, VM_FLAGS_FIXED | VM_FLAGS_OVERWRITE, mach_task_self(), (mach_vm_address_t)all.contents, FALSE, &c, &m, VM_INHERIT_NONE)) { printf("no second address\n"); return 1; } game = (uint8_t *)a;
  rs = [d newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:&er]; for (id<MTLAllocation> x in @[heap, refHeap, pic, out]) [rs addAllocation:x]; [rs commit]; [q addResidencySet:rs]; int bad = 0;
  struct { const char *n; MTLPixelFormat f; uint32_t b; } K[] = {{"BC1", MTLPixelFormatBC1_RGBA, 8}, {"BC4", MTLPixelFormatBC4_RUnorm, 8}, {"BC5", MTLPixelFormatBC5_RGUnorm, 16}, {"BC7", MTLPixelFormatBC7_RGBAUnorm, 16}}; uint32_t S[][2] = {{256, 256}, {512, 512}, {1024, 1024}, {2048, 2048}, {512, 1024}, {2048, 1024}, {2048, 256}, {768, 1024}, {576, 656}};
  for (int k = 0; k < 4; k++) for (int s = 0; s < 9; s++) @autoreleasepool { bad += test(K[k].n, K[k].f, K[k].b, S[s][0], S[s][1], false); memset(used, 0, sizeof used); } bad += test("BC7", MTLPixelFormatBC7_RGBAUnorm, 16, 1024, 1024, true); printf("%d of 37 not as expected\n", bad); } return 0; }
