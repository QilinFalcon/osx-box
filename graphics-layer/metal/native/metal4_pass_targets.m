#import "metal4_pass_targets.h"

// Where the words of one target stand. A colour slot and the depth target start alike.
enum {
    TARGET_IS_PRESENT,
    TARGET_TEXTURE,
    TARGET_MIP_LEVEL,
    TARGET_LAYER,
    TARGET_AT_START,
    TARGET_AT_END,
    TARGET_CLEAR,
    // After the one clear word of depth:
    DEPTH_HAS_STENCIL = TARGET_CLEAR + 1,
    STENCIL_AT_START,
    STENCIL_AT_END,
    STENCIL_CLEAR,
};
enum { COLOUR_CLEAR_WORD_COUNT = 4, DEPTH_CLEAR_WORD_COUNT = 1, STENCIL_CLEAR_WORD_COUNT = 1 };

_Static_assert(TARGET_CLEAR + COLOUR_CLEAR_WORD_COUNT == GRAPHICS_LAYER_COLOUR_SLOT_WORD_COUNT, "the words of a colour slot");
_Static_assert(STENCIL_CLEAR + STENCIL_CLEAR_WORD_COUNT == GRAPHICS_LAYER_DEPTH_WORD_COUNT, "the words of the depth target");
_Static_assert(GRAPHICS_LAYER_AT_START_UNDEFINED == MTLLoadActionDontCare && GRAPHICS_LAYER_AT_START_KEPT == MTLLoadActionLoad &&
                   GRAPHICS_LAYER_AT_START_CLEARED == MTLLoadActionClear,
               "a start crosses as Metal's load action");
_Static_assert(GRAPHICS_LAYER_AT_END_DISCARDED == MTLStoreActionDontCare && GRAPHICS_LAYER_AT_END_STORED == MTLStoreActionStore,
               "an end crosses as Metal's store action");

// The parts of the command that begins a pass.
typedef struct TargetWords {
    uint64_t arrayLength;
    size_t colourSlotCount;
    const uint64_t *colourSlots;
    const uint64_t *depth;
} TargetWords;

static const uint64_t *colourSlot(const TargetWords *targets, size_t slot) {
    return targets->colourSlots + slot * GRAPHICS_LAYER_COLOUR_SLOT_WORD_COUNT;
}

static SeamsListStatus locateTargetWords(const SeamsCommand *command, TargetWords *targets) {
    if (command->operandCount < GRAPHICS_LAYER_TARGETS_LEADING_WORD_COUNT) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
    uint64_t colourSlotCount = command->operands[1];
    if (colourSlotCount > GRAPHICS_LAYER_MOST_COLOUR_TARGETS) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
    size_t colourWordCount = (size_t)colourSlotCount * GRAPHICS_LAYER_COLOUR_SLOT_WORD_COUNT;
    if (command->operandCount != GRAPHICS_LAYER_TARGETS_LEADING_WORD_COUNT + colourWordCount + GRAPHICS_LAYER_DEPTH_WORD_COUNT)
        return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
    const uint64_t *colourSlots = command->operands + GRAPHICS_LAYER_TARGETS_LEADING_WORD_COUNT;
    *targets = (TargetWords){command->operands[0], (size_t)colourSlotCount, colourSlots, colourSlots + colourWordCount};
    return GRAPHICS_LAYER_LIST_OK;
}

static double doubleOf(uint64_t word) {
    double value;
    memcpy(&value, &word, sizeof value);
    return value;
}

static bool areAllZero(const uint64_t *words, size_t wordCount) {
    for (size_t index = 0; index < wordCount; index++)
        if (words[index]) return false;
    return true;
}

static bool isYesOrNo(uint64_t word) { return word <= 1; }

// A start with its clear words, which are zero unless the target is cleared.
static bool isStart(uint64_t atStart, const uint64_t *clearWords, size_t clearWordCount) {
    if (atStart == GRAPHICS_LAYER_AT_START_CLEARED) return true;
    bool known = atStart == GRAPHICS_LAYER_AT_START_UNDEFINED || atStart == GRAPHICS_LAYER_AT_START_KEPT;
    return known && areAllZero(clearWords, clearWordCount);
}

