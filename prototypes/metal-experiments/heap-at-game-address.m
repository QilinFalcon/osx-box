// Can a Metal heap BE the game's texture memory? 1: the heap's memory is mapped a second time over memory reserved before, whose address the
// heap had no say in, as with the game's. 2: textures are packed at 4 KiB steps as the game packs them (only the levels used have room, Metal's reserve for the full
// chain reaches over the neighbours), written by the CPU through the chosen address only. 3: read back by the GPU, all of them, twice, the second time
// after every other texture was rewritten through that address. 4: the same up to the heap's last byte. Bounded: 256 MiB, copies only.
#import <Metal/Metal.h>
#import <mach/mach.h>
#import <mach/mach_vm.h>
static uint32_t morton(uint32_t x, uint32_t y, uint32_t w, uint32_t h) { uint32_t r = 0, o = 0; for (uint32_t b = 1; b < w || b < h; b <<= 1) { if (b < w) r |= ((x & b) ? 1u : 0u) << o++; if (b < h) r |= ((y & b) ? 1u : 0u) << o++; } return r; }
typedef struct { uint32_t w, h, levels, bytes, tw, th; size_t at, used; uint64_t seed; MTLPixelFormat f; } Tex;
#define UP(a, b) (((a) + (b) - 1) / (b) * (b))
static size_t walk(Tex *t, uint8_t *to) { size_t at = 0; uint64_t mark = t->seed; for (uint32_t l = 0; l < t->levels; l++) { uint32_t bw = (MAX(1, t->w >> l) + 3) / 4, bh = (MAX(1, t->h >> l) + 3) / 4; BOOL big = bw >= t->tw && bh >= t->th; uint32_t tx = big ? t->tw : MIN(MIN(bw, bh), t->th), ty = big ? t->th : tx;
  if (to) for (uint32_t y = 0; y < bh; y++) for (uint32_t x = 0; x < bw; x++) { uint64_t v[2] = {mark * 0x9E3779B97F4A7C15ull, mark}; mark++; memcpy(to + at + (((size_t)(y / ty) * (bw / tx) + x / tx) * tx * ty + morton(x % tx, y % ty, tx, ty)) * t->bytes, v, t->bytes); }
  at += UP((size_t)bw * bh * t->bytes, 128); } return at; }
