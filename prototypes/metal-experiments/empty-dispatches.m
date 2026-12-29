// What a dispatch by a record of no threadgroups costs on the GPU, among 64 programs in turn, in one encoder.
// clang -O2 -fobjc-arc -framework Metal -framework Foundation empty-dispatches.m -o /tmp/x && /tmp/x
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
enum { PROGRAMS = 64, ROUNDS = 25 };
int main(void) { @autoreleasepool {
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    id<MTL4CommandQueue> queue = [device newMTL4CommandQueue];
    id<MTL4CommandAllocator> allocator = [device newCommandAllocator];
    NSError *error = nil;
    NSMutableString *source = [@"#include <metal_stdlib>\nusing namespace metal;\n" mutableCopy];
    for (int p = 0; p < PROGRAMS; p++)
        [source appendFormat:@"kernel void k%d(device float4 *out [[buffer(0)]], constant float4 *in [[buffer(1)]], uint i [[thread_position_in_grid]]) { float4 x = in[i & 63] + %d; threadgroup float4 *none = nullptr; (void)none; for (int n = 0; n < 24; n++) x = sin(x * %d.5 + x.yzwx) + sqrt(abs(x.zwxy)) * in[(i + n) & 63]; out[i & 4095] = x; }\n", p, p, p + 1];
    id<MTLLibrary> library = [device newLibraryWithSource:source options:nil error:&error];
    if (!library) { NSLog(@"%@", error); return 1; }
    id<MTLComputePipelineState> programs[PROGRAMS];
    for (int p = 0; p < PROGRAMS; p++) programs[p] = [device newComputePipelineStateWithFunction:[library newFunctionWithName:[NSString stringWithFormat:@"k%d", p]] error:&error];
    id<MTLBuffer> memory = [device newBufferWithLength:1 << 20 options:MTLResourceStorageModeShared];
    uint32_t *records = (uint32_t *)((char *)memory.contents + (1 << 19));
    records[0] = 0; records[1] = records[2] = 1;       // nothing
    records[4] = records[5] = records[6] = 1;          // one threadgroup
    MTLResidencySetDescriptor *set = [MTLResidencySetDescriptor new];
    id<MTLResidencySet> resident = [device newResidencySetWithDescriptor:set error:&error];
    [resident addAllocation:memory]; [resident commit]; [queue addResidencySet:resident];
    MTL4ArgumentTableDescriptor *described = [MTL4ArgumentTableDescriptor new]; described.maxBufferBindCount = 4;
    id<MTL4ArgumentTable> table = [device newArgumentTableWithDescriptor:described error:&error];
    [table setAddress:memory.gpuAddress atIndex:0];
    int counts[] = {0, 100, 300, 600, 1200};
    const char *ways[] = {"record of nothing, program changes", "record of nothing, same program", "one threadgroup by a record", "nothing, the arguments change too"};
    for (int way = 0; way < 4; way++) for (int c = 0; c < 5; c++) {
        double times[ROUNDS];
        for (int round = 0; round < ROUNDS; round++) {
            [allocator reset];
            id<MTL4CommandBuffer> commands = [device newCommandBuffer];
            [commands beginCommandBufferWithAllocator:allocator];
            id<MTL4ComputeCommandEncoder> encoder = [commands computeCommandEncoder];
            [encoder setArgumentTable:table];
            [table setAddress:memory.gpuAddress + (1 << 18) atIndex:1];
            [encoder setComputePipelineState:programs[0]];
            [encoder dispatchThreadgroups:MTLSizeMake(2000, 1, 1) threadsPerThreadgroup:MTLSizeMake(64, 1, 1)];
            for (int n = 0; n < counts[c]; n++) {
                if (way != 1) [encoder setComputePipelineState:programs[n % PROGRAMS]];
                if (way == 3) [table setAddress:memory.gpuAddress + (1 << 18) + 256 * (n % 256) atIndex:1];
                [encoder dispatchThreadgroupsWithIndirectBuffer:memory.gpuAddress + (1 << 19) + (way == 2 ? 16 : 0) threadsPerThreadgroup:MTLSizeMake(64, 1, 1)];
            }
            [encoder endEncoding]; [commands endCommandBuffer];
            dispatch_semaphore_t done = dispatch_semaphore_create(0);
            __block double took = 0;
            MTL4CommitOptions *options = [MTL4CommitOptions new];
            [options addFeedbackHandler:^(id<MTL4CommitFeedback> feedback) { took = (feedback.GPUEndTime - feedback.GPUStartTime) * 1e3; if (feedback.error) NSLog(@"%@", feedback.error); dispatch_semaphore_signal(done); }];
            [queue commit:&commands count:1 options:options];
            if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC))) { puts("GIVEN UP: 3 s"); return 1; }
            times[round] = took;
        }
        qsort_b(times, ROUNDS, sizeof(double), ^int(const void *a, const void *b) { double d = *(double *)a - *(double *)b; return d < 0 ? -1 : d > 0; });
        printf("%-36s %5d: %.3f ms\n", ways[way], counts[c], times[ROUNDS / 2]);
    }
} return 0; }