static bool isEnd(uint64_t atEnd) { return atEnd == GRAPHICS_LAYER_AT_END_DISCARDED || atEnd == GRAPHICS_LAYER_AT_END_STORED; }

// What a colour slot and the depth target share: the part and the actions.
static bool isPartWithActions(const uint64_t *target, size_t clearWordCount) {
    return target[TARGET_MIP_LEVEL] <= UINT32_MAX && target[TARGET_LAYER] <= UINT32_MAX &&
           isStart(target[TARGET_AT_START], target + TARGET_CLEAR, clearWordCount) && isEnd(target[TARGET_AT_END]);
}

static bool isColourSlot(const uint64_t *slot) {
    if (!isYesOrNo(slot[TARGET_IS_PRESENT])) return false;
    if (!slot[TARGET_IS_PRESENT]) return areAllZero(slot, GRAPHICS_LAYER_COLOUR_SLOT_WORD_COUNT);
    if (!isPartWithActions(slot, COLOUR_CLEAR_WORD_COUNT)) return false;
    for (size_t channel = 0; channel < COLOUR_CLEAR_WORD_COUNT; channel++)
        if (isnan(doubleOf(slot[TARGET_CLEAR + channel]))) return false;
    return true;
}

static bool isDepthTarget(const uint64_t *depth) {
    if (!isYesOrNo(depth[TARGET_IS_PRESENT])) return false;
    if (!depth[TARGET_IS_PRESENT]) return areAllZero(depth, GRAPHICS_LAYER_DEPTH_WORD_COUNT);
    if (!isPartWithActions(depth, DEPTH_CLEAR_WORD_COUNT)) return false;
    double clearDepth = doubleOf(depth[TARGET_CLEAR]);
    if (!(clearDepth >= 0.0 && clearDepth <= 1.0)) return false;
    if (!isYesOrNo(depth[DEPTH_HAS_STENCIL])) return false;
    if (!depth[DEPTH_HAS_STENCIL]) return areAllZero(depth + STENCIL_AT_START, GRAPHICS_LAYER_DEPTH_WORD_COUNT - STENCIL_AT_START);
    return isStart(depth[STENCIL_AT_START], depth + STENCIL_CLEAR, STENCIL_CLEAR_WORD_COUNT) && isEnd(depth[STENCIL_AT_END]) &&
           depth[STENCIL_CLEAR] <= UINT32_MAX;
}

// What can be known of the targets without the host.
static bool areTargetWords(const TargetWords *targets) {
    if (targets->arrayLength > UINT32_MAX || !isDepthTarget(targets->depth)) return false;
    bool isLayered = targets->arrayLength != 0;
    size_t targetCount = 0;
    if (targets->depth[TARGET_IS_PRESENT]) {
        if (isLayered && targets->depth[TARGET_LAYER]) return false;
        targetCount++;
    }
    for (size_t slot = 0; slot < targets->colourSlotCount; slot++) {
        const uint64_t *colour = colourSlot(targets, slot);
        if (!isColourSlot(colour)) return false;
        if (!colour[TARGET_IS_PRESENT]) continue;
        if (isLayered && colour[TARGET_LAYER]) return false;
        targetCount++;
    }
    return targetCount != 0;
}

// The formats with depth or stencil that this macOS has (the 24-bit ones are gone).
static bool hasDepth(MTLPixelFormat format) {
    return format == MTLPixelFormatDepth16Unorm || format == MTLPixelFormatDepth32Float ||
           format == MTLPixelFormatDepth32Float_Stencil8;
}

static bool hasStencil(MTLPixelFormat format) {
    return format == MTLPixelFormatStencil8 || format == MTLPixelFormatDepth32Float_Stencil8 ||
           format == MTLPixelFormatX32_Stencil8;
}

static NSUInteger sizeAtMipLevel(NSUInteger size, NSUInteger mipLevel) { return MAX(size >> mipLevel, (NSUInteger)1); }

