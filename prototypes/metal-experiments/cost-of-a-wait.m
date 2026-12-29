// cost-of-a-wait.m: what a barrier between two dispatches costs, by what it asks. Metal 4, bounded: 300 dispatches a commit, 12 commits a case, no loops without end.
// clang -fobjc-arc -O2 -framework Metal -framework Foundation cost-of-a-wait.m -o /tmp/x
#import <Metal/Metal.h>
int main(void) { @autoreleasepool {
  id<MTLDevice> d = MTLCreateSystemDefaultDevice(); NSError *e = nil; id<MTL4CommandQueue> q = [d newMTL4CommandQueue]; enum { N = 300 };
  id<MTLLibrary> l = [d newLibraryWithSource:@"#include <metal_stdlib>\nusing namespace metal;\nkernel void work(texture2d<float, access::read> a [[texture(0)]], texture2d<float, access::write> b [[texture(1)]], device float4 *m [[buffer(0)]], uint2 at [[thread_position_in_grid]]) { float4 v = a.read(at) + m[at.x + at.y * 256]; for (uint i = 0; i < 24; i++) v = fract(v * 1.37f + 0.11f); m[at.x + at.y * 256] = v; b.write(v, at); }" options:nil error:&e]; if (!l) { NSLog(@"%@", e); return 1; }
  id<MTLComputePipelineState> p = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"work"] error:nil];
  MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA16Float width:1344 height:840 mipmapped:NO]; td.usage = MTLTextureUsageShaderRead | MTLTextureUsageShaderWrite; td.storageMode = MTLStorageModePrivate;
  id<MTLTexture> t[8]; for (int i = 0; i < 8; i++) t[i] = [d newTextureWithDescriptor:td]; id<MTLBuffer> m = [d newBufferWithLength:64 << 20 options:MTLResourceStorageModePrivate];
  id<MTLResidencySet> rs = [d newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:nil]; for (int i = 0; i < 8; i++) [rs addAllocation:t[i]]; [rs addAllocation:m]; [rs commit]; [q addResidencySet:rs];
  MTL4ArgumentTableDescriptor *ad = [MTL4ArgumentTableDescriptor new]; ad.maxBufferBindCount = 1; ad.maxTextureBindCount = 2; id<MTL4ArgumentTable> at = [d newArgumentTableWithDescriptor:ad error:nil]; id<MTL4CommandAllocator> al = [d newCommandAllocator];
  const char *names[] = {"no barrier", "barrier, no visibility", "device", "device + alias"}; const int groups[] = {1, 64, 512};
  for (int g = 0; g < 3; g++) for (int c = 0; c < 4; c++) { __block double best = 1e9;
    for (int r = 0; r < 12; r++) @autoreleasepool { [al reset]; id<MTL4CommandBuffer> cb = [d newCommandBuffer]; [cb beginCommandBufferWithAllocator:al]; id<MTL4ComputeCommandEncoder> en = [cb computeCommandEncoder]; [en setArgumentTable:at]; [en setComputePipelineState:p];
      for (int i = 0; i < N; i++) { if (i && c) [en barrierAfterEncoderStages:MTLStageDispatch beforeEncoderStages:MTLStageDispatch visibilityOptions:c == 1 ? MTL4VisibilityOptionNone : c == 2 ? MTL4VisibilityOptionDevice : MTL4VisibilityOptionDevice | MTL4VisibilityOptionResourceAlias];
        [at setAddress:m.gpuAddress + (uint64_t)(i % 4) * (16 << 20) atIndex:0]; [at setTexture:t[i % 8].gpuResourceID atIndex:0]; [at setTexture:t[(i + 1) % 8].gpuResourceID atIndex:1];
        int w = groups[g] >= 64 ? 16 : 1; [en dispatchThreadgroups:MTLSizeMake(w, groups[g] / w, 1) threadsPerThreadgroup:MTLSizeMake(8, 8, 1)]; }
      [en endEncoding]; [cb endCommandBuffer]; dispatch_semaphore_t s = dispatch_semaphore_create(0); __block bool bad = false; MTL4CommitOptions *o = [MTL4CommitOptions new];
      [o addFeedbackHandler:^(id<MTL4CommitFeedback> f) { bad = f.error != nil; double us = (f.GPUEndTime - f.GPUStartTime) * 1e6; if (us < best) best = us; dispatch_semaphore_signal(s); }];
      [q commit:&cb count:1 options:o]; if (dispatch_semaphore_wait(s, dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC)) || bad) { puts("GPU error or too long"); return 1; } }
    printf("%4d threadgroups, %-24s %8.1f us, %6.2f us a dispatch\n", groups[g], names[c], best, best / N); }
} return 0; }
