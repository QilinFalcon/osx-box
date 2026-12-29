// emptycost.m: what an indirect dispatch with zero groups costs on this GPU. Bounded: at most 4,000 dispatches a command buffer, 20 buffers a case, shader writes one word.
// clang -fobjc-arc -framework Metal -framework Foundation emptycost.m -o /tmp/x
#import <Metal/Metal.h>
int main(void) { @autoreleasepool {
  id<MTLDevice> d = MTLCreateSystemDefaultDevice(); id<MTLCommandQueue> q = [d newCommandQueue]; NSError *e = nil;
  NSString *src = @"#include <metal_stdlib>\nusing namespace metal;\nkernel void a(device uint *o [[buffer(0)]], uint i [[thread_position_in_grid]]) { o[i & 63] = i; }\nkernel void b(device uint *o [[buffer(0)]], uint i [[thread_position_in_grid]]) { o[i & 63] = i + 1; }";
  id<MTLLibrary> l = [d newLibraryWithSource:src options:nil error:&e]; if (!l) { NSLog(@"%@", e); return 1; }
  id<MTLComputePipelineState> p[2] = { [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"a"] error:&e], [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"b"] error:&e] };
  id<MTLBuffer> out = [d newBufferWithLength:4096 options:MTLResourceStorageModeShared], args = [d newBufferWithLength:64 options:MTLResourceStorageModeShared];
  uint32_t *w = args.contents; w[0] = 0; w[1] = w[2] = 1; w[4] = w[5] = w[6] = 1;
  struct { const char *n; int count, off, sw, enc; } C[] = { {"nothing", 0, 0, 0, 0}, {"empty, same program", 4000, 0, 0, 0}, {"empty, program changes", 4000, 0, 1, 0}, {"one group, same program", 4000, 16, 0, 0}, {"one group, program changes", 4000, 16, 1, 0}, {"empty, own encoder each", 1000, 0, 1, 1} };
  for (int c = 0; c < 6; c++) { double best = 1e9, sum = 0;
    for (int r = 0; r < 20; r++) { id<MTLCommandBuffer> cb = [q commandBuffer]; id<MTLComputeCommandEncoder> en = nil;
      for (int i = 0; i < C[c].count || (i == 0 && !C[c].count); i++) {
        if (!en) { en = [cb computeCommandEncoderWithDispatchType:MTLDispatchTypeConcurrent]; [en setBuffer:out offset:0 atIndex:0]; [en setComputePipelineState:p[0]]; }
        if (C[c].sw) [en setComputePipelineState:p[i & 1]];
        if (C[c].count) [en dispatchThreadgroupsWithIndirectBuffer:args indirectBufferOffset:C[c].off threadsPerThreadgroup:MTLSizeMake(64, 1, 1)];
        if (C[c].enc) { [en endEncoding]; en = nil; } }
      [en endEncoding]; [cb commit]; [cb waitUntilCompleted]; if (cb.error) { NSLog(@"%@", cb.error); return 1; }
      double t = (cb.GPUEndTime - cb.GPUStartTime) * 1e6; sum += t; if (t < best) best = t; }
    printf("%-28s %5d  best %8.1f us  mean %8.1f us  per dispatch %.3f us\n", C[c].n, C[c].count, best, sum / 20, C[c].count ? best / C[c].count : 0); }
} return 0; }
