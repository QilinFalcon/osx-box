// The panel of figures over the game's picture: drawn on the CPU into texels, in the system's
// font. Knows nothing of where its figures come from.
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

enum { GRAPHICS_LAYER_PANEL_FRAME_TIMES = 90 };

typedef struct SeamsFigures {
    // Frames of the game's, and made frames shown between them, each a second.
    double framesASecond, madeFramesASecond;
    // The GPU's work for a frame, and the part of the time it had work, 0 to 1.
    double gpuMillisecondsAFrame, gpuBusy;
    // Cores the process kept busy.
    double cpuCores;
    double memoryGigabytes;
    // Of one frame.
    uint64_t draws, triangles, renderPasses, computePasses;
    // The row stands while `pipelinesAsked` is not 0.
    uint64_t pipelinesMade, pipelinesAsked;
    // Milliseconds between the game's frames, the oldest first.
    float frameTimes[GRAPHICS_LAYER_PANEL_FRAME_TIMES];
    uint32_t frameTimeCount;
} SeamsFigures;

typedef struct SeamsPanelSize {
    uint32_t width, height;
} SeamsPanelSize;

// `scale`: texels a point.
SeamsPanelSize graphics_layer_metal4_panel_size(const SeamsFigures *figures, double scale);
// `texels` holds width x height of BGRA of 8 bits, colours multiplied by alpha.
void graphics_layer_metal4_draw_panel(uint8_t *texels, SeamsPanelSize size, const SeamsFigures *figures, double scale);
