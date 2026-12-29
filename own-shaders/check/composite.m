// composite <translated library> <own library> [cases]: PS_Composite drawn over made-up views by the translator's
// program and by ours, for many settings of its switches. Says where the pictures differ, and what each costs.
#import <Metal/Metal.h>
#import <simd/simd.h>
enum { SLOTS = 1024, TABLE_A = 100, TABLE_B = 300, SIDE = 256 };
static uint64_t seed = 88172645463325252ull;
static float chance(void) { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; return (seed >> 40) / 16777216.0f; }
static id<MTLDevice> device;
static NSMutableArray *held, *kept;
static char *heap;
static void *entry(int table, int place) { return heap + 24 * (table + place / 32); }
static id<MTLBuffer> bytes(int table, int place, int length) {
  id<MTLBuffer> made = [device newBufferWithLength:length options:MTLResourceStorageModeShared]; float *numbers = made.contents;
  for (int i = 0; i < length / 4; i++) numbers[i] = chance();
  *(uint64_t *)entry(table, place) = made.gpuAddress; *(uint32_t *)(entry(table, place) + 16) = length; [held addObject:made]; return made; }
static id<MTLTexture> texture(int table, int place, MTLTextureType type, int width, int height, int depth) {
  MTLTextureDescriptor *wanted = [MTLTextureDescriptor new]; wanted.textureType = type; wanted.pixelFormat = MTLPixelFormatRGBA32Float; wanted.width = width; wanted.height = height;
  wanted.depth = type == MTLTextureType3D ? depth : 1; wanted.arrayLength = type == MTLTextureType2DArray ? depth : 1; wanted.storageMode = MTLStorageModeShared; wanted.usage = MTLTextureUsageShaderRead;
  id<MTLTexture> made = [device newTextureWithDescriptor:wanted]; float *numbers = malloc(16 * width * height);
  for (int layer = 0; layer < depth; layer++) { for (int i = 0; i < 4 * width * height; i++) numbers[i] = chance();
    [made replaceRegion:MTLRegionMake3D(0, 0, type == MTLTextureType3D ? layer : 0, width, height, 1) mipmapLevel:0 slice:type == MTLTextureType2DArray ? layer : 0 withBytes:numbers bytesPerRow:16 * width bytesPerImage:16 * width * height]; }
  free(numbers); *(MTLResourceID *)(entry(table, place) + 8) = made.gpuResourceID; [held addObject:made]; return made; }
static void row(int table, int place) {
  id<MTLBuffer> under = [device newBufferWithLength:16 * 16 options:MTLResourceStorageModeShared]; float *numbers = under.contents; for (int i = 0; i < 64; i++) numbers[i] = chance();
  MTLTextureDescriptor *wanted = [MTLTextureDescriptor textureBufferDescriptorWithPixelFormat:MTLPixelFormatRGBA32Float width:16 resourceOptions:MTLResourceStorageModeShared usage:MTLTextureUsageShaderRead];
  id<MTLTexture> made = [under newTextureWithDescriptor:wanted offset:0 bytesPerRow:16 * 16]; *(MTLResourceID *)(entry(table, place) + 8) = made.gpuResourceID; [held addObject:made]; [held addObject:under]; }
static id<MTLRenderPipelineState> pipeline(id<MTLFunction> corners, const char *path, NSString *name) {
  NSError *why = nil; id<MTLLibrary> library = [device newLibraryWithURL:[NSURL fileURLWithPath:@(path)] error:&why]; MTLRenderPipelineDescriptor *wanted = [MTLRenderPipelineDescriptor new];
  wanted.vertexFunction = corners; wanted.fragmentFunction = [library newFunctionWithName:name]; wanted.colorAttachments[0].pixelFormat = MTLPixelFormatRGBA32Float;
  id<MTLRenderPipelineState> made = [device newRenderPipelineStateWithDescriptor:wanted error:&why]; if (!made) { puts(why.description.UTF8String); exit(1); } return made; }
static double drawn(id<MTLCommandQueue> queue, id<MTLRenderPipelineState> with, id<MTLTexture> onto, id<MTLBuffer> draw, id<MTLBuffer> views) {
  id<MTLCommandBuffer> list = [queue commandBuffer]; MTLRenderPassDescriptor *pass = [MTLRenderPassDescriptor new]; pass.colorAttachments[0].texture = onto;
  pass.colorAttachments[0].loadAction = MTLLoadActionDontCare; pass.colorAttachments[0].storeAction = MTLStoreActionStore;
  id<MTLRenderCommandEncoder> pen = [list renderCommandEncoderWithDescriptor:pass]; [pen setRenderPipelineState:with];
  [pen setFragmentBuffer:views offset:0 atIndex:0]; [pen setFragmentBuffer:draw offset:0 atIndex:2];
  for (id used in held) [pen useResource:used usage:MTLResourceUsageRead stages:MTLRenderStageFragment];
  [pen drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3]; [pen endEncoding]; [list commit]; [list waitUntilCompleted];
  if (list.error) { puts(list.error.description.UTF8String); exit(1); } return (list.GPUEndTime - list.GPUStartTime) * 1000; }
