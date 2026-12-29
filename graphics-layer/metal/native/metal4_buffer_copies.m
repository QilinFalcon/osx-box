#import "metal4_buffer_copies.h"
#import "metal4_format_bytes.h"

// Bytes of a buffer of the host.
typedef struct Span {
    __unsafe_unretained id<MTLBuffer> _Nullable buffer;
    NSUInteger offset;
} Span;

// `byteCount` bytes named by two operands, buffer handle and first byte; no buffer if the host
// does not know it or the bytes go on past its end.
static Span spanOf(const SeamsHost *host, const uint64_t *bytes, uint64_t byteCount) {
    id<MTLBuffer> buffer = host->buffer ? host->buffer(host->context, bytes[0]) : nil;
    bool holdsThem = bytes[1] <= buffer.length && byteCount <= buffer.length - bytes[1];
    return holdsThem ? (Span){buffer, (NSUInteger)bytes[1]} : (Span){nil, 0};
}

// buffer to buffer: source bytes, target bytes, byte count.
enum { BETWEEN_SOURCE = 0, BETWEEN_TARGET = 2, BETWEEN_COUNT = 4, BETWEEN_OPERAND_COUNT = 5 };

static SeamsListStatus checkBufferToBuffer(const SeamsCommand *command, const SeamsHost *host) {
    if (command->operandCount != BETWEEN_OPERAND_COUNT) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
    uint64_t byteCount = command->operands[BETWEEN_COUNT];
    if (byteCount == 0) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
    Span source = spanOf(host, command->operands + BETWEEN_SOURCE, byteCount);
    Span target = spanOf(host, command->operands + BETWEEN_TARGET, byteCount);
    if (!source.buffer || !target.buffer) return GRAPHICS_LAYER_LIST_UNKNOWN_BUFFER;
    bool overlap = source.buffer == target.buffer && source.offset < target.offset + byteCount && target.offset < source.offset + byteCount;
    return overlap ? GRAPHICS_LAYER_LIST_BUFFERS_DO_NOT_FIT_THE_COPY : GRAPHICS_LAYER_LIST_OK;
}

// A box of one level and the bytes it is laid in, as the operands of a copy between a buffer
// and a texture give them. The two kinds keep the texture's side and the buffer's in the
// order of their copy.
typedef struct BoxInBytes {
    __unsafe_unretained id<MTLTexture> _Nullable texture;
    uint64_t slice, mipLevel;
    const uint64_t *origin, *size;
    // Buffer handle and first byte.
    const uint64_t *bytes;
    uint64_t rowByteCount, imageByteCount;
    // Out of the texture: the depth plane of a texture of depth leaves it as its bytes.
    bool outOfTheTexture;
} BoxInBytes;

enum { BOX_IN_BYTES_OPERAND_COUNT = 13 };

static BoxInBytes boxInBytesOf(const SeamsCommand *command, const SeamsHost *host) {
    const uint64_t *operands = command->operands;
    bool intoTheTexture = command->kind == GRAPHICS_LAYER_COMMAND_COPY_BUFFER_TO_TEXTURE;
    // buffer to texture: bytes, row bytes, image bytes, size, level, origin.
    // texture to buffer: level, origin, size, bytes, row bytes, image bytes.
    const uint64_t *level = operands + (intoTheTexture ? 7 : 0), *bytes = operands + (intoTheTexture ? 0 : 9);
    return (BoxInBytes){
        .texture = host->texture(host->context, level[0]),
        .slice = level[1],
        .mipLevel = level[2],
        .origin = operands + (intoTheTexture ? 10 : 3),
        .size = operands + (intoTheTexture ? 4 : 6),
        .bytes = bytes,
        .rowByteCount = bytes[2],
        .imageByteCount = bytes[3],
        .outOfTheTexture = !intoTheTexture,
    };
}

static bool holdsDepthOrStencil(MTLPixelFormat format) {
    return format == MTLPixelFormatDepth16Unorm || format == MTLPixelFormatDepth32Float || format == MTLPixelFormatStencil8 ||
           format == MTLPixelFormatDepth32Float_Stencil8 || format == MTLPixelFormatX32_Stencil8;
}

// The bytes of a texel of the depth plane; 0: the format has none.
static NSUInteger byteCountOfADepthTexel(MTLPixelFormat format) {
    if (format == MTLPixelFormatDepth16Unorm) return 2;
    return format == MTLPixelFormatDepth32Float || format == MTLPixelFormatDepth32Float_Stencil8 ? 4 : 0;
}

static NSUInteger sliceCountOf(id<MTLTexture> texture) {
    bool isOfCubes = texture.textureType == MTLTextureTypeCube || texture.textureType == MTLTextureTypeCubeArray;
    return texture.textureType == MTLTextureType3D ? 1 : texture.arrayLength * (isOfCubes ? 6 : 1);
}

