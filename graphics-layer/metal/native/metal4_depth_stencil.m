#import "metal4_depth_stencil.h"

static bool isAStencilFace(const uint64_t *face) {
    if (face[0] > 1) return false;
    const uint64_t *words = face + 1;
    if (!face[0]) {
        for (size_t index = 0; index < GRAPHICS_LAYER_STENCIL_FACE_WORD_COUNT - 1; index++)
            if (words[index]) return false;
        return true;
    }
    return words[0] <= MTLStencilOperationDecrementWrap && words[1] <= MTLStencilOperationDecrementWrap &&
           words[2] <= MTLStencilOperationDecrementWrap && words[3] <= MTLCompareFunctionAlways && words[4] <= UINT32_MAX &&
           words[5] <= UINT32_MAX;
}

static MTLStencilDescriptor *_Nullable stencilFaceOf(const uint64_t *face) {
    if (!face[0]) return nil;
    const uint64_t *words = face + 1;
    MTLStencilDescriptor *descriptor = [MTLStencilDescriptor new];
    descriptor.stencilFailureOperation = (MTLStencilOperation)words[0];
    descriptor.depthFailureOperation = (MTLStencilOperation)words[1];
    descriptor.depthStencilPassOperation = (MTLStencilOperation)words[2];
    descriptor.stencilCompareFunction = (MTLCompareFunction)words[3];
    descriptor.readMask = (uint32_t)words[4];
    descriptor.writeMask = (uint32_t)words[5];
    return descriptor;
}

id<MTLDepthStencilState> seamsMakeDepthStencilState(id<MTLDevice> device, const uint64_t words[GRAPHICS_LAYER_DEPTH_STENCIL_WORD_COUNT],
                                                    SeamsDepthStencilStatus *status) {
    const uint64_t *front = words + GRAPHICS_LAYER_DEPTH_STENCIL_FRONT_FACE, *back = words + GRAPHICS_LAYER_DEPTH_STENCIL_BACK_FACE;
    bool described = words[GRAPHICS_LAYER_DEPTH_STENCIL_DEPTH_COMPARE] <= MTLCompareFunctionAlways && words[GRAPHICS_LAYER_DEPTH_STENCIL_DEPTH_WRITE] <= 1 &&
                     isAStencilFace(front) && isAStencilFace(back);
    if (!described) {
        *status = SeamsDepthStencilWordsDescribeNone;
        return nil;
    }
    MTLDepthStencilDescriptor *descriptor = [MTLDepthStencilDescriptor new];
    descriptor.depthCompareFunction = (MTLCompareFunction)words[GRAPHICS_LAYER_DEPTH_STENCIL_DEPTH_COMPARE];
    descriptor.depthWriteEnabled = words[GRAPHICS_LAYER_DEPTH_STENCIL_DEPTH_WRITE] != 0;
    descriptor.frontFaceStencil = stencilFaceOf(front);
    descriptor.backFaceStencil = stencilFaceOf(back);
    id<MTLDepthStencilState> state = [device newDepthStencilStateWithDescriptor:descriptor];
    *status = state ? SeamsDepthStencilMade : SeamsDepthStencilRefusedByTheDevice;
    return state;
}
