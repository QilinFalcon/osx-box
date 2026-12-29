// Ray structures of sga on Metal 4 (SGA-LAYER-SPEC.md sections 53, 67): the three calls of the engine's builder, build, copy (compact) and update in place.
// Rules taken from the engine: scratch space is one range handed out by a running sum, rounded up to 256; when it is used up, one barrier and start again; compacted sizes are 8 bytes each, written at the end of the call; top levels are built in a call of their own, after the bottom levels.
#pragma once
#import "mtl4_compute.h"
typedef struct { id<MTLAccelerationStructure> __unsafe_unretained structure; MTL4AccelerationStructureDescriptor *__unsafe_unretained descriptor; NSUInteger scratch; BOOL update; MTLGPUAddress size; } RayJob; // size: where the compacted size goes, 0 = not asked
typedef struct { unsigned builds, updates, copies, sizes, restarts, refused; } RayCounts;
BOOL l4_rays_build(Context *c, const RayJob *jobs, unsigned n, MTLGPUAddress scratch, NSUInteger bytes);
void l4_rays_compact(Context *c, id<MTLAccelerationStructure> __unsafe_unretained const *from, id<MTLAccelerationStructure> __unsafe_unretained const *to, unsigned n);
void l4_rays_ready(Context *c, MTLStages before); // the engine's closing barrier: structures built here may be traced by these stages of anything later in the queue
RayCounts l4_rays_counts(void);
