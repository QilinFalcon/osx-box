#import "mtl4_rays.h"
static RayCounts counts; // written by the async context's thread only (section 65)
enum { A = MTLStageAccelerationStructure };
static void order(id<MTL4ComputeCommandEncoder> e) { [e barrierAfterEncoderStages:A beforeEncoderStages:A visibilityOptions:MTL4VisibilityOptionDevice]; }
BOOL l4_rays_build(Context *c, const RayJob *j, unsigned n, MTLGPUAddress scratch, NSUInteger bytes) {
	NSUInteger used = 0; unsigned sizes = 0; if (!n) return YES;
	for (unsigned i = 0; i < n; i++) if (j[i].scratch > bytes) { counts.refused++; return NO; } // the engine would overrun for a top level and never end for a bottom level: say so instead
	id<MTL4ComputeCommandEncoder> e = l4_compute(c); [e barrierAfterQueueStages:MTLStageDispatch | MTLStageBlit | A beforeStages:A visibilityOptions:MTL4VisibilityOptionDevice]; order(e);
	for (unsigned i = 0; i < n; i++) {
		NSUInteger need = (j[i].scratch + 255) & ~(NSUInteger)255; if (used && used + j[i].scratch > bytes) { order(e); used = 0; counts.restarts++; }
		MTL4BufferRange at = MTL4BufferRangeMake(scratch + used, j[i].scratch); used += need;
		if (j[i].update) { [e refitAccelerationStructure:j[i].structure descriptor:j[i].descriptor destination:nil scratchBuffer:at options:MTLAccelerationStructureRefitOptionVertexData]; counts.updates++; }
		else { [e buildAccelerationStructure:j[i].structure descriptor:j[i].descriptor scratchBuffer:at]; counts.builds++; sizes += j[i].size != 0; }
	}
	if (sizes) { order(e); for (unsigned i = 0; i < n; i++) if (j[i].size && !j[i].update) { [e writeCompactedAccelerationStructureSize:j[i].structure toBuffer:MTL4BufferRangeMake(j[i].size, 8)]; counts.sizes++; } }
	return YES;
}
void l4_rays_compact(Context *c, id<MTLAccelerationStructure> __unsafe_unretained const *from, id<MTLAccelerationStructure> __unsafe_unretained const *to, unsigned n) {
	if (!n) return; id<MTL4ComputeCommandEncoder> e = l4_compute(c); [e barrierAfterQueueStages:A beforeStages:A visibilityOptions:MTL4VisibilityOptionDevice]; order(e); for (unsigned i = 0; i < n; i++) { [e copyAndCompactAccelerationStructure:from[i] toAccelerationStructure:to[i]]; counts.copies++; }
}
void l4_rays_ready(Context *c, MTLStages before) { id<MTL4ComputeCommandEncoder> e = l4_compute(c); [e barrierAfterEncoderStages:A beforeEncoderStages:MTLStageDispatch | A visibilityOptions:MTL4VisibilityOptionDevice]; [e barrierAfterStages:A beforeQueueStages:before visibilityOptions:MTL4VisibilityOptionDevice]; }
RayCounts l4_rays_counts(void) { return counts; }
