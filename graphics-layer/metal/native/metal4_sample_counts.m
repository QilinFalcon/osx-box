#import "metal4_sample_counts.h"

@implementation SeamsSampleCounts

- (nullable instancetype)initWithDevice:(id<MTLDevice>)device {
    if (!(self = [super init])) return nil;
    _buffer = [device newBufferWithLength:GRAPHICS_LAYER_SAMPLE_COUNT_PLACES * sizeof(uint64_t) options:MTLResourceStorageModeShared];
    _residencySet = [device newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:nil];
    if (!_buffer || !_residencySet) return nil;
    _buffer.label = @"seams sample counts";
    [_residencySet addAllocation:_buffer];
    [_residencySet commit];
    return self;
}

@end
