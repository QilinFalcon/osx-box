// The counts of samples the passes of the layer write: one buffer of 64-bit counts, one place
// a count, which a pass list names by GRAPHICS_LAYER_COMMAND_COUNT_SAMPLES (metal4_pass_encoder.h).
//
// Metal writes the counts of a pass when its command buffer runs, added to what each place
// holds (MTLVisibilityResultTypeAccumulate): a pass leaves alone every place it does not name,
// so passes of many command buffers count into the one buffer. Who gives out the places puts
// zero at a place before its first use and reads it when the command buffer has finished; the
// memory is shared with the CPU for that.
//
// Made once for a device by the host and handed to the pass encoder with the host's other
// services (SeamsPassHost.sampleCounts).
#pragma once
#import <Metal/Metal.h>

NS_ASSUME_NONNULL_BEGIN

// How many places the buffer has: 64 KiB. The same number as `SAMPLE_COUNT_PLACES` of
// src/render_pass.rs, where the reason for it stands.
enum { GRAPHICS_LAYER_SAMPLE_COUNT_PLACES = 8192 };

@interface SeamsSampleCounts : NSObject
// Nil if the device gives no buffer.
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device;
// What a pass that counts is opened with. Its contents are the counts by place.
@property(nonatomic, readonly) id<MTLBuffer> buffer;
// Holds the buffer: every command buffer with a pass that counts uses it.
@property(nonatomic, readonly) id<MTLResidencySet> residencySet;
@end

NS_ASSUME_NONNULL_END
