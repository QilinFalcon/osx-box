// Whole frames as documents Xcode and gpudebug read, on request while the game runs, and names
// for the pieces of a commit in them.
//
// With GRAPHICS_LAYER_METAL_CAPTURE naming a folder and MTL_CAPTURE_ENABLED=1 (Metal asks for that), a
// file `now` in the folder asks for the next frame. It is taken away when read, and the frame is
// `frame-<time>.gputrace` beside it. With a place of the game in the file (hex, an offset in its image),
// it is the one commit with a piece from there: Metal copies the memory of all buffers again for each
// commit it captures, and a whole frame of play does not fit into 32 GB. Without
// GRAPHICS_LAYER_METAL_CAPTURE nothing here does anything.
#pragma once
#import <Metal/Metal.h>

NS_ASSUME_NONNULL_BEGIN

// Whether the run was started with a folder for captures.
BOOL graphics_layer_metal4_captures_are_asked_for(void);

// Between two frames: ends the capture of the frame before, begins one that is asked for. By the
// one thread that commits, with nothing committed meanwhile.
void graphics_layer_metal4_capture_between_frames(id<MTLDevice> device);

// In front of a commit, for the place of each of its pieces: YES where its capture has begun, which
// `graphics_layer_metal4_end_a_capture` ends behind it.
BOOL graphics_layer_metal4_capture_a_commit_with(id<MTLDevice> device, uint64_t place);
void graphics_layer_metal4_end_a_capture(void);

// Around one piece of a commit; `place` is where the game asked for it, as an offset in its image.
void graphics_layer_metal4_name_a_piece(id<MTL4CommandBuffer> commandBuffer, NSString *kind, uint64_t place);
void graphics_layer_metal4_end_of_a_named_piece(id<MTL4CommandBuffer> commandBuffer);

NS_ASSUME_NONNULL_END
