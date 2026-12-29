#import "metal4_texture_copies.h"
#import "metal4_format_bytes.h"

// One level of one slice, as three operands name it: texture handle, slice, mip level.
typedef struct Level {
    __unsafe_unretained id<MTLTexture> _Nullable texture;
    uint64_t slice, mipLevel;
} Level;

static Level levelOf(const uint64_t *operands, const SeamsHost *host) {
    return (Level){host->texture(host->context, operands[0]), operands[1], operands[2]};
}

static NSUInteger sliceCountOf(id<MTLTexture> texture) {
    switch (texture.textureType) {
    case MTLTextureTypeCube:
        return 6;
    case MTLTextureTypeCubeArray:
        return 6 * texture.arrayLength;
    case MTLTextureType3D:
        return 1;
    default:
        return texture.arrayLength;
    }
}

static bool canBeCopied(id<MTLTexture> texture) {
    return texture.sampleCount == 1 && texture.storageMode != MTLStorageModeMemoryless && !texture.isFramebufferOnly;
}

static bool isOneOfTheTexture(Level level) {
    return level.slice < sliceCountOf(level.texture) && level.mipLevel < level.texture.mipmapLevelCount;
}

static MTLSize sizeOf(Level level) {
    id<MTLTexture> texture = level.texture;
    NSUInteger mipLevel = (NSUInteger)level.mipLevel;
    return MTLSizeMake(MAX(texture.width >> mipLevel, 1u), MAX(texture.height >> mipLevel, 1u), MAX(texture.depth >> mipLevel, 1u));
}

static bool sizesAreEqual(MTLSize one, MTLSize other) {
    return one.width == other.width && one.height == other.height && one.depth == other.depth;
}

// The side of a block of the format in texels: 1 for a format whose texels stand alone, 4 for
// the BC formats, 0 for another format of blocks, for which no box is written.
static NSUInteger blockSideOf(MTLPixelFormat format) {
    switch (format) {
    case MTLPixelFormatBC1_RGBA:
    case MTLPixelFormatBC1_RGBA_sRGB:
    case MTLPixelFormatBC2_RGBA:
    case MTLPixelFormatBC2_RGBA_sRGB:
    case MTLPixelFormatBC3_RGBA:
    case MTLPixelFormatBC3_RGBA_sRGB:
    case MTLPixelFormatBC4_RUnorm:
    case MTLPixelFormatBC4_RSnorm:
    case MTLPixelFormatBC5_RGUnorm:
    case MTLPixelFormatBC5_RGSnorm:
    case MTLPixelFormatBC6H_RGBFloat:
    case MTLPixelFormatBC6H_RGBUfloat:
    case MTLPixelFormatBC7_RGBAUnorm:
    case MTLPixelFormatBC7_RGBAUnorm_sRGB:
        return 4;
    default:
        break;
    }
    // Metal numbers the other formats of blocks (PVRTC, EAC and ETC2, ASTC) and the two that
    // share samples between two texels from 160, its first PVRTC format, to BGRG422.
    enum { FIRST_OTHER_FORMAT_OF_BLOCKS = 160 };
    bool isAnotherFormatOfBlocks = format >= FIRST_OTHER_FORMAT_OF_BLOCKS && format <= MTLPixelFormatBGRG422;
    return isAnotherFormatOfBlocks ? 0 : 1;
}

// A box along one direction: from `origin`, `length` texels, in a level `levelLength` long.
static bool liesInside(uint64_t origin, uint64_t length, NSUInteger levelLength) {
    return origin <= levelLength && length <= levelLength - origin;
}

// Whether both ends of that box are ends of blocks, or the far end is the level's.
static bool endsAtBlocks(uint64_t origin, uint64_t length, NSUInteger levelLength, NSUInteger blockSide) {
    return origin % blockSide == 0 && (length % blockSide == 0 || origin + length == levelLength);
}

static SeamsListStatus checkWholeTextures(const SeamsCommand *command, const SeamsHost *host) {
    if (command->operandCount != 2) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
    if (command->operands[0] == command->operands[1]) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
    id<MTLTexture> source = host->texture(host->context, command->operands[0]);
    id<MTLTexture> target = host->texture(host->context, command->operands[1]);
    if (!source || !target) return GRAPHICS_LAYER_LIST_UNKNOWN_TEXTURE;
    bool fit = source != target && canBeCopied(source) && canBeCopied(target) && source.pixelFormat == target.pixelFormat &&
               source.textureType == target.textureType && source.width == target.width && source.height == target.height &&
               source.depth == target.depth && source.mipmapLevelCount == target.mipmapLevelCount &&
               source.arrayLength == target.arrayLength;
    return fit ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_TEXTURES_DO_NOT_FIT_THE_COPY;
}

