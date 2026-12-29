// apple-layout.m: in which order the GPU keeps the blocks of a BC texture whose pages lie in a shared heap: every block is
// written with its own number by the normal copy, then the heap's bytes are read by the CPU and compared with Morton order.
// xcrun clang -O1 -fobjc-arc -framework Metal -framework Foundation
#import <Metal/Metal.h>
static id<MTLDevice> d; static id<MTL4CommandQueue> q; static id<MTLSharedEvent> ev; static uint64_t n;
static uint32_t morton(uint32_t x, uint32_t y, int bx, int by) { uint32_t r = 0, at = 0; for (int b = 0; b < bx || b < by; b++) { if (b < bx) r |= (x >> b & 1) << at++; if (b < by) r |= (y >> b & 1) << at++; } return r; }
static void test(const char *name, MTLPixelFormat f, uint32_t bytes, uint32_t w, uint32_t h, MTLSparsePageSize page, uint32_t pageBytes) { NSError *e = nil;
  MTLHeapDescriptor *hd = [MTLHeapDescriptor new]; hd.type = MTLHeapTypePlacement; hd.storageMode = MTLStorageModeShared; hd.size = 8 << 20; hd.maxCompatiblePlacementSparsePageSize = page; id<MTLHeap> heap = [d newHeapWithDescriptor:hd];
  MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:f width:w height:h mipmapped:NO]; td.storageMode = MTLStorageModePrivate; td.usage = MTLTextureUsageShaderRead; td.placementSparsePageSize = page; id<MTLTexture> t = [d newTextureWithDescriptor:td];
  id<MTLBuffer> seen = [heap newBufferWithLength:hd.size options:MTLResourceStorageModeShared offset:0]; if (!heap || !t || !seen) { printf("%s: not made (heap %d texture %d buffer %d)\n", name, !!heap, !!t, !!seen); return; }
  memset(seen.contents, 0xff, seen.length); uint32_t bw = w / 4, bh = h / 4; id<MTLBuffer> from = [d newBufferWithLength:(size_t)bw * bh * bytes options:MTLResourceStorageModeShared]; uint32_t *p = from.contents;
  for (uint32_t i = 0; i < bw * bh; i++) for (uint32_t k = 0; k < bytes / 4; k++) p[i * bytes / 4 + k] = k ? 0xabc00000 + k : i;
  MTLSize s = [d sparseTileSizeWithTextureType:MTLTextureType2D pixelFormat:f sampleCount:1 sparsePageSize:page]; uint32_t across = (w + s.width - 1) / s.width, down = (h + s.height - 1) / s.height;
  MTL4UpdateSparseTextureMappingOperation o = {.mode = MTLSparseTextureMappingModeMap, .textureRegion = MTLRegionMake2D(0, 0, across, down), .heapOffset = 0}; [q updateTextureMappings:t heap:heap operations:&o count:1];
  id<MTLResidencySet> r = [d newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:&e]; [r addAllocation:heap]; [r addAllocation:from]; [r commit]; [q addResidencySet:r];
  id<MTL4CommandAllocator> al = [d newCommandAllocator]; id<MTL4CommandBuffer> cb = [d newCommandBuffer]; [cb beginCommandBufferWithAllocator:al]; id<MTL4ComputeCommandEncoder> en = [cb computeCommandEncoder];
  [en barrierAfterQueueStages:MTLStageResourceState beforeStages:MTLStageBlit visibilityOptions:MTL4VisibilityOptionDevice];
  [en copyFromBuffer:from sourceOffset:0 sourceBytesPerRow:bw * bytes sourceBytesPerImage:bw * bh * bytes sourceSize:MTLSizeMake(w, h, 1) toTexture:t destinationSlice:0 destinationLevel:0 destinationOrigin:MTLOriginMake(0, 0, 0)]; [en endEncoding]; [cb endCommandBuffer];
  __block NSError *bad = nil; MTL4CommitOptions *co = [MTL4CommitOptions new]; [co addFeedbackHandler:^(id<MTL4CommitFeedback> fb) { bad = fb.error; }]; [q commit:&cb count:1 options:co]; [q signalEvent:ev value:++n]; if (![ev waitUntilSignaledValue:n timeoutMS:4000]) { printf("%s: not done\n", name); exit(1); }
  uint32_t per = pageBytes / bytes, tw = (uint32_t)s.width / 4, th = (uint32_t)s.height / 4; int bx = __builtin_ctz(tw), by = __builtin_ctz(th); const uint32_t *m = seen.contents; uint32_t found = 0, right = 0;
  // Each page of the heap is a tile, in raster order; inside, Morton over the whole tile, x first.
  for (uint32_t y = 0; y < bh; y++) for (uint32_t x = 0; x < bw; x++) { uint32_t at = (y / th * across + x / tw) * per + morton(x % tw, y % th, bx, by); right += m[at * bytes / 4] == y * bw + x; }
  for (uint32_t i = 0; i < across * down * per; i++) found += m[i * bytes / 4] < bw * bh;
  printf("%s %ux%u, pages of %u KiB = %ux%u blocks: found in the heap %u of %u, where Morton says %u %s; first slots (x,y):", name, w, h, pageBytes >> 10, tw, th, found, bw * bh, right, right == bw * bh ? "ALL RIGHT" : "");
  for (int i = 0; i < 10; i++) { uint32_t v = m[i * bytes / 4]; if (v < bw * bh) printf(" %u,%u", v % bw, v / bw); else printf(" ?"); } printf("%s\n", bad ? " GPU ERROR" : ""); [q removeResidencySet:r]; }
int main(void) { @autoreleasepool { d = MTLCreateSystemDefaultDevice(); q = [d newMTL4CommandQueue]; ev = [d newSharedEvent]; printf("%s\n", d.name.UTF8String);
  test("BC7", MTLPixelFormatBC7_RGBAUnorm, 16, 1024, 1024, MTLSparsePageSize64, 65536); test("BC7", MTLPixelFormatBC7_RGBAUnorm, 16, 1024, 512, MTLSparsePageSize16, 16384);
  test("BC1", MTLPixelFormatBC1_RGBA, 8, 1024, 1024, MTLSparsePageSize64, 65536); test("BC1", MTLPixelFormatBC1_RGBA, 8, 2048, 1024, MTLSparsePageSize16, 16384); } return 0; }
