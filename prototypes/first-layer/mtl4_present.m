#import "mtl4_present.h"
static CAMetalLayer *layer; static id<MTL4CommandQueue> queue; static uint64_t before; static PresentCounts counts;
void l4_present_start(CAMetalLayer *l, id<MTL4CommandQueue> q) { layer = l; queue = q; l.framebufferOnly = NO; [q addResidencySet:l.residencySet]; }
uint64_t l4_present(Context *c, const Present *p) { @autoreleasepool {
	if (before) l4_wait(before, 1000); // the engine's semaphore: one present in the packet at a time
	CGSize size = layer.drawableSize; if (size.width != p->width || size.height != p->height) { layer.drawableSize = CGSizeMake(p->width, p->height); counts.resized++; }
	id<CAMetalDrawable> d = [layer nextDrawable]; if (!d) { counts.noDrawable++; return before; }
	id<MTL4ComputeCommandEncoder> e = l4_compute(c); [e barrierAfterQueueStages:MTLStageAll beforeStages:MTLStageBlit visibilityOptions:MTL4VisibilityOptionDevice];
	[e copyFromTexture:p->texture sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0, 0, 0) sourceSize:MTLSizeMake(p->width, p->height, 1) toTexture:d.texture destinationSlice:0 destinationLevel:0 destinationOrigin:MTLOriginMake(0, 0, 0)];
	List l = l4_close(c); [queue waitForDrawable:d]; before = l4_commit(&l, 1); [queue signalDrawable:d]; if (p->microseconds) [d presentAfterMinimumDuration:p->microseconds / 1e6]; else [d present]; counts.presented++; return before; } }
PresentCounts l4_present_counts(void) { return counts; }
