// Metal 4: may a committed command buffer be begun again at once, with another allocator, while the GPU still runs the first use? clang -fobjc-arc -framework Metal -framework Foundation. Fills three parts of a buffer from ONE command buffer object committed three times; bounded work (64 MiB fills).
#import <Metal/Metal.h>
int main(void) { @autoreleasepool {
	id<MTLDevice> d = MTLCreateSystemDefaultDevice(); NSUInteger P = 64 << 20; enum { N = 3 };
	id<MTLBuffer> b = [d newBufferWithLength:N * P options:MTLResourceStorageModeShared];
	id<MTL4CommandQueue> q = [d newMTL4CommandQueue]; id<MTLSharedEvent> e = [d newSharedEvent];
	MTLResidencySetDescriptor *rd = [MTLResidencySetDescriptor new]; id<MTLResidencySet> r = [d newResidencySetWithDescriptor:rd error:nil]; [r addAllocation:b]; [r commit]; [q addResidencySet:r];
	id<MTL4CommandBuffer> c = [d newCommandBuffer]; id<MTL4CommandAllocator> a[N]; __block int errors = 0; uint64_t doneAtBegin[N];
	for (int i = 0; i < N; i++) {
		a[i] = [d newCommandAllocator]; doneAtBegin[i] = e.signaledValue; [c beginCommandBufferWithAllocator:a[i]];
		id<MTL4ComputeCommandEncoder> x = [c computeCommandEncoder]; [x fillBuffer:b range:NSMakeRange(i * P, P) value:(uint8_t)(i + 1)]; [x endEncoding]; [c endCommandBuffer];
		MTL4CommitOptions *o = [MTL4CommitOptions new]; [o addFeedbackHandler:^(id<MTL4CommitFeedback> f) { if (f.error) { errors++; NSLog(@"%@", f.error); } }];
		[q commit:&c count:1 options:o]; [q signalEvent:e value:i + 1];
	}
	BOOL ok = [e waitUntilSignaledValue:N timeoutMS:5000]; usleep(200000); int bad = 0; const uint8_t *p = b.contents;
	for (int i = 0; i < N; i++) for (NSUInteger j = 0; j < P; j += 4096) bad += p[i * P + j] != i + 1;
	printf("finished %d, errors %d, wrong bytes %d; GPU uses done when begun again: %llu, %llu (less than 1, 2 = still running)\n", ok, errors, bad, doneAtBegin[1], doneAtBegin[2]); return !ok || errors || bad;
} }
