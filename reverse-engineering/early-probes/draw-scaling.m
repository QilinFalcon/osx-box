// Does encoding Metal 4 draws scale over threads? clang -O2 -fobjc-arc -framework Metal -framework Foundation. Same work per thread, one render pass per list (own 64x64 target per thread), nothing is committed. See encode-scaling.m.
#import <Metal/Metal.h>
#include <stdatomic.h>
#include <pthread.h>
#include <time.h>
enum { LISTS = 40, COMMANDS = 2000 };
static id<MTLDevice> d; static id<MTLRenderPipelineState> P[4]; static id<MTLBuffer> x; static atomic_int ready, go; static int mode; static double wall[8], cpu[8];
static double now(clockid_t c) { struct timespec t; clock_gettime(c, &t); return t.tv_sec * 1e6 + t.tv_nsec / 1e3; }
static void *work(void *arg) { @autoreleasepool {
	long me = (long)arg; pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
	id<MTL4CommandAllocator> a = [d newCommandAllocator]; id<MTL4CommandBuffer> b = [d newCommandBuffer]; MTL4ArgumentTableDescriptor *td = [MTL4ArgumentTableDescriptor new]; td.maxBufferBindCount = 4; id<MTL4ArgumentTable> t = [d newArgumentTableWithDescriptor:td error:nil]; MTLGPUAddress at = x.gpuAddress;
	MTLTextureDescriptor *xd = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm width:64 height:64 mipmapped:NO]; xd.usage = MTLTextureUsageRenderTarget; xd.storageMode = MTLStorageModePrivate; MTL4RenderPassDescriptor *rp = [MTL4RenderPassDescriptor new]; rp.colorAttachments[0].texture = [d newTextureWithDescriptor:xd]; rp.colorAttachments[0].loadAction = MTLLoadActionClear; rp.colorAttachments[0].storeAction = MTLStoreActionStore;
	for (int round = 0; round < 2; round++) {
		if (round) { atomic_fetch_add(&ready, 1); while (!atomic_load(&go)); }
		double w = now(CLOCK_UPTIME_RAW), c = now(CLOCK_THREAD_CPUTIME_ID);
		for (int l = 0; l < LISTS; l++) { [b beginCommandBufferWithAllocator:a]; id<MTL4RenderCommandEncoder> e = [b renderCommandEncoderWithDescriptor:rp]; [e setRenderPipelineState:P[0]]; [e setArgumentTable:t atStages:MTLRenderStageVertex | MTLRenderStageFragment];
			for (int i = 0; i < COMMANDS; i++) { if (mode) [t setAddress:at + 256 * (i & 7) atIndex:0]; if (mode == 2) [e setRenderPipelineState:P[i & 3]]; [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3]; } [e endEncoding]; [b endCommandBuffer]; }
		wall[me] = now(CLOCK_UPTIME_RAW) - w; cpu[me] = now(CLOCK_THREAD_CPUTIME_ID) - c; [a reset];
	} } return NULL; }
int main(void) { @autoreleasepool {
	d = MTLCreateSystemDefaultDevice(); x = [d newBufferWithLength:4096 options:0];
	for (int i = 0; i < 4; i++) { NSError *er = nil; id<MTLLibrary> l = [d newLibraryWithSource:[NSString stringWithFormat:@"#include <metal_stdlib>\nusing namespace metal; vertex float4 v(constant float4 *x [[buffer(0)]], uint i [[vertex_id]]) { return x[i] * %d; } fragment float4 f(constant float4 *x [[buffer(0)]]) { return x[1]; }", i + 1] options:nil error:&er]; MTLRenderPipelineDescriptor *r = [MTLRenderPipelineDescriptor new]; r.vertexFunction = [l newFunctionWithName:@"v"]; r.fragmentFunction = [l newFunctionWithName:@"f"]; r.colorAttachments[0].pixelFormat = MTLPixelFormatBGRA8Unorm; P[i] = [d newRenderPipelineStateWithDescriptor:r error:&er]; if (!P[i]) { NSLog(@"%@", er); return 1; } }
	const char *names[] = { "same state", "new address each", "new address and pipeline each" };
	for (mode = 0; mode < 3; mode++) { double first = 0; printf("2000 draws, %s\n", names[mode]);
		for (int n = 1; n <= 8; n *= 2) { atomic_store(&ready, 0); atomic_store(&go, 0); pthread_t p[8]; for (long i = 0; i < n; i++) pthread_create(&p[i], NULL, work, (void *)i); while (atomic_load(&ready) < n) usleep(50); atomic_store(&go, 1); double W = 0, C = 0; for (int i = 0; i < n; i++) { pthread_join(p[i], NULL); W = MAX(W, wall[i]); C += cpu[i] / n; } if (n == 1) first = W;
			double per = LISTS * COMMANDS; printf("  %d threads: wall %7.1f ns, CPU %7.1f ns per draw and thread; total rate x%.2f\n", n, W * 1e3 / per, C * 1e3 / per, n * first / W); } }
	return 0; } }