// What a copy from one level to another needs, whole or a box of it. The words are sound and
// both textures known when the result is GRAPHICS_LAYER_LIST_OK.
static SeamsListStatus checkLevels(Level source, Level target) {
    if (source.slice > UINT32_MAX || source.mipLevel > UINT32_MAX || target.slice > UINT32_MAX || target.mipLevel > UINT32_MAX)
        return GRAPHICS_LAYER_LIST_BAD_OPERAND;
    if (!source.texture || !target.texture) return GRAPHICS_LAYER_LIST_UNKNOWN_TEXTURE;
    bool fit = canBeCopied(source.texture) && canBeCopied(target.texture) && source.texture.pixelFormat == target.texture.pixelFormat &&
               isOneOfTheTexture(source) && isOneOfTheTexture(target);
    if (!fit) return GRAPHICS_LAYER_LIST_TEXTURES_DO_NOT_FIT_THE_COPY;
    // Two handles may name one texture: the same level of it is not copied onto itself.
    bool isTheSameLevel = source.texture == target.texture && source.slice == target.slice && source.mipLevel == target.mipLevel;
    return isTheSameLevel ? GRAPHICS_LAYER_LIST_TEXTURES_DO_NOT_FIT_THE_COPY : GRAPHICS_LAYER_LIST_OK;
}

static bool operandsAreTheSame(const uint64_t *one, const uint64_t *other, size_t count) {
    for (size_t index = 0; index < count; index++)
        if (one[index] != other[index]) return false;
    return true;
}

static SeamsListStatus checkWholeLevels(const SeamsCommand *command, const SeamsHost *host) {
    if (command->operandCount != 6) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
    if (operandsAreTheSame(command->operands, command->operands + 3, 3)) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
    Level source = levelOf(command->operands, host), target = levelOf(command->operands + 3, host);
    SeamsListStatus status = checkLevels(source, target);
    if (status != GRAPHICS_LAYER_LIST_OK) return status;
    return sizesAreEqual(sizeOf(source), sizeOf(target)) ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_TEXTURES_DO_NOT_FIT_THE_COPY;
}

// The operands of a box: source level, source origin, size, target level, target origin.
enum { BOX_SOURCE = 0, BOX_SOURCE_ORIGIN = 3, BOX_SIZE = 6, BOX_TARGET = 9, BOX_TARGET_ORIGIN = 12, BOX_OPERAND_COUNT = 15 };

// What the words of a box need, whatever the textures are.
static SeamsListStatus checkWordsOfABox(const SeamsCommand *command) {
    if (command->operandCount != BOX_OPERAND_COUNT) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
    const uint64_t *operands = command->operands;
    if (operandsAreTheSame(operands + BOX_SOURCE, operands + BOX_TARGET, 3)) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
    for (size_t index = BOX_SOURCE_ORIGIN; index < BOX_OPERAND_COUNT; index++) {
        bool isOfALevel = index >= BOX_TARGET && index < BOX_TARGET_ORIGIN;
        if (!isOfALevel && operands[index] > UINT32_MAX) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
    }
    for (size_t direction = 0; direction < 3; direction++)
        if (operands[BOX_SIZE + direction] == 0) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
    return GRAPHICS_LAYER_LIST_OK;
}

static SeamsListStatus checkBox(const SeamsCommand *command, const SeamsHost *host) {
    SeamsListStatus wordsStatus = checkWordsOfABox(command);
    if (wordsStatus != GRAPHICS_LAYER_LIST_OK) return wordsStatus;
    const uint64_t *operands = command->operands;
    Level source = levelOf(operands + BOX_SOURCE, host), target = levelOf(operands + BOX_TARGET, host);
    SeamsListStatus status = checkLevels(source, target);
    if (status != GRAPHICS_LAYER_LIST_OK) return status;

    NSUInteger blockSide = blockSideOf(source.texture.pixelFormat);
    if (blockSide == 0) return GRAPHICS_LAYER_LIST_TEXTURES_DO_NOT_FIT_THE_COPY;
    MTLSize sourceSize = sizeOf(source), targetSize = sizeOf(target);
    const NSUInteger sourceLengths[3] = {sourceSize.width, sourceSize.height, sourceSize.depth};
    const NSUInteger targetLengths[3] = {targetSize.width, targetSize.height, targetSize.depth};
    for (size_t direction = 0; direction < 3; direction++) {
        uint64_t from = operands[BOX_SOURCE_ORIGIN + direction], to = operands[BOX_TARGET_ORIGIN + direction];
        uint64_t length = operands[BOX_SIZE + direction];
        // Blocks are flat: along the depth of a level every texel stands alone.
        NSUInteger side = direction == 2 ? 1 : blockSide;
        bool fits = liesInside(from, length, sourceLengths[direction]) && liesInside(to, length, targetLengths[direction]) &&
                    endsAtBlocks(from, length, sourceLengths[direction], side) && endsAtBlocks(to, length, targetLengths[direction], side);
        if (!fits) return GRAPHICS_LAYER_LIST_TEXTURES_DO_NOT_FIT_THE_COPY;
    }
    return GRAPHICS_LAYER_LIST_OK;
}

