// The test host as what the layer's present draws for (`metal4_present.h`): a texture of its
// own stands for the drawable, or a layer on no screen gives one.
#pragma once
#include "test_host.h"

// Has the present list draw the texture `picture` into the texture `target`, which stands for
// the drawable, in a command buffer of the host's own, and waits for the GPU. Nothing is sent
// for a list that is refused.
SeamsTestRun graphics_layer_test_host_draw_picture(SeamsTestHost *host, uint64_t picture, uint64_t target, SeamsTestList list,
                                          uint32_t timeoutMilliseconds);

typedef struct SeamsTestFrameEnd {
    bool saidShown;          // `graphics_layer_metal4_show_frame` gave the number of a commit
    bool ranInTime;          // of a frame that was shown: the queue ran its commit in the time
    bool gpuReportedAnError; // the queue or the screen has an error of a commit
} SeamsTestFrameEnd;

// Shows the texture `picture` with `list` on a layer on no screen whose drawables are as large
// as the picture, on a queue of the layer's (metal4_queue.h) made for the host, and waits for
// the commit of a frame that was shown, no longer than the timeout; after a frame that did not
// run in time the host is not used again. `results` are GRAPHICS_LAYER_PRESENT_WORD_COUNT result words.
SeamsTestFrameEnd graphics_layer_test_host_show_frame(SeamsTestHost *host, uint64_t picture, SeamsTestList list, uint64_t *results,
                                             uint32_t timeoutMilliseconds);
