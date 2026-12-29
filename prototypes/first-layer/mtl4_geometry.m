#import "mtl4_geometry.h"
static NSString *const SRC = @"#include <metal_stdlib>\nusing namespace metal; struct A { uint n, arg, most, words; };\n"
"static uint word(device const uint *p, uint i, uint n) { return i < n ? p[i] : 0; }\n"
"kernel void indices(device const uint *p [[buffer(0)]], device packed_ushort3 *out [[buffer(1)]], constant A &a [[buffer(2)]], uint t [[thread_position_in_grid]]) { if (t >= a.n) return; ushort3 r = 0;\n"
" uint blocks = word(p, 0, a.words) & 0x1ffff, held = word(p, 1, a.words), first = 3 + 4 * blocks; if (t < held && first + t < a.words) { uint tri = p[first + t], b = 3 + 4 * (tri >> 21), base = (word(p, b, a.words) >> 14 & 1) << 16 | (word(p, b + 1, a.words) & 0xffff); uint3 c = uint3(tri, tri >> 7, tri >> 14) & 127; if (a.arg) c = c.zyx;\n"
"  uint3 i; bool ok = true; for (uint k = 0; k < 3; k++) { uint at = base + c[k], w = first + held + at / 2; ok = ok && w < a.words; i[k] = word(p, w, a.words) >> (at & 1) * 16 & 0xffff; } if (ok && all(i < a.most)) r = ushort3(i); } out[t] = r; }\n"
"kernel void positions(device const uint *p [[buffer(0)]], device packed_float3 *out [[buffer(1)]], constant A &a [[buffer(2)]], uint v [[thread_position_in_grid]]) { if (v >= a.n) return; uint at = 8 + v * a.arg, x = word(p, at, a.words), y = word(p, at + 1, a.words), mode = word(p, 3, a.words);\n"
" float3 q = float3(uint3(x >> 8, (y & 0xffff) << 8 | (x & 0xff), y >> 16)), o = as_type<float3>(uint3(word(p, 0, a.words), word(p, 1, a.words), word(p, 2, a.words))), s = as_type<float3>(uint3(word(p, 4, a.words), word(p, 5, a.words), word(p, 6, a.words))); float3 r = q * s; r = r + o; out[v] = mode == 0 ? r.zyx : mode == 1 ? r.yzx : r; }\n";
static id<MTLComputePipelineState> made[2]; static GeometryCounts counts;
BOOL l4_geometry_start(id<MTLDevice> d) { MTLCompileOptions *o = [MTLCompileOptions new]; o.mathMode = MTLMathModeSafe; NSError *e = nil; id<MTLLibrary> l = [d newLibraryWithSource:[@"#pragma METAL fp contract(off)\n" stringByAppendingString:SRC] options:o error:&e]; for (int i = 0; l && i < 2; i++) made[i] = [d newComputePipelineStateWithFunction:[l newFunctionWithName:i ? @"positions" : @"indices"] error:&e]; if (!made[0] || !made[1]) NSLog(@"%@", e); return made[0] && made[1]; }
static void pass(Context *c, int kind, MTLGPUAddress from, NSUInteger readable, unsigned n, unsigned arg, unsigned most, MTLGPUAddress out) {
	if (!n) return; MTLGPUAddress at; uint32_t *a = l4_upload(c, 16, &at); if (!a) return; a[0] = n; a[1] = arg; a[2] = most; a[3] = (uint32_t)MIN(readable / 4, 0xffffffffu);
	id<MTL4ComputeCommandEncoder> e = l4_compute(c); [c->table setAddress:from atIndex:0]; [c->table setAddress:out atIndex:1]; [c->table setAddress:at atIndex:2]; [e setComputePipelineState:made[kind]]; [e dispatchThreadgroups:MTLSizeMake((n + 63) / 64, 1, 1) threadsPerThreadgroup:MTLSizeMake(64, 1, 1)];
}
void l4_decode_indices(Context *c, MTLGPUAddress p, NSUInteger readable, unsigned n, BOOL swap, unsigned vertices, MTLGPUAddress out) { pass(c, 0, p, readable, n, swap, vertices, out); counts.indices++; }
void l4_decode_positions(Context *c, MTLGPUAddress v, NSUInteger readable, unsigned stride, unsigned n, MTLGPUAddress out) { pass(c, 1, v - 32, readable + 32, n, stride / 4, 0, out); counts.positions++; }
GeometryCounts l4_geometry_counts(void) { return counts; }
