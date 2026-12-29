// What Metal's compiler makes of a DXIL compute container: Apple's converter, then a pipeline and its statistics. Runs nothing.
//   clang -arch arm64 -fobjc-arc -framework Metal -framework Foundation -o dxil-stats dxil-stats.m ; MSC_LIB=... ./dxil-stats a.dxil b.dxil
#import <Metal/Metal.h>
#include <dlfcn.h>
#include <objc/message.h>
typedef void *P;
#define F(r, n, ...) r (*n)(__VA_ARGS__) = (r(*)(__VA_ARGS__))dlsym(d, #n)
int main(int c, char **v) { @autoreleasepool {
  void *d = dlopen(getenv("MSC_LIB") ?: "", RTLD_NOW); if (!d) { puts(dlerror()); return 1; }
  F(P, IRObjectCreateFromDXIL, const uint8_t *, size_t, uint32_t); F(P, IRCompilerCreate, void);
  F(void, IRCompilerSetMinimumGPUFamily, P, uint32_t); F(void, IRCompilerSetMinimumDeploymentTarget, P, uint32_t, const char *);
  F(void, IRCompilerSetEntryPointName, P, const char *); F(P, IRCompilerAllocCompileAndLink, P, const char *, P, P *);
  F(P, IRMetalLibBinaryCreate, void); F(bool, IRObjectGetMetalLibBinary, P, uint32_t, P);
  F(size_t, IRMetalLibGetBytecodeSize, P); F(size_t, IRMetalLibGetBytecode, P, uint8_t *); F(uint32_t, IRErrorGetCode, P);
  id<MTLDevice> dev = MTLCreateSystemDefaultDevice();
  for (int i = 1; i < c; i++) {
    NSData *x = [NSData dataWithContentsOfFile:@(v[i])]; P comp = IRCompilerCreate();
    IRCompilerSetMinimumGPUFamily(comp, 1009); IRCompilerSetMinimumDeploymentTarget(comp, 0, "26.0.0"); IRCompilerSetEntryPointName(comp, "probe");
    P e = 0, o = IRCompilerAllocCompileAndLink(comp, 0, IRObjectCreateFromDXIL(x.bytes, x.length, 0), &e);
    if (!o) { printf("%s: converter error %u\n", v[i], e ? IRErrorGetCode(e) : 0); continue; }
    P m = IRMetalLibBinaryCreate(); if (!IRObjectGetMetalLibBinary(o, 8, m)) { printf("%s: no compute library\n", v[i]); continue; }
    NSMutableData *b = [NSMutableData dataWithLength:IRMetalLibGetBytecodeSize(m)]; IRMetalLibGetBytecode(m, b.mutableBytes);
    NSError *er = nil; id<MTLLibrary> lib = [dev newLibraryWithData:dispatch_data_create(b.bytes, b.length, nil, nil) error:&er];
    MTLComputePipelineDescriptor *q = [MTLComputePipelineDescriptor new]; q.computeFunction = [lib newFunctionWithName:@"probe"];
    if (!q.computeFunction) { printf("%s: no function %s\n", v[i], er.description.UTF8String); continue; }
    MTLComputePipelineReflection *r = nil; NSDate *t = [NSDate date];
    id<MTLComputePipelineState> p = [dev newComputePipelineStateWithDescriptor:q options:(MTLPipelineOption)(1 << 2) reflection:&r error:&er];
    if (!p) { printf("%s: %s\n", v[i], er.description.UTF8String); continue; }
    printf("== %s library %lu, compile %.1f s, max threads %lu, threadgroup memory %lu\n", v[i], (unsigned long)b.length, -t.timeIntervalSinceNow, (unsigned long)p.maxTotalThreadsPerThreadgroup, (unsigned long)p.staticThreadgroupMemoryLength);
    SEL s = NSSelectorFromString(@"performanceStatistics");
    if ([r respondsToSelector:s]) printf("%s\n", [((id(*)(id, SEL))objc_msgSend)(r, s) description].UTF8String); else puts("no statistics");
  } } return 0; }
