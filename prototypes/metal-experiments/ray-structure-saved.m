// ray-structure-saved.m <file> save|load: a bottom level kept as bytes by the driver's own calls, which no header names.
// save: build, compact, serialise, write the file with what the rays hit. load, in a new process: read, deserialise, trace the
// same 65,536 rays, compare every hit; and beside it the time of a build of the same mesh. Each step waits for the one before.
#import <Metal/Metal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
@protocol Hidden
- (void)serializePrimitiveAccelerationStructure:(id)s toBuffer:(MTL4BufferRange)b;
- (void)deserializePrimitiveAccelerationStructure:(id)s fromBuffer:(MTL4BufferRange)b;
- (void)writeSerializedAccelerationStructureSize:(id)s toBuffer:(MTL4BufferRange)b;
- (void)writeDeserializedAccelerationStructureSize:(MTL4BufferRange)from toBuffer:(MTL4BufferRange)b;
@end
typedef id<MTL4ComputeCommandEncoder> E;
static id<MTLDevice> device; static id<MTL4CommandQueue> queue; static id<MTL4CommandAllocator> allocator; static id<MTLResidencySet> set;
static double run(const char *what, void (^work)(E)) {
    [set commit]; [allocator reset]; id<MTL4CommandBuffer> list = [device newCommandBuffer]; [list beginCommandBufferWithAllocator:allocator]; [list useResidencySet:set];
    E e = [list computeCommandEncoder]; work(e); [e endEncoding]; [list endCommandBuffer]; __block double s = -1; __block NSError *bad = nil; dispatch_semaphore_t done = dispatch_semaphore_create(0);
    MTL4CommitOptions *o = [MTL4CommitOptions new]; [o addFeedbackHandler:^(id<MTL4CommitFeedback> f) { s = f.GPUEndTime - f.GPUStartTime; bad = f.error; dispatch_semaphore_signal(done); }];
    [queue commit:&list count:1 options:o]; if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 5 * NSEC_PER_SEC))) { printf("%s: no answer in 5 s, stopped\n", what); exit(1); }
    if (bad) { printf("%s: GPU error, stopped: %s\n", what, bad.localizedDescription.UTF8String); exit(1); } return s * 1e3; }
static id<MTLBuffer> buffer(NSUInteger n) { id<MTLBuffer> b = [device newBufferWithLength:n options:0]; memset(b.contents, 0, n); [set addAllocation:b]; return b; }
#define ALL(b) MTL4BufferRangeMake((b).gpuAddress, (b).length)
static id<MTLAccelerationStructure> structure(NSUInteger n) { id<MTLAccelerationStructure> s = [device newAccelerationStructureWithSize:n]; [set addAllocation:s]; return s; }
static NSString *const source = @"#include <metal_stdlib>\nusing namespace metal; using namespace raytracing; struct Hit { uint primitive; float distance; };\n"
    "kernel void rays(primitive_acceleration_structure s [[buffer(0)]], device Hit *out [[buffer(1)]], constant float &side [[buffer(2)]], uint i [[thread_position_in_grid]]) {\n"
    " float2 at = (float2(i % 256, i / 256) + 0.37) / 256 * side * 1.1; ray r(float3(at.x, 5, at.y), normalize(float3(0.1, -1, 0.07)), 0, 50); intersector<triangle_data> n; auto h = n.intersect(r, s);\n"
    " out[i] = Hit{h.type == intersection_type::none ? 0xffffffffu : h.primitive_id, h.type == intersection_type::none ? 0 : h.distance}; }";
static id<MTLComputePipelineState> pipeline; static id<MTL4ArgumentTable> table;
static NSData *trace(id<MTLAccelerationStructure> s, float side, double *ms) { id<MTLBuffer> hits = buffer(65536 * 8), one = buffer(16); *(float *)one.contents = side; [table setResource:s.gpuResourceID atBufferIndex:0]; [table setAddress:hits.gpuAddress atIndex:1]; [table setAddress:one.gpuAddress atIndex:2];
    *ms = run("trace", ^(E e) { [e setComputePipelineState:pipeline]; [e setArgumentTable:table]; [e dispatchThreads:MTLSizeMake(65536, 1, 1) threadsPerThreadgroup:MTLSizeMake(64, 1, 1)]; }); return [NSData dataWithBytes:hits.contents length:hits.length]; }
