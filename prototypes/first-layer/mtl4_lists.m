#import "mtl4_lists.h"
#import <os/lock.h>
enum { BLOCK = 256 << 10, BATCH = 256, POOL = 1024 };
struct Block { id<MTLBuffer> __strong memory; id<MTL4CommandAllocator> __strong allocator; NSUInteger left; uint64_t busy; unsigned open; Block *next; };
static id<MTLDevice> device; static id<MTL4CommandQueue> queue; static id<MTLSharedEvent> event; static id<MTLResidencySet> residency;
static os_unfair_lock lock = OS_UNFAIR_LOCK_INIT; // pools only: taken when a list or a block changes hands, not per command
static id<MTL4CommandBuffer> __strong freeBuffers[POOL]; static unsigned nFree; static NSMutableArray *owned; static Block *blocks; static uint64_t value; static unsigned limit; static Counts counts;
static NSMutableArray<id<MTLAllocation>> *passing; static BOOL strict;
void l4_residency(id<MTLAllocation> a) { os_unfair_lock_lock(&lock); [residency addAllocation:a]; [residency commit]; [passing addObject:a]; os_unfair_lock_unlock(&lock); }
// The set keeps what is in it alive: without this every scene ever used stays in GPU memory. Only when the GPU is done with them.
void l4_scope(void) { os_unfair_lock_lock(&lock); for (id<MTLAllocation> a in passing) [residency removeAllocation:a]; [residency commit]; passing = [NSMutableArray new]; os_unfair_lock_unlock(&lock); }
void l4_strict(void) { strict = YES; }
void l4_start(id<MTLDevice> d, id<MTL4CommandQueue> q, unsigned blockLimit) {
	device = d; queue = q; limit = blockLimit; event = [d newSharedEvent]; owned = [NSMutableArray new];
	residency = [d newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:nil]; [q addResidencySet:residency];
}
void l4_context(Context *c) { memset((void *)c, 0, sizeof *c); MTL4ArgumentTableDescriptor *t = [MTL4ArgumentTableDescriptor new]; t.maxBufferBindCount = 8; c->table = [device newArgumentTableWithDescriptor:t error:nil]; }
// A block the GPU is done with, or a new one while under the limit; else wait for the oldest.
static Block *take(void) {
	for (;;) {
		uint64_t done = event.signaledValue, oldest = UINT64_MAX;
		os_unfair_lock_lock(&lock);
		for (Block *b = blocks; b; b = b->next) if (!b->open) { if (b->busy <= done) { b->open = 1; os_unfair_lock_unlock(&lock); [b->allocator reset]; b->left = BLOCK; return b; } if (b->busy < oldest) oldest = b->busy; }
		// Every block is held by a list that is not committed: waiting would never end (the engine finishes its own context here, section 56). So go over the limit.
		BOOL stuck = oldest == UINT64_MAX, more = counts.blocks < limit || stuck; if (more) { counts.over += counts.blocks >= limit; counts.blocks++; } else counts.waits++;
		os_unfair_lock_unlock(&lock);
		if (more) { Block *b = calloc(1, sizeof *b); b->memory = [device newBufferWithLength:BLOCK options:MTLResourceStorageModeShared]; b->allocator = [device newCommandAllocator]; b->left = BLOCK; b->open = 1; os_unfair_lock_lock(&lock); [residency addAllocation:b->memory]; [residency commit]; os_unfair_lock_unlock(&lock);
			os_unfair_lock_lock(&lock); b->next = blocks; blocks = b; os_unfair_lock_unlock(&lock); return b; }
		[event waitUntilSignaledValue:oldest timeoutMS:100];
	}
}
static void use(Context *c, Block *b) { for (unsigned i = 0; i < c->list.n; i++) if (c->list.used[i] == b) return; if (c->list.n == 8) abort(); os_unfair_lock_lock(&lock); b->open++; os_unfair_lock_unlock(&lock); c->list.used[c->list.n++] = b; }
static void drop(Block *b) { os_unfair_lock_lock(&lock); b->open--; os_unfair_lock_unlock(&lock); }
static void change(Context *c) { Block *b = take(); if (c->block) drop(c->block); c->block = b; }
void l4_open(Context *c) {
	if (c->buffer) return;
	if (!c->block) change(c);
	os_unfair_lock_lock(&lock); id<MTL4CommandBuffer> b = nFree ? freeBuffers[--nFree] : nil; if (!b) { b = [device newCommandBuffer]; [owned addObject:b]; counts.buffers++; } counts.lists++; os_unfair_lock_unlock(&lock);
	c->buffer = b; c->list.n = 0; use(c, c->block); [b beginCommandBufferWithAllocator:c->block->allocator];
}
// Filled from the end towards the start, like the engine's.
void *l4_upload(Context *c, NSUInteger size, MTLGPUAddress *at) {
	l4_open(c); if (size > BLOCK) return NULL; NSUInteger to = c->block->left >= size ? (c->block->left - size) & ~(NSUInteger)255 : NSNotFound;
	if (to == NSNotFound) { change(c); to = (BLOCK - size) & ~(NSUInteger)255; } // the open list keeps its allocator; the next list starts with the new one
	use(c, c->block); c->block->left = to; *at = c->block->memory.gpuAddress + to; return (char *)c->block->memory.contents + to;
}
id<MTL4ComputeCommandEncoder> l4_compute(Context *c) { l4_open(c); if (c->end_render) c->end_render(c->render); if (!c->compute) { c->compute = [c->buffer computeCommandEncoder]; [c->compute setArgumentTable:c->table]; } return c->compute; }
List l4_close(Context *c) {
	if (c->end_render) c->end_render(c->render); // may open a list: clears that no draw followed
	List l = c->list; l.buffer = c->buffer; if (!c->buffer) { l.n = 0; return l; }
	[c->compute endEncoding]; c->compute = nil; [c->buffer endCommandBuffer]; c->buffer = nil; c->list.n = 0;
	// An allocator serves one open command buffer at a time and the block may be shared by following lists of this context only, so nothing else can hold it.
	return l;
}
static double gpu; static unsigned feedbacks;
uint64_t l4_commit(List *l, unsigned n) {
	id<MTL4CommandBuffer> __unsafe_unretained batch[BATCH]; unsigned at = 0;
	while (at < n) { unsigned k = 0; while (at < n && k < BATCH) { if (l[at].buffer) batch[k++] = l[at].buffer; at++; } if (k) { MTL4CommitOptions *o = [MTL4CommitOptions new]; [o addFeedbackHandler:^(id<MTL4CommitFeedback> f) { if (f.error) { NSLog(@"commit: %@", f.error); if (strict) { fprintf(stderr, "stopped at the first GPU error\n"); _exit(3); } os_unfair_lock_lock(&lock); counts.errors++; os_unfair_lock_unlock(&lock); } os_unfair_lock_lock(&lock); gpu += (f.GPUEndTime - f.GPUStartTime) * 1e3; feedbacks++; os_unfair_lock_unlock(&lock); }]; [queue commit:batch count:k options:o]; counts.commits++; } }
	uint64_t v = ++value;
	os_unfair_lock_lock(&lock);
	for (unsigned i = 0; i < n; i++) { for (unsigned j = 0; j < l[i].n; j++) { Block *b = l[i].used[j]; b->busy = v; b->open--; } if (l[i].buffer) { if (nFree == POOL) abort(); freeBuffers[nFree++] = l[i].buffer; } l[i].buffer = nil; l[i].n = 0; }
	os_unfair_lock_unlock(&lock);
	[queue signalEvent:event value:v]; return v;
}
BOOL l4_wait(uint64_t v, unsigned ms) { BOOL done = [event waitUntilSignaledValue:v timeoutMS:ms]; if (!done && strict) { fprintf(stderr, "stopped: the GPU did not finish in %u ms\n", ms); _exit(3); } return done; }
Counts l4_counts(void) { return counts; }
double l4_gpu_ms(void) { for (;;) { os_unfair_lock_lock(&lock); double t = gpu; BOOL all = feedbacks == counts.commits; os_unfair_lock_unlock(&lock); if (all) return t; usleep(50); } }
