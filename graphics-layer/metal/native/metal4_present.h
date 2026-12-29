// The picture of a frame shown in the window: drawn by a list of ours, a present list, in a
// command buffer of the layer's queue (metal4_queue.h), committed in its order, into a picture
// as large as the drawable, which goes to the screen from there (metal4_screen.h). That picture
// is what "the drawable" means in this file.
//
// A present list is a list that is a whole render pass (metal4_pass_encoder.h) on one colour
// target. It names three things of the frame it is encoded for by handles of its own: the
// picture, the drawable's texture, and the pipeline that draws the one into the other, which
// is made here (metal4_picture_program.h).
//
// Where the picture lies in the drawable is decided when the list is encoded, from the two
// textures (`graphics_layer_metal4_place_of_the_picture`): the picture keeps its shape, as large as the
// drawable takes it, in the middle. A present list sets neither a viewport nor a scissor
// rectangle; it clears the drawable, which is what lies around the picture. The game asks for
// its picture on the whole display; our display is a window of any shape.
//
// The game's interface comes in a picture of its own and is laid over the picture at the end of
// the same pass, as the console's display lays its planes.
//
// A frame is one commit. With frames in between (metal4_frames_between.h) the command buffer
// draws two: the made frame, shown first, and the picture.
//
// What is lent: the layer of the window, whose drawables the pictures end in.
#pragma once
#import <QuartzCore/CAMetalLayer.h>
#import <stdatomic.h>
#import "metal4_frames_between.h"
#import "metal4_overlay.h"
#import "metal4_pass_encoder.h"
#import "metal4_picture_program.h"
#import "metal4_screen.h"

NS_ASSUME_NONNULL_BEGIN

// What a present list names its textures and its pipeline by.
enum {
    GRAPHICS_LAYER_PRESENT_PICTURE = 1,
    GRAPHICS_LAYER_PRESENT_DRAWABLE = 2,
    GRAPHICS_LAYER_PRESENT_PIPELINE = 3,
};

// The result words: counts that only grow. They belong to the caller and live as long as the
// process; src/present.rs reads them (a test there compares the numbers). How a commit ended
// the queue says.
enum {
    // Frames committed and handed to the screen.
    GRAPHICS_LAYER_PRESENT_SHOWN = 0,
    // Frames not shown, and nothing was committed: the list is not sound or no present list;
    // no pipeline was made for the drawable's format; the queue gave no command buffer; the
    // layer has no size or the screen no free pictures. A frame that was committed and that no
    // drawable came for counts there too.
    GRAPHICS_LAYER_PRESENT_LIST_REFUSED = 1,
    GRAPHICS_LAYER_PRESENT_NO_DRAWABLE = 2,
    GRAPHICS_LAYER_PRESENT_NO_PIPELINE = 3,
    GRAPHICS_LAYER_PRESENT_NO_COMMAND_BUFFER = 4,
    // Made frames shown in front of their picture, and made frames not shown: no drawable
    // came, or the next frame was finished already.
    GRAPHICS_LAYER_PRESENT_BETWEEN_SHOWN = 5,
    GRAPHICS_LAYER_PRESENT_BETWEEN_NOT_SHOWN = 6,
    // The words of metal4_frames_between.h follow.
    GRAPHICS_LAYER_PRESENT_WORDS_OF_THE_FRAMES_BETWEEN = 7,
    GRAPHICS_LAYER_PRESENT_WORD_COUNT = 14,
};
_Static_assert(GRAPHICS_LAYER_PRESENT_WORD_COUNT == GRAPHICS_LAYER_PRESENT_WORDS_OF_THE_FRAMES_BETWEEN + GRAPHICS_LAYER_BETWEEN_RESULT_WORD_COUNT,
               "the words of the frames between end the words");

// A part of a drawable, in pixels from its top left corner.
typedef struct SeamsPlaceOfThePicture {
    uint32_t x, y, width, height;
} SeamsPlaceOfThePicture;

// Where a picture of this size lies in a drawable of this size: of the picture's shape, as
// wide or as high as the drawable and no larger than it, in the middle; a part of a pixel is
// left out, and a side is one pixel at least. The sizes are not zero.
SeamsPlaceOfThePicture graphics_layer_metal4_place_of_the_picture(uint32_t pictureWidth, uint32_t pictureHeight, uint32_t drawableWidth,
                                                         uint32_t drawableHeight);

// The pipelines and the argument tables of the frames shown. One user at a time.
@interface SeamsPresenter : NSObject
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device;
@end

// Draws `picture` into `target` as the list says: opens the pass of the list in
// `commandBuffer`, encodes it and ends it. False if the list is not sound or no present list,
// or no pipeline is made for the target's format: then nothing was encoded.
bool graphics_layer_metal4_draw_picture(SeamsPresenter *presenter, id<MTL4CommandBuffer> commandBuffer, const uint64_t *words, size_t wordCount,
                               id<MTLTexture> picture, SeamsColours colours, id<MTLTexture> target);

// One frame to show. Everything must stay alive until the call returns.
typedef struct SeamsFrameToShow {
    // The window's layer, and who shows pictures on it.
    __unsafe_unretained CAMetalLayer *layer;
    SeamsScreen *__unsafe_unretained screen;
    // Resident on the queue.
    __unsafe_unretained id<MTLTexture> picture;
    // The picture is encoded for BT.2100 PQ, not for sRGB.
    bool pictureIsPQ;
    // Who makes the frames in between; nil where none are made.
    SeamsFramesBetween *__unsafe_unretained _Nullable framesBetween;
    // The game's interface, resident on the queue: sRGB, multiplied by its alpha, laid over the
    // whole picture and over a made frame; nil: nothing.
    __unsafe_unretained id<MTLTexture> _Nullable interface;
    // What the layer lays over the frame and over a made frame (metal4_overlay.h); nil: nothing.
    SeamsOverlay *__unsafe_unretained _Nullable overlay;
    // For the overlay.
    SeamsSaidOfAFrame said;
} SeamsFrameToShow;

// Shows the picture of `frame`, drawn by `words`, behind everything committed to `queue` so
// far: one commit. Its number; 0, counted by reason, if the frame is not shown, and then
// nothing was committed.
uint64_t graphics_layer_metal4_show_frame(SeamsPresenter *presenter, SeamsQueue *queue, const SeamsFrameToShow *frame, const uint64_t *words,
                                 size_t wordCount, _Atomic(uint64_t) *results);

NS_ASSUME_NONNULL_END
