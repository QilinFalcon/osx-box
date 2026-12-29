// Does encoding Metal 4 commands scale over threads? clang -O2 -fobjc-arc -framework Metal -framework Foundation. Threads are started once and spin on a start flag, nothing is shared but the device and one pipeline; nothing is committed. For 1 to 8 threads: wall time and CPU time per command, for the same work PER THREAD (so perfect scaling = the same wall time).
#import <Metal/Metal.h>
#include <stdatomic.h>
#include <pthread.h>
#include <time.h>
enum { LISTS = 40 };
static id<MTLDevice> d; static id<MTLComputePipelineState> P, own[8][4]; static id<MTLBuffer> x; static atomic_int ready, go; static int COMMANDS, mode; static double wall[8], cpu[8];
static double now(clockid_t c) { struct timespec t; clock_gettime(c, &t); return t.tv_sec * 1e6 + t.tv_nsec / 1e3; }
static void *work(void *arg) { @autoreleasepool {
	long me = (long)arg; pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
	id<MTL4CommandAllocator> a = [d newCommandAllocator]; id<MTL4CommandBuffer> b = [d newCommandBuffer]; MTL4ArgumentTableDescriptor *td = [MTL4ArgumentTableDescriptor new]; td.maxBufferBindCount = 4; id<MTL4ArgumentTable> t = [d newArgumentTableWithDescriptor:td error:nil]; MTLGPUAddress at = x.gpuAddress; id<MTLComputePipelineState> mine = mode == 3 ? own[me][0] : P; MTLSize one = MTLSizeMake(1, 1, 1);
	for (int round = 0; round < 2; round++) { // the first round warms up the allocator
		if (round) { atomic_fetch_add(&ready, 1); while (!atomic_load(&go)); }
		double w = now(CLOCK_UPTIME_RAW), c = now(CLOCK_THREAD_CPUTIME_ID);
		for (int l = 0; l < LISTS; l++) { [b beginCommandBufferWithAllocator:a]; id<MTL4ComputeCommandEncoder> e = [b computeCommandEncoder]; [e setComputePipelineState:mine]; [e setArgumentTable:t];
			for (int i = 0; i < COMMANDS; i++) { if (mode == 4) [e setComputePipelineState:own[me][i & 3]]; if (mode == 5) [e setComputePipelineState:own[0][i & 3]]; if (mode != 1) [t setAddress:at + 256 * (i & 7) atIndex:0]; [e dispatchThreadgroups:one threadsPerThreadgroup:one]; } [e endEncoding]; [b endCommandBuffer]; }
		wall[me] = now(CLOCK_UPTIME_RAW) - w; cpu[me] = now(CLOCK_THREAD_CPUTIME_ID) - c; [a reset];
	} } return NULL; }
int main(void) { @autoreleasepool {
	d = MTLCreateSystemDefaultDevice(); x = [d newBufferWithLength:4096 options:0]; P = [d newComputePipelineStateWithFunction:[[d newLibraryWithSource:@"kernel void a(device uint *x [[buffer(0)]]) { x[0] = 1; }" options:nil error:nil] newFunctionWithName:@"a"] error:nil];
	const char *names[] = { "2000 dispatches, new address each", "2000 dispatches, same address", "empty lists", "2000 dispatches, a pipeline object per thread", "pipeline change before each, 4 per thread", "pipeline change before each, 4 shared by all" };
	for (int i = 0; i < 32; i++) own[i / 4][i % 4] = [d newComputePipelineStateWithFunction:[[d newLibraryWithSource:[NSString stringWithFormat:@"kernel void a(device uint *x [[buffer(0)]]) { x[0] = %d; }", i + 2] options:nil error:nil] newFunctionWithName:@"a"] error:nil];
	for (mode = 0; mode < 6; mode++) { COMMANDS = mode == 2 ? 0 : 2000; printf("%s\n", names[mode]);
		for (int n = 1; n <= 8; n *= 2) { atomic_store(&ready, 0); atomic_store(&go, 0); pthread_t p[8]; for (long i = 0; i < n; i++) pthread_create(&p[i], NULL, work, (void *)i); while (atomic_load(&ready) < n) usleep(50); atomic_store(&go, 1); double W = 0, C = 0; for (int i = 0; i < n; i++) { pthread_join(p[i], NULL); if (wall[i] > W) W = wall[i]; C += cpu[i] / n; }
			double per = LISTS * (COMMANDS ? COMMANDS : 1); printf("  %d threads: wall %7.1f ns, CPU %7.1f ns per %s and thread; total rate x%.2f\n", n, W * 1e3 / per, C * 1e3 / per, COMMANDS ? "dispatch" : "list", n * (({ static double first; if (n == 1) first = W; first; })) / W); } }
	return 0; } }