static MTLOrigin originOf(const uint64_t *operands) { return MTLOriginMake(operands[0], operands[1], operands[2]); }

static bool holdsDepthOrStencil(MTLPixelFormat format) {
    switch (format) {
    case MTLPixelFormatDepth16Unorm:
    case MTLPixelFormatDepth32Float:
    case MTLPixelFormatStencil8:
    case MTLPixelFormatDepth32Float_Stencil8:
    case MTLPixelFormatX32_Stencil8:
        return true;
    default:
        return false;
    }
}

// One side of a box as bytes: how its format lays texels in bytes, and how a copy between it
// and a buffer names the plane. No bytes: the side cannot be copied as bytes.
typedef struct SideAsBytes {
    SeamsBytesOfAFormat bytes;
    MTLBlitOption plane;
} SideAsBytes;

// A plane of a format of depth or stencil lies in a buffer as its numbers alone: two bytes a
// texel of a depth of 16 bits, four of a depth of floats, one of stencil. Of a format with
// both planes the one is meant whose texels take as many bytes as the other side's.
static SideAsBytes sideAsBytesOf(MTLPixelFormat format, NSUInteger texelByteCountOfTheOtherSide) {
    switch (format) {
    case MTLPixelFormatDepth16Unorm:
        return (SideAsBytes){{1, 2}, MTLBlitOptionNone};
    case MTLPixelFormatDepth32Float:
        return (SideAsBytes){{1, 4}, MTLBlitOptionNone};
    case MTLPixelFormatStencil8:
        return (SideAsBytes){{1, 1}, MTLBlitOptionNone};
    case MTLPixelFormatDepth32Float_Stencil8:
        if (texelByteCountOfTheOtherSide == 4) return (SideAsBytes){{1, 4}, MTLBlitOptionDepthFromDepthStencil};
        if (texelByteCountOfTheOtherSide == 1) return (SideAsBytes){{1, 1}, MTLBlitOptionStencilFromDepthStencil};
        return (SideAsBytes){{0, 0}, MTLBlitOptionNone};
    default:
        return (SideAsBytes){holdsDepthOrStencil(format) ? (SeamsBytesOfAFormat){0, 0} : seamsBytesOf(format), MTLBlitOptionNone};
    }
}

// A box as bytes, worked out: what is read, what is written, and the rows of the scratch.
typedef struct BoxAsBytes {
    Level source, target;
    MTLOrigin sourceOrigin, targetOrigin;
    MTLSize sourceSize, targetSize;
    NSUInteger rowByteCount, rowCount;
    MTLBlitOption sourcePlane, targetPlane;
} BoxAsBytes;

static size_t scratchByteCountOf(const BoxAsBytes *box) { return box->rowByteCount * box->rowCount * box->sourceSize.depth; }

