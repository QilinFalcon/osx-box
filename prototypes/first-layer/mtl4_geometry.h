// The console's packed ray geometry on Metal 4 (SGA-LAYER-SPEC.md section 73): index format 53 to 16-bit indices, vertex format 16 to packed float3, in compute before the structure builds that read them.
#pragma once
#import "mtl4_rays.h"
typedef struct { unsigned indices, positions; } GeometryCounts; // passes recorded
BOOL l4_geometry_start(id<MTLDevice> d);
void l4_decode_indices(Context *c, MTLGPUAddress packed, NSUInteger readable, unsigned triangles, BOOL swap, unsigned vertices, MTLGPUAddress out); // out: 6 bytes a triangle. swap = stride bit 15: corners 0 and 2 change places. A triangle past the buffer, or naming a vertex the geometry does not have, becomes 0 0 0
void l4_decode_positions(Context *c, MTLGPUAddress vertices, NSUInteger readable, unsigned stride, unsigned count, MTLGPUAddress out); // vertices: the title's address, the 32-byte header lies before it. out: 12 bytes a vertex
GeometryCounts l4_geometry_counts(void); // l4_rays_build waits for all dispatches before it, so no barrier of its own is needed for them
