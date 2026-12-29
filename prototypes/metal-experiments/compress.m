// What each usage flag costs: 4096x4096 textures written by a compute step, then read by one. Bounded: 9 rounds, no loops on the GPU.
#import <Metal/Metal.h>
static NSString *src = @"#include <metal_stdlib>\nusing namespace metal;\n"
"template<typename T> void w(texture2d<T, access::write> t, uint2 p, constant uint &noisy) { float2 s = float2(p) / 4096; uint h = (p.x * 1973u + p.y * 9277u) * 26699u; h ^= h >> 13; h *= 1274126177u; h ^= h >> 16; float n = float(h & 0xffff) / 65535.0; float4 c = noisy ? float4(n, fract(n * 7.3), fract(n * 91.7), 1) : float4(s.x, s.y, s.x * s.y, 1); if (is_same_v<T, uint>) t.write(vec<T, 4>(noisy ? T(h) : T((p.x >> 6) + (p.y >> 6) * 64)), p); else t.write(vec<T, 4>(c), p); }\n"
"kernel void wf(texture2d<float, access::write> t [[texture(0)]], constant uint &n [[buffer(0)]], uint2 p [[thread_position_in_grid]]) { w(t, p, n); }\n"
"kernel void wu(texture2d<uint, access::write> t [[texture(0)]], constant uint &n [[buffer(0)]], uint2 p [[thread_position_in_grid]]) { w(t, p, n); }\n"
"kernel void rf(texture2d<float> t [[texture(0)]], device float4 *o [[buffer(0)]], uint2 p [[thread_position_in_grid]]) { float4 c = t.read(p); if (all(c == float4(-7))) o[0] = c; }\n"
"kernel void ru(texture2d<uint> t [[texture(0)]], device float4 *o [[buffer(0)]], uint2 p [[thread_position_in_grid]]) { uint4 c = t.read(p); if (c.x == 0xfffffff1u) o[0] = float4(c); }\n";
static int cmp(const void *a, const void *b) { double x = *(double *)a - *(double *)b; return x < 0 ? -1 : x > 0; }
int main() { @autoreleasepool {
  id<MTLDevice> d = MTLCreateSystemDefaultDevice(); id<MTLCommandQueue> q = [d newCommandQueue]; NSError *e = nil;
  id<MTLLibrary> l = [d newLibraryWithSource:src options:nil error:&e]; if (!l) { NSLog(@"%@", e); return 1; }
  id<MTLComputePipelineState> pw[2], pr[2]; NSArray *n = @[@"wf", @"wu", @"rf", @"ru"];
  for (int i = 0; i < 2; i++) { pw[i] = [d newComputePipelineStateWithFunction:[l newFunctionWithName:n[i]] error:&e]; pr[i] = [d newComputePipelineStateWithFunction:[l newFunctionWithName:n[i + 2]] error:&e]; if (!pw[i] || !pr[i]) { NSLog(@"%@", e); return 1; } }
  id<MTLBuffer> out = [d newBufferWithLength:64 options:0];
  struct { const char *name; MTLPixelFormat f; int u; } fs[] = {{"R32Uint", MTLPixelFormatR32Uint, 1}, {"RGBA8", MTLPixelFormatRGBA8Unorm, 0}, {"RG11B10F", MTLPixelFormatRG11B10Float, 0}, {"RGBA16F", MTLPixelFormatRGBA16Float, 0}};
  const MTLTextureUsage R = 1, W = 2, T = 4, V = 16, A = 32;
  struct { const char *name; MTLTextureUsage u; BOOL plain; } us[] = {{"read+write", R | W, NO}, {"+format view", R | W | V, NO}, {"+target+view", R | W | V | T, NO}, {"+view+atomic", R | W | V | A, NO}, {"compression off", R | W, YES}};
  for (int f = 0; f < 4; f++) for (int noisy = 0; noisy < 2; noisy++) {
    id<MTLTexture> t[5] = {}; double w[5][9], r[5][9]; unsigned long size[5];
    for (int u = 0; u < 5; u++) { if (u == 3 && !fs[f].u) continue; MTLTextureDescriptor *x = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:fs[f].f width:4096 height:4096 mipmapped:NO]; x.storageMode = MTLStorageModePrivate; x.usage = us[u].u; if (us[u].plain) x.allowGPUOptimizedContents = NO; size[u] = [d heapTextureSizeAndAlignWithDescriptor:x].size; t[u] = [d newTextureWithDescriptor:x]; }
    for (int k = 0; k < 10; k++) for (int u = 0; u < 5; u++) { if (!t[u]) continue; for (int s = 0; s < 2; s++) { id<MTLCommandBuffer> b = [q commandBuffer]; id<MTLComputeCommandEncoder> c = [b computeCommandEncoder]; uint32_t y = noisy; [c setComputePipelineState:(s ? pr : pw)[fs[f].u]]; [c setTexture:t[u] atIndex:0]; if (s) [c setBuffer:out offset:0 atIndex:0]; else [c setBytes:&y length:4 atIndex:0]; [c dispatchThreads:MTLSizeMake(4096, 4096, 1) threadsPerThreadgroup:MTLSizeMake(8, 8, 1)]; [c endEncoding]; [b commit]; [b waitUntilCompleted]; if (b.error) { NSLog(@"STOP %@", b.error); return 1; } if (k) (s ? r : w)[u][k - 1] = (b.GPUEndTime - b.GPUStartTime) * 1e3; } }
    for (int u = 0; u < 5; u++) if (t[u]) { qsort(w[u], 9, 8, cmp); qsort(r[u], 9, 8, cmp); printf("%-9s %-7s %-16s write %.2f ms  read %.2f ms  %.1f MB\n", fs[f].name, noisy ? "noise" : "smooth", us[u].name, w[u][4], r[u][4], size[u] / 1048576.0); }
  } } }