static SeamsListStatus boxAsBytesOf(const SeamsCommand *command, const SeamsHost *host, BoxAsBytes *box) {
    SeamsListStatus status = checkWordsOfABox(command);
    if (status != GRAPHICS_LAYER_LIST_OK) return status;
    const uint64_t *operands = command->operands;
    Level source = levelOf(operands + BOX_SOURCE, host), target = levelOf(operands + BOX_TARGET, host);
    if (source.slice > UINT32_MAX || source.mipLevel > UINT32_MAX || target.slice > UINT32_MAX || target.mipLevel > UINT32_MAX)
        return GRAPHICS_LAYER_LIST_BAD_OPERAND;
    if (!source.texture || !target.texture) return GRAPHICS_LAYER_LIST_UNKNOWN_TEXTURE;
    MTLPixelFormat sourceFormat = source.texture.pixelFormat, targetFormat = target.texture.pixelFormat;
    // A plane on one side at most: its texels are the other side's numbers, texel for texel.
    bool sourceIsAPlane = holdsDepthOrStencil(sourceFormat), targetIsAPlane = holdsDepthOrStencil(targetFormat);
    if (sourceIsAPlane && targetIsAPlane) return GRAPHICS_LAYER_LIST_TEXTURES_DO_NOT_FIT_THE_COPY;
    // No format of blocks has a block of one, two or four bytes, so a plane never meets one.
    NSUInteger texelByteCountOfNumbers = seamsBytesOf(sourceIsAPlane ? targetFormat : sourceFormat).blockByteCount;
    SideAsBytes sourceSide = sideAsBytesOf(sourceFormat, texelByteCountOfNumbers);
    SideAsBytes targetSide = sideAsBytesOf(targetFormat, texelByteCountOfNumbers);
    SeamsBytesOfAFormat sourceBytes = sourceSide.bytes, targetBytes = targetSide.bytes;
    bool fit = source.texture != target.texture && canBeCopied(source.texture) && canBeCopied(target.texture) &&
               isOneOfTheTexture(source) && isOneOfTheTexture(target) && sourceBytes.blockByteCount != 0 &&
               sourceBytes.blockByteCount == targetBytes.blockByteCount;
    if (!fit) return GRAPHICS_LAYER_LIST_TEXTURES_DO_NOT_FIT_THE_COPY;

    MTLSize sourceLevel = sizeOf(source), targetLevel = sizeOf(target);
    const NSUInteger sourceLengths[3] = {sourceLevel.width, sourceLevel.height, sourceLevel.depth};
    const NSUInteger targetLengths[3] = {targetLevel.width, targetLevel.height, targetLevel.depth};
    NSUInteger written[3];
    NSUInteger blockCounts[3];
    for (size_t direction = 0; direction < 3; direction++) {
        uint64_t from = operands[BOX_SOURCE_ORIGIN + direction], to = operands[BOX_TARGET_ORIGIN + direction];
        uint64_t length = operands[BOX_SIZE + direction];
        // Blocks are flat: along the depth of a level every texel stands alone.
        NSUInteger sourceBlock = direction == 2 ? 1 : sourceBytes.blockSide, targetBlock = direction == 2 ? 1 : targetBytes.blockSide;
        if (!liesInside(from, length, sourceLengths[direction]) || !endsAtBlocks(from, length, sourceLengths[direction], sourceBlock))
            return GRAPHICS_LAYER_LIST_TEXTURES_DO_NOT_FIT_THE_COPY;
        blockCounts[direction] = (NSUInteger)((length + sourceBlock - 1) / sourceBlock);
        if (to % targetBlock != 0 || to >= targetLengths[direction]) return GRAPHICS_LAYER_LIST_TEXTURES_DO_NOT_FIT_THE_COPY;
        // The blocks reach the far edge of the level inside the last of them, or end before it.
        uint64_t texels = (uint64_t)blockCounts[direction] * targetBlock, room = targetLengths[direction] - to;
        if (texels > room && texels - room >= targetBlock) return GRAPHICS_LAYER_LIST_TEXTURES_DO_NOT_FIT_THE_COPY;
        written[direction] = (NSUInteger)MIN(texels, room);
    }
    *box = (BoxAsBytes){
        .source = source,
        .target = target,
        .sourceOrigin = originOf(operands + BOX_SOURCE_ORIGIN),
        .targetOrigin = originOf(operands + BOX_TARGET_ORIGIN),
        .sourceSize = seamsSizeOf(operands + BOX_SIZE),
        .targetSize = MTLSizeMake(written[0], written[1], written[2]),
        .rowByteCount = blockCounts[0] * sourceBytes.blockByteCount,
        .rowCount = blockCounts[1],
        .sourcePlane = sourceSide.plane,
        .targetPlane = targetSide.plane,
    };
    return GRAPHICS_LAYER_LIST_OK;
}

static SeamsListStatus checkBoxAsBytes(const SeamsCommand *command, const SeamsHost *host) {
    BoxAsBytes box;
    SeamsListStatus status = boxAsBytesOf(command, host, &box);
    if (status != GRAPHICS_LAYER_LIST_OK) return status;
    return host->scratchBuffer ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_NO_SCRATCH_FOR_THE_COPY;
}

size_t seamsScratchByteCountOfTextureCopy(const SeamsCommand *command, const SeamsHost *host) {
    BoxAsBytes box;
    if (command->kind != GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_BOX_AS_BYTES || boxAsBytesOf(command, host, &box) != GRAPHICS_LAYER_LIST_OK) return 0;
    return scratchByteCountOf(&box);
}

