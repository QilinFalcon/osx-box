// Does a small commit on a second Metal 4 queue get past a busy first one sooner with another priority?
// The first queue runs bounded work of about 40 ms a commit; the second one small pass every 21 ms. Ends by itself.
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#import <stdatomic.h>
@protocol Priority - (BOOL)setGPUPriority:(NSUInteger)p; - (NSUInteger)getGPUPriority; @end
static int upwards(const void *a, const void *b) { double x = *(double *)a - *(double *)b; return (x > 0) - (x < 0); }
int main(void) { @autoreleasepool { id<MTLDevice> d = MTLCreateSystemDefaultDevice(); NSError *e;
    id<MTLLibrary> l = [d newLibraryWithSource:@"#include <metal_stdlib>\nusing namespace metal; struct V{float4 p[[position]];}; vertex V v(uint i[[vertex_id]]){V o; o.p=float4(i==1?3:-1,i==2?3:-1,0,1); return o;} fragment float4 f(V i[[stage_in]]){ float x=i.p.x*1e-3; for(int n=0;n<900;n++) x=sin(x*1.7+i.p.y*1e-3); return float4(x);} fragment float4 g(V i[[stage_in]]){return float4(0.4);}" options:nil error:&e];
    id<MTLRenderPipelineState> (^pipe)(NSString *) = ^(NSString *f) { MTLRenderPipelineDescriptor *p = [MTLRenderPipelineDescriptor new]; p.vertexFunction = [l newFunctionWithName:@"v"]; p.fragmentFunction = [l newFunctionWithName:f]; p.colorAttachments[0].pixelFormat = MTLPixelFormatRGBA8Unorm; return [d newRenderPipelineStateWithDescriptor:p error:nil]; };
    id<MTLRenderPipelineState> heavy = pipe(@"f"), light = pipe(@"g"); if (!heavy || !light) { puts("no pipeline"); return 1; }
    MTLTextureDescriptor *t = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm width:1344 height:756 mipmapped:NO]; t.usage = MTLTextureUsageRenderTarget; t.storageMode = MTLStorageModePrivate; id<MTLTexture> a = [d newTextureWithDescriptor:t]; t.width = 2560; t.height = 1440; id<MTLTexture> b = [d newTextureWithDescriptor:t];
    id<MTLResidencySet> r = [d newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:nil]; [r addAllocation:a]; [r addAllocation:b]; [r commit];
    id<MTL4CommandQueue> game = [d newMTL4CommandQueue], screen = [d newMTL4CommandQueue]; [game addResidencySet:r]; [screen addResidencySet:r];
    id<MTLSharedEvent> gameDone = [d newSharedEvent], screenDone = [d newSharedEvent];
    void (^draw)(id<MTL4CommandQueue>, id<MTL4CommandBuffer>, id<MTL4CommandAllocator>, id<MTLTexture>, id<MTLRenderPipelineState>, int) = ^(id<MTL4CommandQueue> q, id<MTL4CommandBuffer> c, id<MTL4CommandAllocator> m, id<MTLTexture> to, id<MTLRenderPipelineState> p, int passes) { [m reset]; [c beginCommandBufferWithAllocator:m];
        for (int i = 0; i < passes; i++) { MTL4RenderPassDescriptor *x = [MTL4RenderPassDescriptor new]; x.colorAttachments[0].texture = to; x.colorAttachments[0].loadAction = MTLLoadActionDontCare; x.colorAttachments[0].storeAction = MTLStoreActionStore; id<MTL4RenderCommandEncoder> n = [c renderCommandEncoderWithDescriptor:x]; [n setRenderPipelineState:p]; [n drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3]; [n endEncoding]; }
        [c endCommandBuffer]; [q commit:&c count:1]; };
    __block _Atomic int stop = 0; __block double frame = 0; dispatch_semaphore_t over = dispatch_semaphore_create(0);
    double began = CACurrentMediaTime();
    dispatch_async(dispatch_queue_create("game", DISPATCH_QUEUE_SERIAL), ^{ id<MTL4CommandBuffer> c[2] = {[d newCommandBuffer], [d newCommandBuffer]}; id<MTL4CommandAllocator> m[2] = {[d newCommandAllocator], [d newCommandAllocator]}; uint64_t n = 0; int passes = 4;
        while (!atomic_load(&stop) && CACurrentMediaTime() - began < 45) @autoreleasepool { n++; if (n > 2) [gameDone waitUntilSignaledValue:n - 2 timeoutMS:2000]; double now = CACurrentMediaTime(); static double before; if (before > 0) { frame += (now - before - frame) / 8; if (n > 12 && n < 200) { if (frame < 0.034) passes++; else if (frame > 0.046 && passes > 1) passes--; } } before = now;
            draw(game, c[n % 2], m[n % 2], a, heavy, passes); [game signalEvent:gameDone value:n]; }
        [gameDone waitUntilSignaledValue:n timeoutMS:2000]; printf("the busy queue: %d passes, %.1f ms a commit\n", passes, frame * 1e3); dispatch_semaphore_signal(over); });
    [NSThread sleepForTimeInterval:8]; id<MTL4CommandBuffer> c = [d newCommandBuffer]; id<MTL4CommandAllocator> m = [d newCommandAllocator]; static double took[3][1000]; int count[3] = {0}; uint64_t n = 0;
    for (int block = 0; block < 15; block++) { int p = (int[]){1, 0, 2}[block % 3]; BOOL is = [(id<Priority>)screen setGPUPriority:p]; if (block < 3) printf("priority %d: taken %d, reads %lu\n", p, is, (unsigned long)[(id<Priority>)screen getGPUPriority]);
        for (int i = 0; i < 80; i++) @autoreleasepool { double at = CACurrentMediaTime(); draw(screen, c, m, b, light, 1); [screen signalEvent:screenDone value:++n]; [screenDone waitUntilSignaledValue:n timeoutMS:1000]; double t1 = (CACurrentMediaTime() - at) * 1e3; if (i > 5) took[p][count[p]++] = t1; double wait = 0.021 - (CACurrentMediaTime() - at); if (wait > 0) [NSThread sleepForTimeInterval:wait]; } }
    atomic_store(&stop, 1); dispatch_semaphore_wait(over, dispatch_time(DISPATCH_TIME_NOW, 4 * NSEC_PER_SEC));
    for (int p = 0; p < 3; p++) { double s = 0; for (int i = 0; i < count[p]; i++) s += took[p][i]; qsort(took[p], count[p], sizeof(double), upwards); printf("priority %d: a small pass is done after mean %.2f ms, middle %.2f, 95%% under %.2f, most %.2f (%d)\n", p, s / count[p], took[p][count[p] / 2], took[p][count[p] * 95 / 100], took[p][count[p] - 1], count[p]); }
} }
