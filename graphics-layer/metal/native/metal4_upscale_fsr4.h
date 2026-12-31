// FSR 4 in place of Metal's scaler, where it is asked for: GRAPHICS_LAYER_FSR4_ROOT names the folder
// ../fsr4-prepare.sh made (the community Metal port of AMD's FSR 4 with its Lite model, third-party/fsr4). The
// network runs on the GPU alone, in the command buffer it is given: nothing of it reaches the Neural Engine, which
// Metal's scaler needs and which fails under the game on M5 Macs (docs/explored.md, "The upscaler").
//
// Built into the library only where the port's sources are there when it is built (build-library.sh); without
// them `graphics_layer_fsr4_encode` says no, and Metal's scaler upscales.
//
// Measured on the M6 with the port's own tool, 1344x756 -> 2560x1440: 2.7 ms of GPU time a frame, against 0.7 ms
// for Metal's scaler.
#pragma once
#import <Metal/Metal.h>
#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// As Metal's scaler is told: the jitter in texels of the input, the motion scale that makes texels of the motion.
typedef struct SeamsFsr4Frame {
    __unsafe_unretained id<MTLTexture> colour, depth, motion, output, exposure;
    uint32_t inputWidth, inputHeight, outputWidth, outputHeight;
    float jitterX, jitterY, motionScaleX, motionScaleY;
    bool depthIsReversed, historyIsDropped, findsTheExposure;
} SeamsFsr4Frame;

// Whether the environment names a folder: FSR 4 is wanted for every upscale it takes.
bool graphics_layer_fsr4_is_asked(void);
// The upscale of `frame` into `commandBuffer`, a Metal 4 command buffer with no encoder open, of the queue `queue`.
// False when nothing was encoded: said once by reason on the error stream, and Metal's scaler is to upscale. The
// history then begins anew with the next frame FSR 4 takes.
bool graphics_layer_fsr4_encode(id commandBuffer, id queue, id<MTLDevice> device, const SeamsFsr4Frame *frame);

#ifdef __cplusplus
}
#endif
