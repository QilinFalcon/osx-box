#import "metal4_upscale_fsr4.h"
#include "fsr411_runtime.h"
#include <memory>
#include <mutex>
#include <string>

namespace {
struct State {
    __strong id queue;
    fsr411::Runtime runtime;
    fsr411::View view;
    fsr411::Options options;

    State(id queue, id<MTLDevice> device, const std::string &root) : queue(queue), runtime(device, root, root + "/build") {
        // What fsr4-prepare.sh made is all there is: nothing is compiled beside the game.
        options.allowCompile = false;
        options.modelLite = true;
        options.profile = fsr411::Profile::Int8Lite;
        // Apple GPU family 10 (M5) and later have the tensor instructions; before it the port's simdgroup kernels
        // run the same model. Never the port's own choice, which may fall through to kernels far too slow to play.
        options.backend = [device supportsFamily:static_cast<MTLGPUFamily>(1010)] ? fsr411::Backend::Native : fsr411::Backend::Simd;
    }
};

std::mutex gate;
std::unique_ptr<State> state;

bool refused(const char *why) {
    if (state) state->view.invalidate();
    static std::string last;
    static unsigned said = 0;
    if (said < 8 && last != why) {
        fprintf(stderr, "graphics layer: FSR 4 does not upscale, Metal's scaler does: %s\n", why);
        last = why;
        said += 1;
    }
    return false;
}

Fsr4InputSurface whole(id<MTLTexture> texture) { return {uint32_t(texture.width), uint32_t(texture.height), 0, 0}; }
}

bool graphics_layer_fsr4_is_asked(void) {
    const char *root = getenv("GRAPHICS_LAYER_FSR4_ROOT");
    return root && *root == '/';
}

bool graphics_layer_fsr4_encode(id commandBuffer, id queue, id<MTLDevice> device, const SeamsFsr4Frame *asked) {
    std::lock_guard<std::mutex> lock(gate);
    const SeamsFsr4Frame &f = *asked;
    if (!(f.output.usage & MTLTextureUsageShaderWrite)) return refused("the output is a texture no program may write");
    if (!state || state->queue != queue) state = std::make_unique<State>(queue, device, getenv("GRAPHICS_LAYER_FSR4_ROOT"));

    fsr411::Frame frame;
    frame.color = f.colour;
    frame.depth = f.depth;
    frame.motion = f.motion;
    frame.output = f.output;
    frame.exposure = f.findsTheExposure ? nil : f.exposure;
    Fsr4InputDesc &input = frame.input;
    input.geometry.color = whole(f.colour);
    input.geometry.depth = whole(f.depth);
    input.geometry.motion = whole(f.motion);
    input.geometry.output = whole(f.output);
    input.geometry.maxInputWidth = input.geometry.color.width;
    input.geometry.maxInputHeight = input.geometry.color.height;
    input.rw = f.inputWidth;
    input.rh = f.inputHeight;
    input.uw = f.outputWidth;
    input.uh = f.outputHeight;
    input.jitterX = f.jitterX;
    input.jitterY = f.jitterY;
    input.mvScaleX = f.motionScaleX;
    input.mvScaleY = f.motionScaleY;
    input.preExposure = 1;
    input.reset = f.historyIsDropped;
    input.depthReversed = f.depthIsReversed;
    input.jitteredMV = 0;
    input.outputResMV = 0;
    input.autoExposure = f.findsTheExposure;
    input.hasExposureTexture = frame.exposure != nil;
    input.inputContentProperties = 0;

    std::string error;
    if (!state->runtime.encode(commandBuffer, state->view, frame, state->options, error)) return refused(error.c_str());
    static std::string last;
    if (last != state->view.variantKey) {
        last = state->view.variantKey;
        fprintf(stderr, "graphics layer: FSR 4 upscales %ux%u -> %ux%u: %s (%s)\n", f.inputWidth, f.inputHeight, f.outputWidth, f.outputHeight,
                last.c_str(), state->view.backendLabel.c_str());
    }
    return true;
}