// How many layers a pass can draw to at a mip level; nothing for a texture without layers.
static NSUInteger layerCountOf(id<MTLTexture> texture, NSUInteger mipLevel) {
    switch (texture.textureType) {
    case MTLTextureType2DArray:
    case MTLTextureType2DMultisampleArray:
        return texture.arrayLength;
    case MTLTextureTypeCube:
        return 6;
    case MTLTextureTypeCubeArray:
        return 6 * texture.arrayLength;
    case MTLTextureType3D:
        return sizeAtMipLevel(texture.depth, mipLevel);
    default:
        return 0;
    }
}

// What the targets seen so far have in common.
typedef struct CommonOfTargets {
    NSUInteger sampleCount; // zero before the first target
    SeamsPassExtent extent;
} CommonOfTargets;

// Whether the texture has the part the target names, for a pass of this array length, and
// agrees with the targets before it.
static bool hasThePart(id<MTLTexture> texture, const uint64_t *target, uint64_t arrayLength, CommonOfTargets *common) {
    if (!(texture.usage & MTLTextureUsageRenderTarget)) return false;
    NSUInteger mipLevel = (NSUInteger)target[TARGET_MIP_LEVEL];
    if (mipLevel >= texture.mipmapLevelCount) return false;
    NSUInteger layerCount = layerCountOf(texture, mipLevel);
    bool hasTheLayers = arrayLength ? arrayLength <= layerCount : target[TARGET_LAYER] < MAX(layerCount, (NSUInteger)1);
    if (!hasTheLayers) return false;
    if (common->sampleCount && common->sampleCount != texture.sampleCount) return false;
    NSUInteger width = sizeAtMipLevel(texture.width, mipLevel), height = sizeAtMipLevel(texture.height, mipLevel);
    bool isFirst = common->sampleCount == 0;
    common->extent.width = isFirst ? width : MIN(common->extent.width, width);
    common->extent.height = isFirst ? height : MIN(common->extent.height, height);
    common->sampleCount = texture.sampleCount;
    return true;
}

// The words of a pass without targets.
enum { AREA_WIDTH = 0, AREA_HEIGHT = 1, AREA_SAMPLE_COUNT = 2, AREA_WORD_COUNT = 3 };

static bool hasNoTargets(const SeamsCommand *command) { return command->kind == GRAPHICS_LAYER_COMMAND_BEGIN_PASS_WITHOUT_TARGETS; }

static SeamsListStatus checkAreaWithoutTargets(const SeamsCommand *command, const SeamsPassHost *host, SeamsPassExtent *extent) {
    if (command->operandCount != AREA_WORD_COUNT) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
    uint64_t width = command->operands[AREA_WIDTH], height = command->operands[AREA_HEIGHT];
    uint64_t sampleCount = command->operands[AREA_SAMPLE_COUNT];
    bool hasAnArea = width && height && width <= GRAPHICS_LAYER_MOST_SIDE_WITHOUT_TARGETS && height <= GRAPHICS_LAYER_MOST_SIDE_WITHOUT_TARGETS;
    bool isACount = sampleCount == 1 || sampleCount == 2 || sampleCount == 4 || sampleCount == 8;
    if (!hasAnArea || !isACount || ![host->device supportsTextureSampleCount:(NSUInteger)sampleCount]) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
    *extent = (SeamsPassExtent){(NSUInteger)width, (NSUInteger)height};
    return GRAPHICS_LAYER_LIST_OK;
}

