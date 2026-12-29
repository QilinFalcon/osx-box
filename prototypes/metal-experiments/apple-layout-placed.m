// Can the CPU write an ORDINARY placed texture (not sparse) at a 4 KiB step of a shared heap, in Apple's order, and does the GPU then read it right?
// The CPU puts each block where the rule of apple-layout-sweep.m says; a copy by the GPU reads the texture back; every block is compared.
#import <Metal/Metal.h>
static uint32_t power(uint32_t v) { uint32_t p = 1; while (p < v) p <<= 1; return p; }
static uint32_t morton(uint32_t x, uint32_t y, uint32_t w, uint32_t h) { uint32_t r = 0, o = 0; for (uint32_t b = 1; b < w || b < h; b <<= 1) { if (b < w) r |= ((x & b) ? 1u : 0u) << o++; if (b < h) r |= ((y & b) ? 1u : 0u) << o++; } return r; }
int main(void) { @autoreleasepool {
  id<MTLDevice> d = MTLCreateSystemDefaultDevice(); id<MTL4CommandQueue> q = [d newMTL4CommandQueue]; id<MTL4CommandAllocator> al = [d newCommandAllocator]; id<MTLSharedEvent> done = [d newSharedEvent]; uint64_t turn = 0; NSError *er = nil;
  MTLHeapDescriptor *hd = [MTLHeapDescriptor new]; hd.type = MTLHeapTypePlacement; hd.storageMode = MTLStorageModeShared; hd.size = 32 << 20; hd.hazardTrackingMode = MTLHazardTrackingModeUntracked;
  id<MTLHeap> heap = [d newHeapWithDescriptor:hd]; id<MTLBuffer> all = [heap newBufferWithLength:hd.size options:MTLResourceStorageModeShared | MTLResourceHazardTrackingModeUntracked offset:0];
  id<MTLBuffer> back = [d newBufferWithLength:32 << 20 options:MTLResourceStorageModeShared];
  id<MTLResidencySet> set = [d newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:&er]; [set addAllocation:heap]; [set addAllocation:back]; [set commit]; [q addResidencySet:set];
  struct { const char *n; MTLPixelFormat f; uint32_t bytes, tw, th; } K[] = {{"BC1", MTLPixelFormatBC1_RGBA, 8, 64, 32}, {"BC4", MTLPixelFormatBC4_RUnorm, 8, 64, 32}, {"BC5", MTLPixelFormatBC5_RGUnorm, 16, 32, 32}, {"BC7", MTLPixelFormatBC7_RGBAUnorm, 16, 32, 32}};
  uint32_t S[][2] = {{32,32},{64,64},{128,128},{256,256},{512,512},{1024,1024},{2048,2048},{128,64},{64,128},{256,128},{512,256},{256,512},{1024,512},{512,1024},{1024,256},{256,1024},{2048,1024},{512,64}};
  uint32_t offsets[] = {4096, 3 * 4096, 5 * 4096 + 128};
  for (int k = 0; k < 4; k++) { int good = 0, tests = 0; printf("%s ", K[k].n);
    for (int s = 0; s < 18; s++) for (int o = 0; o < 3; o++) { @autoreleasepool {
      uint32_t w = S[s][0], h = S[s][1]; MTLTextureDescriptor *t = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:K[k].f width:w height:h mipmapped:YES]; t.storageMode = MTLStorageModeShared; t.usage = MTLTextureUsageShaderRead; t.hazardTrackingMode = MTLHazardTrackingModeUntracked;
      MTLSizeAndAlign need = [d heapTextureSizeAndAlignWithDescriptor:t]; id<MTLTexture> tex = [heap newTextureWithDescriptor:t offset:offsets[o]]; if (!tex) { printf("[%ux%u refused] ", w, h); tests++; continue; }
      uint8_t *mem = (uint8_t *)all.contents + offsets[o]; memset(mem, 0xEE, need.size); size_t at = 0, bat = 0; uint64_t mark = 1; size_t starts[16];
      [al reset]; id<MTL4CommandBuffer> cb = [d newCommandBuffer]; [cb beginCommandBufferWithAllocator:al]; id<MTL4ComputeCommandEncoder> e = [cb computeCommandEncoder];
      for (uint32_t l = 0; l < t.mipmapLevelCount; l++) { uint32_t bw = (MAX(1, w >> l) + 3) / 4, bh = (MAX(1, h >> l) + 3) / 4, side = MIN(bw, bh); BOOL big = bw >= K[k].tw && bh >= K[k].th; uint32_t tx = big ? K[k].tw : MIN(side, K[k].th), ty = big ? K[k].th : tx;
        for (uint32_t y = 0; y < bh; y++) for (uint32_t x = 0; x < bw; x++) { uint64_t v[2] = {mark * 0x9E3779B97F4A7C15ull, mark}; mark++; size_t i = ((size_t)(y / ty) * (bw / tx) + x / tx) * tx * ty + morton(x % tx, y % ty, tx, ty); memcpy(mem + at + i * K[k].bytes, v, K[k].bytes); }
        at += ((size_t)bw * bh * K[k].bytes + 127) / 128 * 128; starts[l] = bat;
        [e copyFromTexture:tex sourceSlice:0 sourceLevel:l sourceOrigin:MTLOriginMake(0, 0, 0) sourceSize:MTLSizeMake(MAX(1, w >> l), MAX(1, h >> l), 1) toBuffer:back destinationOffset:bat destinationBytesPerRow:bw * K[k].bytes destinationBytesPerImage:bw * bh * K[k].bytes]; bat += ((size_t)bw * bh * K[k].bytes + 255) / 256 * 256; }
      [e endEncoding]; [cb endCommandBuffer]; [q commit:&cb count:1]; [q signalEvent:done value:++turn]; if (![done waitUntilSignaledValue:turn timeoutMS:3000]) { printf("GPU did not finish\n"); return 1; }
      mark = 1; long wrong = 0; int first = -1; for (uint32_t l = 0; l < t.mipmapLevelCount; l++) { uint32_t n = ((MAX(1, w >> l) + 3) / 4) * ((MAX(1, h >> l) + 3) / 4); for (uint32_t i = 0; i < n; i++) { uint64_t v[2] = {mark * 0x9E3779B97F4A7C15ull, mark}; mark++; if (memcmp((uint8_t *)back.contents + starts[l] + i * K[k].bytes, v, K[k].bytes)) { wrong++; if (first < 0) first = l; } } }
      tests++; if (!wrong && at <= need.size) good++; else if (!o) printf("[%ux%u: %ld wrong from L%d, rule %zu metal %lu] ", w, h, wrong, first, at, (unsigned long)need.size); } }
    printf("%d of %d right\n", good, tests); } } }
