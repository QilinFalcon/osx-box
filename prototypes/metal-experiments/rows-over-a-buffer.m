// rows-over-a-buffer.m: is a texture the GPU writes slower when it lies in rows over a shared buffer (as the layer lays the
// textures the game asks for in rows on the game's own pages) than as a private texture in the GPU's own layout? Same sizes,
// format and work for both, in turns:
//   passes      24 render passes after one another, each loads and stores one of two textures and reads the other (the water's kind)
//   dispatches  24 dispatches after one another, each writes one of the two and reads the other
//   read        one dispatch of 1344 x 756 threads that samples the texture 8 times each, near or spread
// Bounded: 3 sizes x 4 kinds of work x 2 ways x 9 rounds of a few ms, every wait 3 s, the whole 60 s, stops at the first error.
// xcrun clang -fobjc-arc -O2 -framework Metal -framework Foundation rows-over-a-buffer.m -o /tmp/rows
#import <Metal/Metal.h>
#import <mach/mach.h>
enum { STEPS = 24, ROUNDS = 9, WAYS = 2, WORKS = 4, OUT_W = 1344, OUT_H = 756 };
static id<MTLDevice> d;
static id<MTL4CommandQueue> q;
static int byValue(const void *a, const void *b) { double x = *(double *)a - *(double *)b; return x < 0 ? -1 : x > 0; }

// A texture of `side` texels a side: private, or in rows of a buffer over pages the processor has, as the game's memory is.
static id<MTLTexture> texture(int side, bool inRows, id<MTLResidencySet> r, NSMutableArray *kept) {
    MTLTextureDescriptor *t = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatR32Float width:side height:side mipmapped:NO];
    t.usage = MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead | MTLTextureUsageShaderWrite;
    t.hazardTrackingMode = MTLHazardTrackingModeUntracked;
    if (!inRows) {
        t.storageMode = MTLStorageModePrivate;
        id<MTLTexture> x = [d newTextureWithDescriptor:t];
        [r addAllocation:x];
        return x;
    }
    NSUInteger row = side * 4, length = (row * side + vm_page_size - 1) & ~(vm_page_size - 1);
    vm_address_t pages = 0;
    if (vm_allocate(mach_task_self(), &pages, length, VM_FLAGS_ANYWHERE) != KERN_SUCCESS) return nil;
    id<MTLBuffer> b = [d newBufferWithBytesNoCopy:(void *)pages length:length options:MTLResourceStorageModeShared | MTLResourceHazardTrackingModeUntracked deallocator:nil];
    t.storageMode = MTLStorageModeShared;
    id<MTLTexture> x = [b newTextureWithDescriptor:t offset:0 bytesPerRow:row];
    [r addAllocation:b];
    [kept addObject:b];
    return x;
}