SeamsListStatus seamsCheckPassTargets(const SeamsCommand *command, const SeamsPassHost *host, SeamsPassExtent *extent) {
    if (hasNoTargets(command)) return checkAreaWithoutTargets(command, host, extent);
    TargetWords targets;
    SeamsListStatus status = locateTargetWords(command, &targets);
    if (status != GRAPHICS_LAYER_LIST_OK) return status;
    if (!areTargetWords(&targets)) return GRAPHICS_LAYER_LIST_BAD_OPERAND;

    CommonOfTargets common = {0};
    for (size_t slot = 0; slot < targets.colourSlotCount; slot++) {
        const uint64_t *colour = colourSlot(&targets, slot);
        if (!colour[TARGET_IS_PRESENT]) continue;
        id<MTLTexture> texture = host->texture(host->context, colour[TARGET_TEXTURE]);
        if (!texture) return GRAPHICS_LAYER_LIST_UNKNOWN_TEXTURE;
        bool isColour = !hasDepth(texture.pixelFormat) && !hasStencil(texture.pixelFormat);
        if (!isColour || !hasThePart(texture, colour, targets.arrayLength, &common))
            return GRAPHICS_LAYER_LIST_TEXTURE_DOES_NOT_FIT_ITS_TARGET;
    }
    if (targets.depth[TARGET_IS_PRESENT]) {
        id<MTLTexture> texture = host->texture(host->context, targets.depth[TARGET_TEXTURE]);
        if (!texture) return GRAPHICS_LAYER_LIST_UNKNOWN_TEXTURE;
        bool stencilAsSaid = hasStencil(texture.pixelFormat) == (targets.depth[DEPTH_HAS_STENCIL] != 0);
        if (!hasDepth(texture.pixelFormat) || !stencilAsSaid || !hasThePart(texture, targets.depth, targets.arrayLength, &common))
            return GRAPHICS_LAYER_LIST_TEXTURE_DOES_NOT_FIT_ITS_TARGET;
    }
    *extent = common.extent;
    return GRAPHICS_LAYER_LIST_OK;
}

// The part and the actions of one attachment. Depth and stencil are two attachments on one
// part, each with actions of its own.
static void attach(MTLRenderPassAttachmentDescriptor *attachment, id<MTLTexture> texture, const uint64_t *target, uint64_t atStart,
                   uint64_t atEnd) {
    attachment.texture = texture;
    attachment.level = (NSUInteger)target[TARGET_MIP_LEVEL];
    if (texture.textureType == MTLTextureType3D)
        attachment.depthPlane = (NSUInteger)target[TARGET_LAYER];
    else
        attachment.slice = (NSUInteger)target[TARGET_LAYER];
    attachment.loadAction = (MTLLoadAction)atStart;
    attachment.storeAction = (MTLStoreAction)atEnd;
}

MTL4RenderPassDescriptor *seamsPassDescriptor(const SeamsCommand *command, const SeamsPassHost *host) {
    MTL4RenderPassDescriptor *descriptor = [MTL4RenderPassDescriptor new];
    if (hasNoTargets(command)) {
        descriptor.renderTargetWidth = (NSUInteger)command->operands[AREA_WIDTH];
        descriptor.renderTargetHeight = (NSUInteger)command->operands[AREA_HEIGHT];
        descriptor.defaultRasterSampleCount = (NSUInteger)command->operands[AREA_SAMPLE_COUNT];
        return descriptor;
    }
    TargetWords targets;
    locateTargetWords(command, &targets);
    descriptor.renderTargetArrayLength = (NSUInteger)targets.arrayLength;
    for (size_t slot = 0; slot < targets.colourSlotCount; slot++) {
        const uint64_t *colour = colourSlot(&targets, slot);
        if (!colour[TARGET_IS_PRESENT]) continue;
        MTLRenderPassColorAttachmentDescriptor *attachment = descriptor.colorAttachments[slot];
        attach(attachment, host->texture(host->context, colour[TARGET_TEXTURE]), colour, colour[TARGET_AT_START], colour[TARGET_AT_END]);
        const uint64_t *clear = colour + TARGET_CLEAR;
        attachment.clearColor = MTLClearColorMake(doubleOf(clear[0]), doubleOf(clear[1]), doubleOf(clear[2]), doubleOf(clear[3]));
    }
    const uint64_t *depth = targets.depth;
    if (depth[TARGET_IS_PRESENT]) {
        id<MTLTexture> texture = host->texture(host->context, depth[TARGET_TEXTURE]);
        attach(descriptor.depthAttachment, texture, depth, depth[TARGET_AT_START], depth[TARGET_AT_END]);
        descriptor.depthAttachment.clearDepth = doubleOf(depth[TARGET_CLEAR]);
        if (depth[DEPTH_HAS_STENCIL]) {
            attach(descriptor.stencilAttachment, texture, depth, depth[STENCIL_AT_START], depth[STENCIL_AT_END]);
            descriptor.stencilAttachment.clearStencil = (uint32_t)depth[STENCIL_CLEAR];
        }
    }
    return descriptor;
}