static int by_size(const void *a, const void *b) { return *(const double *)a > *(const double *)b ? 1 : -1; }
int main(int count, char **said) { @autoreleasepool {
  if (count < 3) { puts("composite <translated library> <own library> [cases]"); return 2; }
  device = MTLCreateSystemDefaultDevice(); held = [NSMutableArray new]; kept = [NSMutableArray new]; NSError *why = nil; int cases = count > 3 ? atoi(said[3]) : 64;
  NSString *source = @"#include <metal_stdlib>\nusing namespace metal; struct Corner { float4 position [[position]]; float4 a [[user(texcoord0)]]; float b [[user(texcoord1)]]; };"
    "vertex Corner corners(uint n [[vertex_id]]) { float2 p = float2((n << 1) & 2, n & 2); Corner c; c.position = float4(p * 2 - 1, 0, 1); c.a = float4(p.x, 1 - p.y, 1.3, 0); c.b = 0.4; return c; }";
  id<MTLFunction> corners = [[device newLibraryWithSource:source options:nil error:&why] newFunctionWithName:@"corners"]; if (!corners) { puts(why.description.UTF8String); return 1; }
  id<MTLRenderPipelineState> translated = pipeline(corners, said[1], @"main"), own = pipeline(corners, said[2], @"program");
  id<MTLBuffer> views = [device newBufferWithLength:24 * SLOTS options:MTLResourceStorageModeShared], draw = [device newBufferWithLength:64 options:MTLResourceStorageModeShared];
  id<MTLBuffer> kinds = [device newBufferWithLength:4 * SLOTS options:MTLResourceStorageModeShared], samplers = [device newBufferWithLength:72 options:MTLResourceStorageModeShared];
  heap = views.contents; [held addObjectsFromArray:@[kinds, samplers]];
  uint32_t *words = draw.contents; words[8] = 32 * TABLE_A; words[9] = 32 * TABLE_B; *(uint64_t *)(words + 12) = kinds.gpuAddress; *(uint64_t *)(words + 14) = samplers.gpuAddress;
  for (int i = 0; i < 3; i++) { MTLSamplerDescriptor *wanted = [MTLSamplerDescriptor new]; wanted.supportArgumentBuffers = YES;
    wanted.minFilter = wanted.magFilter = i ? MTLSamplerMinMagFilterLinear : MTLSamplerMinMagFilterNearest; wanted.sAddressMode = wanted.tAddressMode = wanted.rAddressMode = MTLSamplerAddressModeClampToEdge;
    id<MTLSamplerState> made = [device newSamplerStateWithDescriptor:wanted]; [kept addObject:made]; *(MTLResourceID *)((char *)samplers.contents + 24 * i) = made.gpuResourceID; }
  id<MTLBuffer> cb = bytes(TABLE_B, 0x540, 0x600), screen = bytes(TABLE_B, 0x500, 64), more = bytes(TABLE_B, 0x060, 64); bytes(TABLE_B, 0x520, 128); bytes(TABLE_A, 0x080, 16);
  id<MTLBuffer> frame = bytes(TABLE_A, 0x0c0, 0x600); ((uint32_t *)frame.contents)[0x5f0 / 4] = 7;
  for (NSNumber *place in @[@0x4c0, @0x480, @0x3a0, @0x4e0, @0x400, @0x460, @0x100, @0x420]) texture(TABLE_B, place.intValue, MTLTextureType2D, 64, 64, 1);
  texture(TABLE_B, 0x080, MTLTextureType2D, 8, 1, 1); for (NSNumber *place in @[@0x2c0, @0x1c0, @0x0a0]) texture(TABLE_B, place.intValue, MTLTextureType2D, 64, 1, 1);
  for (NSNumber *place in @[@0x4a0, @0x240, @0x300, @0x0c0, @0x3e0]) texture(TABLE_B, place.intValue, MTLTextureType3D, 16, 16, 16);
  texture(TABLE_A, 0x2a0, MTLTextureType2DArray, 64, 64, 32); row(TABLE_B, 0x000); row(TABLE_B, 0x020);
  MTLTextureDescriptor *wanted = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA32Float width:SIDE height:SIDE mipmapped:NO];
  wanted.storageMode = MTLStorageModeShared; wanted.usage = MTLTextureUsageRenderTarget; id<MTLTexture> one = [device newTextureWithDescriptor:wanted], other = [device newTextureWithDescriptor:wanted];
  id<MTLCommandQueue> queue = [device newCommandQueue]; float *a = malloc(16 * SIDE * SIDE), *b = malloc(16 * SIDE * SIDE); int unlike = 0;
  // The switches of the program: a word that is zero or not, in the constants at B +0x540 unless said.
  const int switches[] = {0x514, 0x500, 0x26c, 0x050, 0x3c0, 0x524, 0x22c, 0x48c, 0x410, 0x40c}; float *numbers = cb.contents;
  for (int n = 0; n < cases; n++) {
    for (int i = 0; i < 0x600 / 4; i++) numbers[i] = chance();
    uint32_t on = n < 2 ? (n ? 0x3ff : 0) : (uint32_t)(chance() * 65536);
    for (int i = 0; i < 10; i++) if (!(on >> i & 1)) numbers[switches[i] / 4] = 0;
    numbers[0x528 / 4] = 16; numbers[0x240 / 4 + 2] = on >> 10 & 1 ? 1.5f : 0.5f;
    ((uint32_t *)screen.contents)[3] = on >> 11 & 1; ((int32_t *)more.contents)[0] = on >> 12 & 1; ((uint32_t *)kinds.contents)[TABLE_B] = ((uint32_t *)kinds.contents)[TABLE_B + 1] = 0;
    drawn(queue, translated, one, draw, views); drawn(queue, own, other, draw, views);
    MTLRegion all = MTLRegionMake2D(0, 0, SIDE, SIDE); [one getBytes:a bytesPerRow:16 * SIDE fromRegion:all mipmapLevel:0]; [other getBytes:b bytesPerRow:16 * SIDE fromRegion:all mipmapLevel:0];
    int far = 0, not_numbers = 0; float worst = 0;
    for (int i = 0; i < 4 * SIDE * SIDE; i++) { if (isnan(a[i]) || isnan(b[i]) || isinf(a[i]) || isinf(b[i])) { not_numbers += !(isnan(a[i]) == isnan(b[i]) && (isnan(a[i]) || a[i] == b[i])); continue; }
      float apart = fabsf(a[i] - b[i]) / fmaxf(1, fmaxf(fabsf(a[i]), fabsf(b[i]))); if (apart > worst) worst = apart; far += apart > 1e-3f; }
    if (getenv("SEEN")) { double sum = 0; int finite = 0, ends = 0; for (int i = 0; i < 4 * SIDE * SIDE; i++) if (isfinite(a[i])) { sum += a[i]; finite++; ends += a[i] == 0 || a[i] == 1; }
      printf("case %d, switches %04x: %d of %d are numbers, %d of them 0 or 1, mean %.4f\n", n, on & 0x1fff, finite, 4 * SIDE * SIDE, ends, sum / fmax(finite, 1)); }
    if (far || not_numbers) { unlike++; printf("case %d, switches %04x: %d numbers apart (worst by %.4g), %d unlike where one is no number\n", n, on & 0x1fff, far, worst, not_numbers); } }
  printf("%d of %d cases unlike\n", unlike, cases);
  // What a full picture costs, all switches as the tables' path has them.
  for (int i = 0; i < 0x600 / 4; i++) numbers[i] = chance(); numbers[0x500 / 4] = 0; numbers[0x524 / 4] = 0; numbers[0x528 / 4] = 16; numbers[0x48c / 4] = 0; ((int32_t *)more.contents)[0] = 1;
  for (int size = 0; size < 2; size++) { MTLTextureDescriptor *large = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA32Float width:size ? 3840 : 1664 height:size ? 2160 : 936 mipmapped:NO];
    large.storageMode = MTLStorageModePrivate; large.usage = MTLTextureUsageRenderTarget; id<MTLTexture> onto = [device newTextureWithDescriptor:large]; double times[2][41];
    for (int turn = 0; turn < 41; turn++) { times[0][turn] = drawn(queue, translated, onto, draw, views); times[1][turn] = drawn(queue, own, onto, draw, views); }
    qsort(times[0], 41, sizeof(double), by_size); qsort(times[1], 41, sizeof(double), by_size);
    printf("%d x %d: translated %.3f ms, own %.3f ms (middle of 41)\n", (int)onto.width, (int)onto.height, times[0][20], times[1][20]); }
  return unlike != 0; } }
