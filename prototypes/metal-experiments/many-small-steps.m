// many-small-steps.m: what the bounds of indirect counts cost, one dispatch each or all in one. Metal 4, bounded: at most 1,000 dispatches a commit, 30 commits a case, no loops in the kernels.
// clang -fobjc-arc -framework Metal -framework Foundation many-small-steps.m -o /tmp/x
#import <Metal/Metal.h>
static const int N = 1000;
int main(void) { @autoreleasepool {
  id<MTLDevice> d = MTLCreateSystemDefaultDevice(); NSError *e = nil; id<MTL4CommandQueue> q = [d newMTL4CommandQueue];
  NSString *src = @"#include <metal_stdlib>\nusing namespace metal;\n"
  "kernel void one(const device uint *r [[buffer(0)]], constant uint *p [[buffer(1)]], device uint *o [[buffer(2)]], device atomic_uint &c [[buffer(3)]]) { uint3 n = uint3(r[0], r[1], r[2]); bool in = n.x * n.y * n.z <= p[0]; if (!in) atomic_fetch_add_explicit(&c, 1, memory_order_relaxed); for (uint i = 0; i < 3; i++) o[i] = in ? n[i] : 0; }\n"
  "struct Step { const device uint *r; device uint *o; uint most; uint form; };\n"
  "kernel void all(constant Step *steps [[buffer(0)]], device atomic_uint &c [[buffer(3)]], uint at [[thread_position_in_grid]]) { constant Step &s = steps[at]; uint3 n = uint3(s.r[0], s.r[1], s.r[2]); bool in = n.x * n.y * n.z <= s.most; if (!in) atomic_fetch_add_explicit(&c, 1, memory_order_relaxed); for (uint i = 0; i < 3; i++) s.o[i] = in ? n[i] : 0; }\n"
  "kernel void work(device uint *o [[buffer(2)]], uint i [[thread_position_in_grid]]) { o[i & 63] = i; }\n"
  "kernel void work2(device uint *o [[buffer(2)]], uint i [[thread_position_in_grid]]) { o[i & 63] = i + 1; }\n";
  id<MTLLibrary> l = [d newLibraryWithSource:src options:nil error:&e]; if (!l) { NSLog(@"%@", e); return 1; }
  id<MTLComputePipelineState> (^pipe)(NSString *) = ^(NSString *n) { return [d newComputePipelineStateWithFunction:[l newFunctionWithName:n] error:nil]; };
  id<MTLComputePipelineState> one = pipe(@"one"), all = pipe(@"all"), work = pipe(@"work"), work2 = pipe(@"work2");
  id<MTLBuffer> m = [d newBufferWithLength:4 << 20 options:MTLResourceStorageModeShared]; char *b = m.contents; uint64_t g = m.gpuAddress;
  const uint64_t REC = 0, OUT = 1 << 20, STEPS = 2 << 20, COUNT = 3 << 20, PAR = (3 << 20) + 256, SINK = (3 << 20) + 1024;
  for (int i = 0; i < N; i++) { uint32_t *r = (uint32_t *)(b + REC + i * 64); r[0] = i % 4 ? 0 : 1; r[1] = r[2] = 1; struct { uint64_t r, o; uint32_t most, form; } *s = (void *)(b + STEPS); s[i].r = g + REC + i * 64; s[i].o = g + OUT + i * 64; s[i].most = 1 << 20; }
  *(uint32_t *)(b + PAR) = 1 << 20;
  id<MTLResidencySet> rs = [d newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:nil]; [rs addAllocation:m]; [rs commit]; [q addResidencySet:rs];
  MTL4ArgumentTableDescriptor *td = [MTL4ArgumentTableDescriptor new]; td.maxBufferBindCount = 4; id<MTL4ArgumentTable> t = [d newArgumentTableWithDescriptor:td error:nil];
  id<MTL4CommandAllocator> al = [d newCommandAllocator];
  const char *names[] = {"nothing", "one dispatch each", "all in one dispatch", "indirect, 3 of 4 empty, programs change", "indirect, 3 of 4 empty, same program", "only the full quarter, programs change", "each + indirect", "all in one + indirect"};
  for (int c = 0; c < 8; c++) { __block double sum = 0, best = 1e9; double cpu = 0;
    for (int r = 0; r < 30; r++) { @autoreleasepool { [al reset]; id<MTL4CommandBuffer> cb = [d newCommandBuffer]; [cb beginCommandBufferWithAllocator:al]; id<MTL4ComputeCommandEncoder> en = [cb computeCommandEncoder]; [en setArgumentTable:t];
      uint64_t t0 = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
      [t setAddress:g + COUNT atIndex:3];
      if (c == 1 || c == 6) { [t setAddress:g + PAR atIndex:1]; for (int i = 0; i < N; i++) { [en setComputePipelineState:one]; [t setAddress:g + REC + i * 64 atIndex:0]; [t setAddress:g + OUT + i * 64 atIndex:2]; [en dispatchThreadgroups:MTLSizeMake(1, 1, 1) threadsPerThreadgroup:MTLSizeMake(1, 1, 1)]; } }
      if (c == 2 || c == 7) { [en setComputePipelineState:all]; [t setAddress:g + STEPS atIndex:0]; [en dispatchThreads:MTLSizeMake(N, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)]; }
      if (c >= 6) [en barrierAfterEncoderStages:MTLStageDispatch beforeEncoderStages:MTLStageDispatch visibilityOptions:MTL4VisibilityOptionDevice];
      if (c >= 3) { [t setAddress:g + SINK atIndex:2]; for (int i = 0; i < N; i++) { if (c == 5 && i % 4) continue; [en setComputePipelineState:c == 4 || i & 1 ? work : work2]; [t setAddress:g + REC + i * 64 atIndex:0]; [en dispatchThreadgroupsWithIndirectBuffer:g + REC + i * 64 threadsPerThreadgroup:MTLSizeMake(64, 1, 1)]; } }
      cpu += clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - t0;
      [en endEncoding]; [cb endCommandBuffer]; dispatch_semaphore_t s = dispatch_semaphore_create(0); __block bool bad = false; MTL4CommitOptions *o = [MTL4CommitOptions new];
      [o addFeedbackHandler:^(id<MTL4CommitFeedback> f) { if (f.error) { NSLog(@"%@", f.error); bad = true; } double us = (f.GPUEndTime - f.GPUStartTime) * 1e6; sum += us; if (us < best) best = us; dispatch_semaphore_signal(s); }];
      [q commit:&cb count:1 options:o]; dispatch_semaphore_wait(s, DISPATCH_TIME_FOREVER); if (bad) return 1; } }
    printf("%-42s GPU best %8.1f us, mean %8.1f us; encoding %7.1f us\n", names[c], best, sum / 30, cpu / 30e3); }
  printf("copies right: %s\n", ((uint32_t *)(b + OUT))[0] == 1 && ((uint32_t *)(b + OUT + 64))[0] == 0 ? "yes" : "no");
} return 0; }