// The bytes the box reaches over from its first, or 0 with the status why it is refused.
static uint64_t byteCountOfBox(const BoxInBytes *box, SeamsListStatus *status) {
    *status = GRAPHICS_LAYER_LIST_BAD_OPERAND;
    if (box->slice > UINT32_MAX || box->mipLevel > UINT32_MAX || box->rowByteCount > UINT32_MAX || box->imageByteCount > UINT32_MAX)
        return 0;
    for (size_t direction = 0; direction < 3; direction++)
        if (box->size[direction] == 0 || box->size[direction] > UINT32_MAX || box->origin[direction] > UINT32_MAX) return 0;
    *status = GRAPHICS_LAYER_LIST_UNKNOWN_TEXTURE;
    id<MTLTexture> texture = box->texture;
    if (!texture) return 0;
    *status = GRAPHICS_LAYER_LIST_TEXTURES_DO_NOT_FIT_THE_COPY;
    // A texture of depth is never filled from a buffer; its depth plane is copied out.
    bool depthPlane = box->outOfTheTexture && holdsDepthOrStencil(texture.pixelFormat);
    SeamsBytesOfAFormat format =
        depthPlane ? (SeamsBytesOfAFormat){1, byteCountOfADepthTexel(texture.pixelFormat)} : seamsBytesOf(texture.pixelFormat);
    bool canBeCopied = texture.sampleCount == 1 && texture.storageMode != MTLStorageModeMemoryless && !texture.isFramebufferOnly &&
                       (depthPlane || !holdsDepthOrStencil(texture.pixelFormat)) && format.blockByteCount != 0 &&
                       box->slice < sliceCountOf(texture) &&
                       box->mipLevel < texture.mipmapLevelCount;
    if (!canBeCopied) return 0;
    NSUInteger mipLevel = (NSUInteger)box->mipLevel;
    const NSUInteger lengths[3] = {MAX(texture.width >> mipLevel, 1u), MAX(texture.height >> mipLevel, 1u),
                                   MAX(texture.depth >> mipLevel, 1u)};
    for (size_t direction = 0; direction < 3; direction++) {
        uint64_t origin = box->origin[direction], length = box->size[direction];
        // Blocks are flat: along the depth of a level every texel stands alone.
        NSUInteger side = direction == 2 ? 1 : format.blockSide;
        bool liesInside = origin <= lengths[direction] && length <= lengths[direction] - origin;
        bool endsAtBlocks = origin % side == 0 && (length % side == 0 || origin + length == lengths[direction]);
        if (!liesInside || !endsAtBlocks) return 0;
    }
    uint64_t rowOfTheBox = (box->size[0] + format.blockSide - 1) / format.blockSide * format.blockByteCount;
    uint64_t rowCount = (box->size[1] + format.blockSide - 1) / format.blockSide;
    bool rowsFit = box->rowByteCount >= rowOfTheBox && box->rowByteCount % format.blockByteCount == 0;
    bool imagesFit = box->imageByteCount >= rowCount * box->rowByteCount && box->imageByteCount % box->rowByteCount == 0;
    if (!rowsFit || !imagesFit) return 0;
    *status = GRAPHICS_LAYER_LIST_OK;
    return (box->size[2] - 1) * box->imageByteCount + (rowCount - 1) * box->rowByteCount + rowOfTheBox;
}

static SeamsListStatus checkBoxInBytes(const SeamsCommand *command, const SeamsHost *host) {
    if (command->operandCount != BOX_IN_BYTES_OPERAND_COUNT) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
    BoxInBytes box = boxInBytesOf(command, host);
    SeamsListStatus status;
    uint64_t byteCount = byteCountOfBox(&box, &status);
    if (status != GRAPHICS_LAYER_LIST_OK) return status;
    return spanOf(host, box.bytes, byteCount).buffer ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_UNKNOWN_BUFFER;
}

SeamsListStatus seamsCheckBufferCopy(const SeamsCommand *command, const SeamsHost *host) {
    return command->kind == GRAPHICS_LAYER_COMMAND_COPY_BUFFER ? checkBufferToBuffer(command, host) : checkBoxInBytes(command, host);
}

static void encodeBoxInBytes(id<MTL4ComputeCommandEncoder> encoder, const SeamsCommand *command, const SeamsHost *host) {
    BoxInBytes box = boxInBytesOf(command, host);
    SeamsListStatus status;
    Span bytes = spanOf(host, box.bytes, byteCountOfBox(&box, &status));
    MTLOrigin origin = MTLOriginMake(box.origin[0], box.origin[1], box.origin[2]);
    if (command->kind == GRAPHICS_LAYER_COMMAND_COPY_BUFFER_TO_TEXTURE) {
        [encoder copyFromBuffer:bytes.buffer
                   sourceOffset:bytes.offset
              sourceBytesPerRow:(NSUInteger)box.rowByteCount
            sourceBytesPerImage:(NSUInteger)box.imageByteCount
                     sourceSize:seamsSizeOf(box.size)
                      toTexture:box.texture
               destinationSlice:(NSUInteger)box.slice
               destinationLevel:(NSUInteger)box.mipLevel
              destinationOrigin:origin];
    } else {
        [encoder copyFromTexture:box.texture
                     sourceSlice:(NSUInteger)box.slice
                     sourceLevel:(NSUInteger)box.mipLevel
                    sourceOrigin:origin
                      sourceSize:seamsSizeOf(box.size)
                        toBuffer:bytes.buffer
               destinationOffset:bytes.offset
          destinationBytesPerRow:(NSUInteger)box.rowByteCount
        destinationBytesPerImage:(NSUInteger)box.imageByteCount
                         options:box.texture.pixelFormat == MTLPixelFormatDepth32Float_Stencil8 ? MTLBlitOptionDepthFromDepthStencil
                                                                                               : MTLBlitOptionNone];
    }
}

void seamsEncodeBufferCopy(id<MTL4ComputeCommandEncoder> encoder, const SeamsCommand *command, const SeamsHost *host) {
    if (command->kind != GRAPHICS_LAYER_COMMAND_COPY_BUFFER) {
        encodeBoxInBytes(encoder, command, host);
        return;
    }
    NSUInteger byteCount = (NSUInteger)command->operands[BETWEEN_COUNT];
    Span source = spanOf(host, command->operands + BETWEEN_SOURCE, byteCount);
    Span target = spanOf(host, command->operands + BETWEEN_TARGET, byteCount);
    [encoder copyFromBuffer:source.buffer sourceOffset:source.offset toBuffer:target.buffer destinationOffset:target.offset size:byteCount];
}