MTLSize seamsWrittenSizeOfTextureCopyAsBytes(const SeamsCommand *command, const SeamsHost *host) {
    BoxAsBytes box = {0};
    boxAsBytesOf(command, host, &box);
    return box.targetSize;
}

size_t seamsScratchByteCountOfList(const uint64_t *words, size_t wordCount, const SeamsHost *host) {
    SeamsReader reader;
    seamsOpenList(words, wordCount, &reader);
    size_t most = 0;
    while (!seamsAtEnd(&reader)) {
        SeamsCommand command;
        seamsNextCommand(&reader, &command);
        most = MAX(most, seamsScratchByteCountOfTextureCopy(&command, host));
    }
    return most;
}

static void encodeBoxAsBytes(id<MTL4ComputeCommandEncoder> encoder, const SeamsCommand *command, const SeamsHost *host,
                             id<MTLBuffer> scratch) {
    BoxAsBytes box;
    boxAsBytesOf(command, host, &box);
    NSUInteger imageByteCount = box.rowByteCount * box.rowCount;
    [encoder copyFromTexture:box.source.texture
                 sourceSlice:(NSUInteger)box.source.slice
                 sourceLevel:(NSUInteger)box.source.mipLevel
                sourceOrigin:box.sourceOrigin
                  sourceSize:box.sourceSize
                    toBuffer:scratch
           destinationOffset:0
      destinationBytesPerRow:box.rowByteCount
    destinationBytesPerImage:imageByteCount
                     options:box.sourcePlane];
    // The second blit reads what the first wrote.
    [encoder barrierAfterEncoderStages:MTLStageBlit beforeEncoderStages:MTLStageBlit visibilityOptions:MTL4VisibilityOptionDevice];
    [encoder copyFromBuffer:scratch
               sourceOffset:0
          sourceBytesPerRow:box.rowByteCount
        sourceBytesPerImage:imageByteCount
                 sourceSize:box.targetSize
                  toTexture:box.target.texture
           destinationSlice:(NSUInteger)box.target.slice
           destinationLevel:(NSUInteger)box.target.mipLevel
          destinationOrigin:box.targetOrigin
                    options:box.targetPlane];
}

SeamsListStatus seamsCheckTextureCopy(const SeamsCommand *command, const SeamsHost *host) {
    switch (command->kind) {
    case GRAPHICS_LAYER_COMMAND_COPY_TEXTURE:
        return checkWholeTextures(command, host);
    case GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_LEVEL:
        return checkWholeLevels(command, host);
    case GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_BOX_AS_BYTES:
        return checkBoxAsBytes(command, host);
    default:
        return checkBox(command, host);
    }
}

void seamsEncodeTextureCopy(id<MTL4ComputeCommandEncoder> encoder, const SeamsCommand *command, const SeamsHost *host,
                            id<MTLBuffer> _Nullable scratch) {
    const uint64_t *operands = command->operands;
    switch (command->kind) {
    case GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_BOX_AS_BYTES:
        encodeBoxAsBytes(encoder, command, host, scratch);
        break;
    case GRAPHICS_LAYER_COMMAND_COPY_TEXTURE:
        [encoder copyFromTexture:host->texture(host->context, operands[0]) toTexture:host->texture(host->context, operands[1])];
        break;
    case GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_LEVEL: {
        Level source = levelOf(operands, host), target = levelOf(operands + 3, host);
        [encoder copyFromTexture:source.texture
                     sourceSlice:(NSUInteger)source.slice
                     sourceLevel:(NSUInteger)source.mipLevel
                       toTexture:target.texture
                destinationSlice:(NSUInteger)target.slice
                destinationLevel:(NSUInteger)target.mipLevel
                      sliceCount:1
                      levelCount:1];
        break;
    }
    default: {
        Level source = levelOf(operands + BOX_SOURCE, host), target = levelOf(operands + BOX_TARGET, host);
        [encoder copyFromTexture:source.texture
                     sourceSlice:(NSUInteger)source.slice
                     sourceLevel:(NSUInteger)source.mipLevel
                    sourceOrigin:originOf(operands + BOX_SOURCE_ORIGIN)
                      sourceSize:seamsSizeOf(operands + BOX_SIZE)
                       toTexture:target.texture
                destinationSlice:(NSUInteger)target.slice
                destinationLevel:(NSUInteger)target.mipLevel
               destinationOrigin:originOf(operands + BOX_TARGET_ORIGIN)];
        break;
    }
    }
}
