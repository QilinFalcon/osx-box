// texture-views.m: one texture written through one object and read through another view of it (another format, or one level
// of it), behind each sort of barrier: how many texels come back stale. Metal 4, bounded: 48 rounds a case, no loops in the kernels.
// clang -fobjc-arc -O2 -framework Metal -framework Foundation texture-views.m -o x
#import <Metal/Metal.h>
int main(void) { @autoreleasepool {
  id<MTLDevice> d = MTLCreateSystemDefaultDevice(); NSError *e = nil; id<MTL4CommandQueue> q = [d newMTL4CommandQueue]; enum { W = 1024 };
  id<MTLLibrary> l = [d newLibraryWithSource:@"#include <metal_stdlib>\nusing namespace metal;\n"
    "kernel void put(texture2d<uint, access::write> a [[texture(0)]], constant uint &v [[buffer(3)]], uint2 i [[thread_position_in_grid]]) { a.write(uint4(v + i.x + i.y * 4096), i); }\n"
    "kernel void look(texture2d<float, access::read> a [[texture(0)]], device atomic_uint *n [[buffer(1)]], constant uint &v [[buffer(3)]], uint2 i [[thread_position_in_grid]]) { if (as_type<uint>(a.read(i).x) != v + i.x + i.y * 4096) atomic_fetch_add_explicit(n, 1, memory_order_relaxed); }\n"
    "kernel void looku(texture2d<uint, access::read> a [[texture(0)]], device atomic_uint *n [[buffer(1)]], constant uint &v [[buffer(3)]], uint2 i [[thread_position_in_grid]]) { if (a.read(i).x != v + i.x + i.y * 4096) atomic_fetch_add_explicit(n, 1, memory_order_relaxed); }\n" options:nil error:&e]; if (!l) { NSLog(@"%@", e); return 1; }
  id<MTLComputePipelineState> put = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"put"] error:nil], look = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"look"] error:nil], looku = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"looku"] error:nil];
  MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatR32Uint width:W height:W mipmapped:YES]; td.usage = MTLTextureUsageShaderRead | MTLTextureUsageShaderWrite | MTLTextureUsagePixelFormatView; td.storageMode = MTLStorageModePrivate; td.hazardTrackingMode = MTLHazardTrackingModeUntracked;
  id<MTLTexture> t = [d newTextureWithDescriptor:td];
  id<MTLTexture> asFloat = [t newTextureViewWithPixelFormat:MTLPixelFormatR32Float];
  id<MTLTexture> levelOne = [t newTextureViewWithPixelFormat:MTLPixelFormatR32Uint textureType:MTLTextureType2D levels:NSMakeRange(1, 1) slices:NSMakeRange(0, 1)];
  id<MTLTexture> levelOneAsFloat = [t newTextureViewWithPixelFormat:MTLPixelFormatR32Float textureType:MTLTextureType2D levels:NSMakeRange(1, 1) slices:NSMakeRange(0, 1)];
  id<MTLBuffer> c = [d newBufferWithLength:1 << 16 options:MTLResourceStorageModeShared];
  id<MTLResidencySet> rs = [d newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:nil]; [rs addAllocation:t]; [rs addAllocation:c]; [rs commit]; [q addResidencySet:rs];
  MTL4ArgumentTableDescriptor *ad = [MTL4ArgumentTableDescriptor new]; ad.maxBufferBindCount = 4; ad.maxTextureBindCount = 1; id<MTL4ArgumentTable> at = [d newArgumentTableWithDescriptor:ad error:nil]; id<MTL4CommandAllocator> al = [d newCommandAllocator];
  const char *names[] = {"no barrier", "order only", "device", "device + alias"}; const char *pairs[] = {"same object", "whole, as another format", "written whole level 1, read its view", "written the view of level 1, read another view of it"};
  for (int pair = 0; pair < 4; pair++) for (int k = 0; k < 4; k++) { uint32_t *n = c.contents; n[0] = 0; [al reset]; id<MTL4CommandBuffer> cb = [d newCommandBuffer]; [cb beginCommandBufferWithAllocator:al]; id<MTL4ComputeCommandEncoder> en = [cb computeCommandEncoder]; [en setArgumentTable:at];
    void (^wait)(MTL4VisibilityOptions) = ^(MTL4VisibilityOptions v) { [en barrierAfterEncoderStages:MTLStageDispatch beforeEncoderStages:MTLStageDispatch visibilityOptions:v]; };
    id<MTLTexture> from = pair == 3 ? levelOne : pair == 2 ? levelOne : t, to = pair == 0 ? t : pair == 1 ? asFloat : pair == 2 ? levelOneAsFloat : levelOneAsFloat;
    id<MTLComputePipelineState> reader = pair == 0 ? looku : look; NSUInteger side = pair >= 2 ? W / 2 : W;
    for (int r = 0; r < 48; r++) { NSUInteger s = r % 3 == 0 ? 16 : r % 3 == 1 ? 128 : side; n[64 + r] = r * 7919 + k * 65537 + pair * 99991; [at setAddress:c.gpuAddress + (64 + r) * 4 atIndex:3];
      // The reader's view has the old texels in the caches first.
      [en setComputePipelineState:reader]; [at setTexture:to.gpuResourceID atIndex:0]; [at setAddress:c.gpuAddress + 4 atIndex:1]; [en dispatchThreads:MTLSizeMake(s, s, 1) threadsPerThreadgroup:MTLSizeMake(16, 16, 1)]; wait(MTL4VisibilityOptionDevice | MTL4VisibilityOptionResourceAlias);
      [en setComputePipelineState:put]; [at setTexture:from.gpuResourceID atIndex:0]; [en dispatchThreads:MTLSizeMake(s, s, 1) threadsPerThreadgroup:MTLSizeMake(16, 16, 1)];
      if (k) wait(k == 1 ? MTL4VisibilityOptionNone : k == 2 ? MTL4VisibilityOptionDevice : MTL4VisibilityOptionDevice | MTL4VisibilityOptionResourceAlias);
      [en setComputePipelineState:reader]; [at setTexture:to.gpuResourceID atIndex:0]; [at setAddress:c.gpuAddress atIndex:1]; [en dispatchThreads:MTLSizeMake(s, s, 1) threadsPerThreadgroup:MTLSizeMake(16, 16, 1)]; wait(MTL4VisibilityOptionDevice | MTL4VisibilityOptionResourceAlias); }
    [en endEncoding]; [cb endCommandBuffer]; dispatch_semaphore_t sem = dispatch_semaphore_create(0); __block bool bad = false; MTL4CommitOptions *o = [MTL4CommitOptions new]; [o addFeedbackHandler:^(id<MTL4CommitFeedback> f) { bad = f.error != nil; if (f.error) NSLog(@"%@", f.error); dispatch_semaphore_signal(sem); }];
    [q commit:&cb count:1 options:o]; if (dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, 4 * NSEC_PER_SEC)) || bad) { puts("GPU error or too long"); return 1; }
    printf("%-52s %-16s stale texels %u\n", pairs[pair], names[k], n[0]); }
} return 0; }
