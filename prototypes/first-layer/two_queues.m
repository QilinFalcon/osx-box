// Does a second Metal 4 queue save time on this Mac? clang -O2 -fobjc-arc -framework Metal -framework Foundation. Small bounded work, no game needed.
// Job G (graphics) and job C (compute), a few ms each. Compared: both in ONE command stream (G then C with a barrier, as WinMac does), the same without the barrier, and C on a second queue. G is a depth-only pass (like shadows, limited by geometry), a pixel-heavy pass, or compute. Medians of 40 rounds, wall time from commit to both finished.
#import <Metal/Metal.h>
#include <time.h>
static double now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1e6; }
static int cmp(const void *a, const void *b) { double x = *(double *)a - *(double *)b; return x < 0 ? -1 : x > 0; }
int main(void) { @autoreleasepool {
	id<MTLDevice> d = MTLCreateSystemDefaultDevice(); NSError *er = nil;
	id<MTLLibrary> l = [d newLibraryWithSource:@"#include <metal_stdlib>\nusing namespace metal;"
		"kernel void work(device float *x [[buffer(0)]], uint i [[thread_position_in_grid]]) { float a = x[i]; for (int k = 0; k < 160; k++) a = fma(a, 1.0001f, sin(a)); x[i] = a; }"
		"kernel void mem(device float *x [[buffer(0)]], uint i [[thread_position_in_grid]]) { float a = 0; uint j = i; for (int k = 0; k < 10; k++) { j = (j * 1664525u + 1013904223u) & 0x7FFFFFu; a += x[j]; } x[i] = a * 0.01f; }"
		"struct V { float4 p [[position]]; }; vertex V v(uint i [[vertex_id]]) { uint t = i / 3, c = i % 3; float2 o = float2(t % 1000, t / 1000 % 1000) / 500 - 1; return { float4(o + float2(c == 1, c == 2) * 0.004f, 0.5f + 0.0000001f * t, 1) }; }"
		"vertex V full(uint i [[vertex_id]]) { return { float4(i == 1 ? 3 : -1, i == 2 ? 3 : -1, 0.5, 1) }; }"
		"fragment float4 f(V p [[stage_in]]) { float a = p.p.x * 0.001f; for (int k = 0; k < 120; k++) a = fma(a, 1.0001f, sin(a)); return a; }" options:nil error:&er]; if (!l) { NSLog(@"%@", er); return 1; }
	static id<MTLComputePipelineState> P[2]; P[0] = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"work"] error:&er]; P[1] = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"mem"] error:&er];
	MTLRenderPipelineDescriptor *r = [MTLRenderPipelineDescriptor new]; r.vertexFunction = [l newFunctionWithName:@"v"]; r.depthAttachmentPixelFormat = MTLPixelFormatDepth32Float; id<MTLRenderPipelineState> depth = [d newRenderPipelineStateWithDescriptor:r error:&er];
	MTLRenderPipelineDescriptor *r2 = [MTLRenderPipelineDescriptor new]; r2.vertexFunction = [l newFunctionWithName:@"full"]; r2.fragmentFunction = [l newFunctionWithName:@"f"]; r2.colorAttachments[0].pixelFormat = MTLPixelFormatRGBA16Float; id<MTLRenderPipelineState> pixels = [d newRenderPipelineStateWithDescriptor:r2 error:&er]; if (!depth || !pixels || !P[0] || !P[1]) { NSLog(@"%@", er); return 1; }
	MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatDepth32Float width:2048 height:2048 mipmapped:NO]; td.usage = MTLTextureUsageRenderTarget; td.storageMode = MTLStorageModePrivate; id<MTLTexture> zt = [d newTextureWithDescriptor:td]; td.pixelFormat = MTLPixelFormatRGBA16Float; id<MTLTexture> ct = [d newTextureWithDescriptor:td];
	id<MTLBuffer> bg = [d newBufferWithLength:32 << 20 options:0], bc = [d newBufferWithLength:32 << 20 options:0];
	id<MTLResidencySet> rs = [d newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:&er]; id<MTLAllocation> all[] = { zt, ct, bg, bc }; for (int i = 0; i < 4; i++) [rs addAllocation:all[i]]; [rs commit]; [rs requestResidency];
	id<MTL4CommandQueue> q1 = [d newMTL4CommandQueue], q2 = [d newMTL4CommandQueue]; [q1 addResidencySet:rs]; [q2 addResidencySet:rs]; id<MTLSharedEvent> e1 = [d newSharedEvent], e2 = [d newSharedEvent]; uint64_t v = 0;
	MTL4ArgumentTableDescriptor *ad = [MTL4ArgumentTableDescriptor new]; ad.maxBufferBindCount = 1; id<MTL4ArgumentTable> tg = [d newArgumentTableWithDescriptor:ad error:&er], tc = [d newArgumentTableWithDescriptor:ad error:&er]; [tg setAddress:bg.gpuAddress atIndex:0]; [tc setAddress:bc.gpuAddress atIndex:0];
	id<MTL4CommandAllocator> a1 = [d newCommandAllocator], a2 = [d newCommandAllocator]; id<MTL4CommandBuffer> c1 = [d newCommandBuffer], c2 = [d newCommandBuffer];
	const char *gn[] = { "depth-only geometry", "pixel shading", "compute (maths)" }, *cn[] = { "maths", "memory" };
	void (^compute)(id<MTL4CommandBuffer>, id<MTL4ArgumentTable>, int, BOOL) = ^(id<MTL4CommandBuffer> cb, id<MTL4ArgumentTable> t, int kind, BOOL wait) { id<MTL4ComputeCommandEncoder> e = [cb computeCommandEncoder]; if (wait) [e barrierAfterQueueStages:MTLStageAll beforeStages:MTLStageAll visibilityOptions:MTL4VisibilityOptionDevice]; [e setComputePipelineState:P[kind]]; [e setArgumentTable:t]; [e dispatchThreads:MTLSizeMake(kind ? 6000000 : 4000000, 1, 1) threadsPerThreadgroup:MTLSizeMake(256, 1, 1)]; [e endEncoding]; };
	void (^graphics)(id<MTL4CommandBuffer>, int) = ^(id<MTL4CommandBuffer> cb, int kind) { if (kind == 2) { compute(cb, tg, 0, NO); return; } MTL4RenderPassDescriptor *p = [MTL4RenderPassDescriptor new]; if (kind == 0) { p.depthAttachment.texture = zt; p.depthAttachment.loadAction = MTLLoadActionClear; p.depthAttachment.storeAction = MTLStoreActionStore; } else { p.colorAttachments[0].texture = ct; p.colorAttachments[0].loadAction = MTLLoadActionDontCare; p.colorAttachments[0].storeAction = MTLStoreActionStore; }
		id<MTL4RenderCommandEncoder> e = [cb renderCommandEncoderWithDescriptor:p]; [e setRenderPipelineState:kind ? pixels : depth]; [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:kind ? 3 : 3 * 3000000]; [e endEncoding]; };
	int bad = 0;
	for (int g = 0; g < 3; g++) for (int c = 0; c < 2; c++) { double T[5][40]; // G alone, C alone, one queue with barrier, one queue without, two queues
		for (int n = 0; n < 40; n++) for (int m = 0; m < 5; m++) @autoreleasepool { v++; BOOL two = m == 4; [a1 reset]; [c1 beginCommandBufferWithAllocator:a1]; [c1 useResidencySet:rs]; if (m != 1) graphics(c1, g); if (m == 1 || m == 2 || m == 3) compute(c1, tc, c, m == 2); [c1 endCommandBuffer];
			if (two) { [a2 reset]; [c2 beginCommandBufferWithAllocator:a2]; [c2 useResidencySet:rs]; compute(c2, tc, c, NO); [c2 endCommandBuffer]; }
			double t = now(); [q1 commit:&c1 count:1]; if (two) { [q2 commit:&c2 count:1]; [q2 signalEvent:e2 value:v]; } [q1 signalEvent:e1 value:v];
			if (![e1 waitUntilSignaledValue:v timeoutMS:3000] || (two && ![e2 waitUntilSignaledValue:v timeoutMS:3000])) { puts("no answer in 3 s, stopping"); return 2; } T[m][n] = now() - t; }
		double M[5]; for (int m = 0; m < 5; m++) { qsort(T[m], 40, sizeof(double), cmp); M[m] = T[m][20]; }
		printf("%-20s + compute (%s): alone %.2f and %.2f ms; one queue, barrier %.2f; one queue, no barrier %.2f; two queues %.2f (%+.0f%% against barrier)\n", gn[g], cn[c], M[0], M[1], M[2], M[3], M[4], 100 * (M[4] / M[2] - 1)); }
	return bad; } }