int main(int argc, char **argv) { @autoreleasepool { BOOL save = !strcmp(argv[2], "save"); device = MTLCreateSystemDefaultDevice(); queue = [device newMTL4CommandQueue]; allocator = [device newCommandAllocator]; set = [device newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:nil]; NSError *error = nil;
    id<MTLLibrary> library = [device newLibraryWithSource:source options:nil error:&error]; pipeline = library ? [device newComputePipelineStateWithFunction:[library newFunctionWithName:@"rays"] error:&error] : nil; if (!pipeline) { puts(error.localizedDescription.UTF8String); return 1; }
    MTL4ArgumentTableDescriptor *td = [MTL4ArgumentTableDescriptor new]; td.maxBufferBindCount = 3; table = [device newArgumentTableWithDescriptor:td error:nil];
    for (int side = 16; side <= 256; side *= 4) { int triangles = side * side * 2; id<MTLBuffer> v = buffer(triangles * 36); float *p = v.contents; srand(7); float *h = malloc((side + 1) * (side + 1) * 4); for (int i = 0; i < (side + 1) * (side + 1); i++) h[i] = rand() / (float)RAND_MAX;
        for (int y = 0; y < side; y++) for (int x = 0; x < side; x++) { int c[6][2] = {{x, y}, {x + 1, y}, {x, y + 1}, {x + 1, y}, {x + 1, y + 1}, {x, y + 1}}; for (int k = 0; k < 6; k++) { *p++ = c[k][0]; *p++ = h[c[k][1] * (side + 1) + c[k][0]]; *p++ = c[k][1]; } } free(h);
        MTL4AccelerationStructureTriangleGeometryDescriptor *g = [MTL4AccelerationStructureTriangleGeometryDescriptor new]; g.vertexBuffer = ALL(v); g.vertexStride = 12; g.vertexFormat = MTLAttributeFormatFloat3; g.triangleCount = triangles; g.opaque = YES; MTL4PrimitiveAccelerationStructureDescriptor *d = [MTL4PrimitiveAccelerationStructureDescriptor new]; d.geometryDescriptors = @[ g ];
        MTLAccelerationStructureSizes z = [device accelerationStructureSizesWithDescriptor:d]; id<MTLAccelerationStructure> built = structure(z.accelerationStructureSize); id<MTLBuffer> scratch = buffer(z.buildScratchBufferSize + 256), size = buffer(256); uint64_t *w = size.contents;
        double build = 1e9; for (int i = 0; i < 5; i++) build = MIN(build, run("build", ^(E e) { [e buildAccelerationStructure:built descriptor:d scratchBuffer:ALL(scratch)]; }));
        NSString *file = [NSString stringWithFormat:@"%s-%d", argv[1], triangles]; double t0;
        if (save) { run("compacted size", ^(E e) { [e writeCompactedAccelerationStructureSize:built toBuffer:MTL4BufferRangeMake(size.gpuAddress, 8)]; }); uint64_t small = w[0]; id<MTLAccelerationStructure> compact = structure(small); run("compact", ^(E e) { [e copyAndCompactAccelerationStructure:built toAccelerationStructure:compact]; });
            memset(w, 0, 256); run("size", ^(E e) { [(id<Hidden>)e writeSerializedAccelerationStructureSize:compact toBuffer:ALL(size)]; }); uint64_t n = w[0]; printf("%6d triangles: built %lu, compacted %llu, kept %llu (words %llx %llx)", triangles, (unsigned long)z.accelerationStructureSize, small, n, w[0], w[1]);
            if (!n || n > 1 << 28) { puts(" no use"); return 1; } id<MTLBuffer> bytes = buffer(n + 4096); memset((char *)bytes.contents + n, 0x5a, 4096); double ms = run("serialise", ^(E e) { [(id<Hidden>)e serializePrimitiveAccelerationStructure:compact toBuffer:MTL4BufferRangeMake(bytes.gpuAddress, n)]; });
            int over = 0; for (int i = 0; i < 4096; i++) over += ((unsigned char *)bytes.contents)[n + i] != 0x5a; NSData *a = trace(built, side, &t0), *b = trace(compact, side, &t0); printf(", saved in %.2f ms, bytes past the end %d, compact traces as built: %s\n", ms, over, [a isEqual:b] ? "yes" : "no");
            [[NSData dataWithBytes:bytes.contents length:n] writeToFile:file atomically:YES]; [a writeToFile:[file stringByAppendingString:@".hits"] atomically:YES]; }
        else { NSData *kept = [NSData dataWithContentsOfFile:file], *was = [NSData dataWithContentsOfFile:[file stringByAppendingString:@".hits"]]; if (!kept || !was) { puts("no file"); return 1; } id<MTLBuffer> bytes = buffer(kept.length); memcpy(bytes.contents, kept.bytes, kept.length);
            run("size", ^(E e) { [(id<Hidden>)e writeDeserializedAccelerationStructureSize:ALL(bytes) toBuffer:ALL(size)]; }); uint64_t n = w[0]; printf("%6d triangles: kept %lu, takes %llu", triangles, (unsigned long)kept.length, n); if (!n || n > 1 << 28) { puts(" no use"); return 1; }
            id<MTLAccelerationStructure> loaded = structure(n); double load = 1e9; for (int i = 0; i < 5; i++) load = MIN(load, run("deserialise", ^(E e) { [(id<Hidden>)e deserializePrimitiveAccelerationStructure:loaded fromBuffer:ALL(bytes)]; }));
            double tl, tb; NSData *now = trace(loaded, side, &tl), *fresh = trace(built, side, &tb); now = trace(loaded, side, &tl); fresh = trace(built, side, &tb); const uint32_t *A = now.bytes, *B = was.bytes; int unlike = 0, hit = 0; for (int i = 0; i < 65536; i++) { unlike += memcmp(A + i * 2, B + i * 2, 8) != 0; hit += B[i * 2] != ~0u; }
            printf(", load %.3f ms against build %.3f; rays unlike those before saving %d of 65536 (%d hit), like a fresh build: %s; trace %.3f against %.3f ms\n", load, build, unlike, hit, [now isEqual:fresh] ? "yes" : "no", tl, tb); } } } return 0; }