int main(void) { @autoreleasepool {
    alarm(60);
    d = MTLCreateSystemDefaultDevice(); q = [d newMTL4CommandQueue]; NSError *e = nil;
    id<MTLLibrary> l = [d newLibraryWithSource:@"#include <metal_stdlib>\nusing namespace metal;\n"
        "struct V { float4 p [[position]]; float2 uv; };\n"
        "vertex V v(uint i [[vertex_id]]) { float2 c = float2((i << 1) & 2, i & 2); V x; x.p = float4(c * 2 - 1, 0, 1); x.uv = c; return x; }\n"
        "fragment float4 p(V x [[stage_in]], texture2d<float> t [[texture(0)]]) { constexpr sampler s(filter::linear, address::repeat); float c = 0;"
        " for (int n = 0; n < 4; n++) c += t.sample(s, x.uv + float2(n, 3 - n) / 256).x; return float4(fract(c * 0.25 + 0.01)); }\n"
        "kernel void w(texture2d<float, access::read> a [[texture(0)]], texture2d<float, access::write> b [[texture(1)]], uint2 i [[thread_position_in_grid]]) {"
        " uint2 n = uint2(a.get_width(), a.get_height()); b.write(fract(0.5 * (a.read(i).x + a.read((i + 1) % n).x) + 0.01), i); }\n"
        "kernel void r(texture2d<float> a [[texture(0)]], constant uint &spread [[buffer(0)]], device float *o [[buffer(1)]], uint2 i [[thread_position_in_grid]]) {"
        " constexpr sampler s(filter::linear, address::repeat); float c = 0; for (uint n = 0; n < 8; n++) {"
        " float2 at = spread ? float2((i * uint2(7919, 6101) + n * 977) % 4096) / 4096 : (float2(i) + n) / float2(1344, 756); c += a.sample(s, at, level(0)).x; }"
        " o[(i.y * 1344 + i.x) & 0xffff] = c; }\n" options:nil error:&e];
    if (!l) { NSLog(@"%@", e); return 1; }
    id<MTL4Compiler> compiler = [d newCompilerWithDescriptor:[MTL4CompilerDescriptor new] error:&e];
    MTL4LibraryFunctionDescriptor *(^named)(NSString *) = ^(NSString *name) { MTL4LibraryFunctionDescriptor *f = [MTL4LibraryFunctionDescriptor new]; f.library = l; f.name = name; return f; };
    MTL4RenderPipelineDescriptor *pd = [MTL4RenderPipelineDescriptor new];
    pd.vertexFunctionDescriptor = named(@"v"); pd.fragmentFunctionDescriptor = named(@"p"); pd.colorAttachments[0].pixelFormat = MTLPixelFormatR32Float;
    id<MTLRenderPipelineState> draws = [compiler newRenderPipelineStateWithDescriptor:pd compilerTaskOptions:nil error:&e];
    id<MTLComputePipelineState> writes = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"w"] error:&e];
    id<MTLComputePipelineState> reads = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"r"] error:&e];
    if (!draws || !writes || !reads) { NSLog(@"%@", e); return 1; }

    id<MTLResidencySet> r = [d newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:&e];
    id<MTLBuffer> out = [d newBufferWithLength:4 << 16 options:MTLResourceStorageModePrivate], spread = [d newBufferWithLength:512 options:MTLResourceStorageModeShared];
    ((uint32_t *)spread.contents)[64] = 1;
    [r addAllocation:out]; [r addAllocation:spread];
    NSMutableArray *kept = [NSMutableArray new];
    const int sides[] = {64, 256, 512}; enum { SIDES = 3 };
    static id<MTLTexture> pair[SIDES][WAYS][2];
    for (int s = 0; s < SIDES; s++) for (int way = 0; way < WAYS; way++) for (int i = 0; i < 2; i++)
        if (!(pair[s][way][i] = texture(sides[s], way, r, kept))) { puts("no texture"); return 1; }
    [r commit]; [q addResidencySet:r];

    MTL4ArgumentTableDescriptor *ad = [MTL4ArgumentTableDescriptor new]; ad.maxBufferBindCount = 2; ad.maxTextureBindCount = 2;
    id<MTL4CommandAllocator> allocator = [d newCommandAllocator];
    NSMutableArray<id<MTL4ArgumentTable>> *tables = [NSMutableArray new];
    for (int i = 0; i < STEPS; i++) [tables addObject:[d newArgumentTableWithDescriptor:ad error:&e]];
    const char *works[WORKS] = {"24 passes", "24 dispatches", "read, near", "read, spread"}, *ways[WAYS] = {"private", "in rows of a buffer"};
    static double ms[SIDES][WORKS][WAYS][ROUNDS + 1];
    // Round 0 is not counted: it fills the textures and warms the pipelines.
    for (int k = 0; k <= ROUNDS; k++) for (int s = 0; s < SIDES; s++) for (int work = 0; work < WORKS; work++) for (int turn = 0; turn < WAYS; turn++) {
        int way = (turn + k) & 1; id<MTLTexture> __strong *t = pair[s][way];
        [allocator reset];
        id<MTL4CommandBuffer> cb = [d newCommandBuffer]; [cb beginCommandBufferWithAllocator:allocator];
        if (work == 0) for (int i = 0; i < STEPS; i++) {
            MTL4RenderPassDescriptor *pass = [MTL4RenderPassDescriptor new];
            pass.colorAttachments[0].texture = t[i & 1]; pass.colorAttachments[0].loadAction = MTLLoadActionLoad; pass.colorAttachments[0].storeAction = MTLStoreActionStore;
            id<MTL4RenderCommandEncoder> en = [cb renderCommandEncoderWithDescriptor:pass];
            [en barrierAfterQueueStages:MTLStageAll beforeStages:MTLStageVertex | MTLStageFragment visibilityOptions:MTL4VisibilityOptionDevice];
            [tables[i] setTexture:t[~i & 1].gpuResourceID atIndex:0];
            [en setRenderPipelineState:draws]; [en setArgumentTable:tables[i] atStages:MTLRenderStageFragment];
            [en drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
            [en endEncoding];
        } else if (work == 1) for (int i = 0; i < STEPS; i++) {
            id<MTL4ComputeCommandEncoder> en = [cb computeCommandEncoder];
            [en barrierAfterQueueStages:MTLStageAll beforeStages:MTLStageDispatch visibilityOptions:MTL4VisibilityOptionDevice];
            [tables[i] setTexture:t[~i & 1].gpuResourceID atIndex:0]; [tables[i] setTexture:t[i & 1].gpuResourceID atIndex:1];
            [en setComputePipelineState:writes]; [en setArgumentTable:tables[i]];
            [en dispatchThreads:MTLSizeMake(sides[s], sides[s], 1) threadsPerThreadgroup:MTLSizeMake(8, 8, 1)];
            [en endEncoding];
        } else {
            id<MTL4ComputeCommandEncoder> en = [cb computeCommandEncoder];
            [en barrierAfterQueueStages:MTLStageAll beforeStages:MTLStageDispatch visibilityOptions:MTL4VisibilityOptionDevice];
            [tables[0] setTexture:t[0].gpuResourceID atIndex:0]; [tables[0] setAddress:spread.gpuAddress + 256 * (work == 3) atIndex:0]; [tables[0] setAddress:out.gpuAddress atIndex:1];
            [en setComputePipelineState:reads]; [en setArgumentTable:tables[0]];
            [en dispatchThreads:MTLSizeMake(OUT_W, OUT_H, 1) threadsPerThreadgroup:MTLSizeMake(8, 8, 1)];
            [en endEncoding];
        }
        [cb endCommandBuffer];
        dispatch_semaphore_t done = dispatch_semaphore_create(0); __block double took = 0; __block NSError *bad = nil;
        MTL4CommitOptions *o = [MTL4CommitOptions new];
        [o addFeedbackHandler:^(id<MTL4CommitFeedback> f) { took = (f.GPUEndTime - f.GPUStartTime) * 1e3; bad = f.error; dispatch_semaphore_signal(done); }];
        [q commit:&cb count:1 options:o];
        if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC)) || bad) { NSLog(@"stopped: %@", bad); return 1; }
        ms[s][work][way][k] = took;
    }
    for (int s = 0; s < SIDES; s++) for (int work = 0; work < WORKS; work++) {
        printf("%4d x %-4d %-14s", sides[s], sides[s], works[work]);
        for (int way = 0; way < WAYS; way++) {
            qsort(ms[s][work][way] + 1, ROUNDS, 8, byValue);
            printf("  %s %.3f ms (%.3f to %.3f)", ways[way], ms[s][work][way][1 + ROUNDS / 2], ms[s][work][way][1], ms[s][work][way][ROUNDS]);
        }
        puts("");
    }
    return 0;
} }
