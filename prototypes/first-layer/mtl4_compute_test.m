// Part 1: constants, two root addresses, a heap slot named by a constant, direct and indirect, against values computed on the CPU. Bounded.
// Part 2 (MSC_LIB and containers as arguments): the layout rule against the converter's own reflection of real translated programs.
#import "mtl4_compute.h"
#include <dlfcn.h>
static NSString *src = @"#include <metal_stdlib>\nusing namespace metal;\nstruct E { device uint *p; ulong tex, meta; };\nstruct A { uint k[5]; uint pad; device const uint *in; device uint *out; ulong last; };\n"
	"kernel void f(device const E *heap [[buffer(0)]], constant A &a [[buffer(2)]], uint i [[thread_position_in_grid]]) { if (i < 4096) a.out[i] = a.in[i] * a.k[0] + heap[a.k[1]].p[i] + a.k[4] + uint(a.last); }";
static int layouts(int n, char **v) {
	void *d = getenv("MSC_LIB") ? dlopen(getenv("MSC_LIB"), RTLD_NOW) : NULL; if (!d || n < 2) { puts("layout check skipped: no converter or containers"); return 0; } int bad = 0, seen = 0;
#define F(r, n, ...) r (*n)(__VA_ARGS__) = (r(*)(__VA_ARGS__))dlsym(d, #n)
	F(void *, IRObjectCreateFromDXIL, const uint8_t *, size_t, uint32_t); F(void *, IRCompilerCreate, void); F(void, IRCompilerSetMinimumGPUFamily, void *, uint32_t); F(void, IRCompilerSetMinimumDeploymentTarget, void *, uint32_t, const char *);
	F(void *, IRCompilerAllocCompileAndLink, void *, const char *, void *, void **); F(void *, IRShaderReflectionCreate, void); F(bool, IRObjectGetReflection, void *, uint32_t, void *); F(const char *, IRShaderReflectionCopyJSONString, void *);
	for (int f = 1; f < n; f++) {
		NSData *x = [NSData dataWithContentsOfFile:@(v[f])]; void *c = IRCompilerCreate(); IRCompilerSetMinimumGPUFamily(c, 1009); IRCompilerSetMinimumDeploymentTarget(c, 0, "26.0.0"); void *e = 0, *o = IRCompilerAllocCompileAndLink(c, 0, IRObjectCreateFromDXIL(x.bytes, x.length, 0), &e), *r = IRShaderReflectionCreate();
		if (!o || !IRObjectGetReflection(o, 8, r)) { printf("%s: not converted\n", v[f]); bad++; continue; }
		NSDictionary *j = [NSJSONSerialization JSONObjectWithData:[@(IRShaderReflectionCopyJSONString(r)) dataUsingEncoding:NSUTF8StringEncoding] options:0 error:nil]; NSArray *t = j[@"TopLevelArgumentBuffer"];
		if (getenv("SHOW")) NSLog(@"%@", t);
		Arg a[64]; unsigned at[64], k = 0; for (NSDictionary *q in t) { NSString *y = q[@"Type"]; a[k++] = (Arg){[y isEqual:@"Constant"] ? ARG_CONSTANTS : [y isEqual:@"Table"] ? ARG_SAMPLERS : ARG_ADDRESS, [q[@"Size"] unsignedIntValue] / 4}; }
		l4_layout(a, k, at); int wrong = 0; for (unsigned i = 0; i < k; i++) wrong += at[i] != [t[i][@"EltOffset"] unsignedIntValue]; for (unsigned i = 0; i + 1 < k; i++) wrong += a[i].kind == ARG_SAMPLERS;
		printf("%s: %u arguments, %d at another place\n", strrchr(v[f], '/') ? strrchr(v[f], '/') + 1 : v[f], k, wrong); bad += wrong + !k; seen++;
	} return bad + !seen;
}
int main(int n, char **v) { @autoreleasepool {
	id<MTLDevice> d = MTLCreateSystemDefaultDevice(); id<MTL4CommandQueue> q = [d newMTL4CommandQueueWithDescriptor:[MTL4CommandQueueDescriptor new] error:nil]; l4_start(d, q, 8); NSError *e = nil;
	id<MTLLibrary> l = [d newLibraryWithSource:src options:nil error:&e]; if (!l) { NSLog(@"%@", e); return 1; } id<MTLComputePipelineState> s = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"f"] error:nil];
	enum { N = 4096 }; id<MTLBuffer> b[5]; for (int i = 0; i < 5; i++) { b[i] = [d newBufferWithLength:N * 4 options:MTLResourceStorageModeShared]; l4_residency(b[i]); }
	uint32_t *in = b[0].contents, *other = b[1].contents, *o1 = b[2].contents, *o2 = b[3].contents; HeapEntry *h = b[4].contents; for (int i = 0; i < N; i++) { in[i] = i * 7; other[i] = i ^ 0x55; } h[9].address = b[1].gpuAddress; uint32_t *rec = (uint32_t *)((char *)b[4].contents + 8192); rec[0] = N / 64; rec[1] = rec[2] = 1;
	Arg a[] = {{ARG_CONSTANTS, 5}, {ARG_ADDRESS}, {ARG_ADDRESS}, {ARG_SAMPLERS}}; Program p = {s, MTLSizeMake(64, 1, 1), a, 4}; static Context c; l4_context(&c);
	uint32_t k1[5] = {3, 9, 0, 0, 100}, k2[5] = {5, 9, 0, 0, 200}; Value v1[] = {{k1}, {0, b[0].gpuAddress}, {0, b[2].gpuAddress}, {0, 11}}, v2[] = {{k2}, {0, b[2].gpuAddress}, {0, b[3].gpuAddress}, {0, 13}};
	BOOL ok = l4_dispatch(&c, &p, b[4].gpuAddress, 0, v1, MTLSizeMake(N / 64, 1, 1));
	[c.compute barrierAfterEncoderStages:MTLStageDispatch beforeEncoderStages:MTLStageDispatch visibilityOptions:MTL4VisibilityOptionDevice]; // the second reads what the first wrote
	ok &= l4_dispatch_indirect(&c, &p, b[4].gpuAddress, 0, v2, b[4].gpuAddress + 8192); ok &= l4_dispatch(&c, &p, 0, 0, v1, MTLSizeMake(0, 1, 1));
	List t = l4_close(&c); ok &= l4_wait(l4_commit(&t, 1), 5000); int bad = 0; for (uint32_t i = 0; i < N; i++) { uint32_t w1 = i * 7 * 3 + (i ^ 0x55) + 111, w2 = w1 * 5 + (i ^ 0x55) + 213; bad += (o1[i] != w1) + (o2[i] != w2); }
	printf("dispatch: finished %d, wrong %d of %d, errors %d\n", ok, bad, 2 * N, l4_counts().errors); return !ok || bad || l4_counts().errors || layouts(n, v); } }
