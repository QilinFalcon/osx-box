// Threads record jobs at the same time and in any order; the commits are in job order. Every job does x = x * 3 + job over a buffer (two dispatches), which gives another result in any other order. Bounded work.
#import "mtl4_lists.h"
#import <mach/mach_time.h>
#include <stdatomic.h>
static int number(const char *n, int d) { const char *v = getenv(n); return v ? atoi(v) : d; }
enum { MOST = 16, JOBS = 96, FRAMES = 40, N = 16384 };
static NSString *src = @"#include <metal_stdlib>\nusing namespace metal;\nkernel void a(device uint *x [[buffer(0)]], uint i [[thread_position_in_grid]]) { x[i] *= 3; }\nkernel void b(device uint *x [[buffer(0)]], constant uint *k [[buffer(1)]], uint i [[thread_position_in_grid]]) { x[i] += k[i & 63]; }";
int main(int argc, char **argv) { @autoreleasepool {
	BOOL broken = argc > 1; int THREADS = MIN(number("THREADS", 8), MOST), extra = number("EXTRA", 0), more = number("MORE", 0); id<MTLDevice> d = MTLCreateSystemDefaultDevice(); MTL4CommandQueueDescriptor *qd = [MTL4CommandQueueDescriptor new];
	id<MTL4CommandQueue> q = [d newMTL4CommandQueueWithDescriptor:qd error:nil]; l4_start(d, q, number("LIMIT", 48));
	NSError *e = nil; id<MTLLibrary> l = [d newLibraryWithSource:src options:nil error:&e]; if (!l) { NSLog(@"%@", e); return 1; }
	id<MTLComputePipelineState> A = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"a"] error:nil], B = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"b"] error:nil];
	id<MTLBuffer> x = [d newBufferWithLength:N * 4 + 256 options:MTLResourceStorageModeShared]; l4_residency(x); uint32_t *p = x.contents; static uint32_t want[64]; for (int i = 0; i < N; i++) p[i] = i & 63; for (int i = 0; i < 64; i++) want[i] = i;
	static Context ctx[MOST]; for (int i = 0; i < THREADS; i++) l4_context(&ctx[i]);
	static List lists[JOBS]; uint64_t last = 0, record = 0, commit = 0; dispatch_queue_t g = dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0);
	for (int f = 0; f < FRAMES; f++) {
		__block atomic_int next = 0; uint64_t t0 = mach_absolute_time();
		dispatch_apply(THREADS, g, ^(size_t t) { @autoreleasepool { Context *c = &ctx[t]; for (int j; (j = atomic_fetch_add(&next, 1)) < JOBS;) {
			MTLGPUAddress at; uint32_t *k = l4_upload(c, 4096, &at); if (extra) { MTLGPUAddress no; l4_upload(c, extra, &no); } for (int i = 0; i < 64; i++) k[i] = f * JOBS + j + i;
			id<MTL4ComputeCommandEncoder> s = l4_compute(c); MTLSize n = MTLSizeMake(N, 1, 1), w = MTLSizeMake(64, 1, 1);
			[s barrierAfterQueueStages:MTLStageDispatch beforeStages:MTLStageDispatch visibilityOptions:MTL4VisibilityOptionDevice]; // the first-use fix-up at the start of a list
			[c->table setAddress:x.gpuAddress atIndex:0]; [c->table setAddress:at atIndex:1];
			[s setComputePipelineState:A]; [s dispatchThreads:n threadsPerThreadgroup:w];
			[s barrierAfterEncoderStages:MTLStageDispatch beforeEncoderStages:MTLStageDispatch visibilityOptions:MTL4VisibilityOptionDevice];
			[s setComputePipelineState:B]; [s dispatchThreads:n threadsPerThreadgroup:w];
			// MORE: cost of encoding alone, dispatches of one thread that change nothing.
			if (more) { [c->table setAddress:x.gpuAddress + N * 4 atIndex:0]; [s setComputePipelineState:A]; for (int i = 0; i < more; i++) { [c->table setAddress:at + 256 * (i & 7) atIndex:1]; [s dispatchThreads:MTLSizeMake(1, 1, 1) threadsPerThreadgroup:MTLSizeMake(1, 1, 1)]; } }
			lists[j] = l4_close(c); } } });
		uint64_t t1 = mach_absolute_time();
		if (broken) { List t = lists[5]; lists[5] = lists[60]; lists[60] = t; }
		last = l4_commit(lists, JOBS); record += t1 - t0; commit += mach_absolute_time() - t1;
		for (int j = 0; j < JOBS; j++) for (int i = 0; i < 64; i++) want[i] = want[i] * 3 + f * JOBS + j + i;
	}
	BOOL ok = l4_wait(last, 10000); int bad = 0; for (int i = 0; i < N; i++) bad += p[i] != want[i & 63]; mach_timebase_info_data_t tb; mach_timebase_info(&tb); double us = tb.numer / 1e3 / tb.denom / (FRAMES * JOBS); Counts c = l4_counts();
	printf("finished %d, errors %d, wrong values %d of %d; lists %u, commits %u, command buffers made %u, blocks %u, waits %u, over the limit %u; a list: record %.2f us (%d threads), commit %.2f us\n", ok, c.errors, bad, N, c.lists, c.commits, c.buffers, c.blocks, c.waits, c.over, record * us, THREADS, commit * us);
	return !ok || bad || c.errors; } }
