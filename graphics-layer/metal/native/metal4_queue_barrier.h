// An encoder that stands between what was encoded before on the queue and what comes behind:
// for work that takes a command buffer and gives no encoder (Metal's scaler, its maker of
// frames in between).
#pragma once
#import <Metal/Metal.h>

NS_ASSUME_NONNULL_BEGIN

// Everything encoded before on the queue is finished and visible before what is encoded behind.
static inline id<MTL4ComputeCommandEncoder> seamsEncoderBehindAQueueBarrier(id<MTL4CommandBuffer> commandBuffer) {
    id<MTL4ComputeCommandEncoder> encoder = [commandBuffer computeCommandEncoder];
    [encoder barrierAfterQueueStages:MTLStageAll beforeStages:MTLStageAll visibilityOptions:MTL4VisibilityOptionDevice];
    return encoder;
}

NS_ASSUME_NONNULL_END