int main(void) { @autoreleasepool {
  id<MTLDevice> d = MTLCreateSystemDefaultDevice(); id<MTL4CommandQueue> q = [d newMTL4CommandQueue]; id<MTL4CommandAllocator> al = [d newCommandAllocator]; id<MTLSharedEvent> done = [d newSharedEvent]; uint64_t turn = 0; NSError *er = nil; const size_t SIZE = 256 << 20;
  MTLHeapDescriptor *hd = [MTLHeapDescriptor new]; hd.type = MTLHeapTypePlacement; hd.storageMode = MTLStorageModeShared; hd.size = SIZE; hd.hazardTrackingMode = MTLHazardTrackingModeUntracked; id<MTLHeap> heap = [d newHeapWithDescriptor:hd];
  id<MTLBuffer> all = [heap newBufferWithLength:SIZE options:MTLResourceStorageModeShared | MTLResourceHazardTrackingModeUntracked offset:0]; id<MTLBuffer> back = [d newBufferWithLength:SIZE + (64 << 20) options:MTLResourceStorageModeShared];
  mach_vm_address_t game = 0; kern_return_t k = mach_vm_allocate(mach_task_self(), &game, SIZE, VM_FLAGS_ANYWHERE); printf("reservation at %#llx: %s\n", game, mach_error_string(k)); if (k) return 1;
  vm_prot_t cur, max; k = mach_vm_remap(mach_task_self(), &game, SIZE, 0, VM_FLAGS_FIXED | VM_FLAGS_OVERWRITE, mach_task_self(), (mach_vm_address_t)all.contents, FALSE, &cur, &max, VM_INHERIT_NONE); printf("the heap's memory there: %s, allowed %d of %d\n", mach_error_string(k), cur, max); if (k) return 1;
  uint8_t *g = (uint8_t *)game; g[12345] = 77; printf("same memory: %s\n", ((uint8_t *)all.contents)[12345] == 77 ? "yes" : "NO");
  id<MTLResidencySet> set = [d newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:&er]; [set addAllocation:heap]; [set addAllocation:back]; [set commit]; [q addResidencySet:set];
  static Tex T[20000]; static size_t starts[20000][14]; NSMutableArray<id<MTLTexture>> *x = [NSMutableArray new]; int n = 0, refused = 0, over = 0; size_t at = 0; srand(7);
  struct { MTLPixelFormat f; uint32_t b, tw, th; } K[] = {{MTLPixelFormatBC1_RGBA, 8, 64, 32}, {MTLPixelFormatBC4_RUnorm, 8, 64, 32}, {MTLPixelFormatBC5_RGUnorm, 16, 32, 32}, {MTLPixelFormatBC7_RGBAUnorm, 16, 32, 32}};
  while (n < 20000) { @autoreleasepool { int c = rand() % 4; uint32_t a = 5 + rand() % 6, b = MIN(10, MAX(5, (int)a + rand() % 3 - 1)); Tex t = {1u << a, 1u << b, 0, K[c].b, K[c].tw, K[c].th, at, 0, (uint64_t)(n + 1) << 32, K[c].f}; uint32_t full = MAX(a, b) + 1; t.levels = 1 + rand() % full; t.used = walk(&t, NULL);
    if (at + t.used > SIZE) break; MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:t.f width:t.w height:t.h mipmapped:NO]; td.mipmapLevelCount = t.levels; td.storageMode = MTLStorageModeShared; td.usage = MTLTextureUsageShaderRead; td.hazardTrackingMode = MTLHazardTrackingModeUntracked;
    size_t reserve = [d heapTextureSizeAndAlignWithDescriptor:td].size; if (at + reserve > SIZE) { refused++; break; } id<MTLTexture> tex = [heap newTextureWithDescriptor:td offset:at]; if (!tex) { refused++; at += 4096; continue; }
    if (reserve > UP(t.used, 4096)) over++; T[n++] = t; [x addObject:tex]; at += UP(t.used, 4096); } }
  printf("%d textures packed over %.1f MiB, the reserve of %d reaches over a neighbour, %d refused\n", n, at / 1048576.0, over, refused);
  for (int i = 0; i < n; i++) walk(&T[i], g + T[i].at);
  for (int round = 0; round < 2; round++) {
    if (round) for (int i = 0; i < n; i += 2) { T[i].seed ^= 1ull << 31; walk(&T[i], g + T[i].at); }
    [al reset]; id<MTL4CommandBuffer> cb = [d newCommandBuffer]; [cb beginCommandBufferWithAllocator:al]; id<MTL4ComputeCommandEncoder> e = [cb computeCommandEncoder]; size_t to = 0;
    for (int i = 0; i < n; i++) for (uint32_t l = 0; l < T[i].levels; l++) { uint32_t w = MAX(1, T[i].w >> l), h = MAX(1, T[i].h >> l), bw = (w + 3) / 4, bh = (h + 3) / 4; starts[i][l] = to; [e copyFromTexture:x[i] sourceSlice:0 sourceLevel:l sourceOrigin:MTLOriginMake(0, 0, 0) sourceSize:MTLSizeMake(w, h, 1) toBuffer:back destinationOffset:to destinationBytesPerRow:bw * T[i].bytes destinationBytesPerImage:bw * bh * T[i].bytes]; to += UP((size_t)bw * bh * T[i].bytes, 16); }
    if (to > back.length) { printf("too much\n"); return 1; } [e endEncoding]; [cb endCommandBuffer]; [q commit:&cb count:1]; [q signalEvent:done value:++turn]; if (![done waitUntilSignaledValue:turn timeoutMS:5000]) { printf("GPU did not finish\n"); return 1; }
    int bad = 0; long blocks = 0; for (int i = 0; i < n; i++) { uint64_t mark = T[i].seed; BOOL ok = YES; for (uint32_t l = 0; l < T[i].levels; l++) { uint32_t c = ((MAX(1, T[i].w >> l) + 3) / 4) * ((MAX(1, T[i].h >> l) + 3) / 4); for (uint32_t j = 0; j < c; j++) { uint64_t v[2] = {mark * 0x9E3779B97F4A7C15ull, mark}; mark++; blocks++; if (memcmp((uint8_t *)back.contents + starts[i][l] + j * T[i].bytes, v, T[i].bytes)) ok = NO; } } bad += !ok; }
    printf("%s: %d of %d textures wrong, %ld blocks compared\n", round ? "every second one rewritten" : "first writing", bad, n, blocks); }
} }
