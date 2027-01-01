#import "metal4_memory_tally.h"
#import "metal4_target_textures.h"

// The usages a texture of the layer is made with: every other bit is refused.
static const MTLTextureUsage kUsagesMade =
    MTLTextureUsageShaderRead | MTLTextureUsageShaderWrite | MTLTextureUsageRenderTarget | MTLTextureUsagePixelFormatView |
    MTLTextureUsageShaderAtomic;
// A texture of the layer is one the GPU writes: by draws, by programs, or by both.
static const MTLTextureUsage kUsagesThatWrite = MTLTextureUsageRenderTarget | MTLTextureUsageShaderWrite;

static NSUInteger mipCountOfAnExtent(NSUInteger width, NSUInteger height, NSUInteger depth) {
    NSUInteger longest = MAX(MAX(width, height), depth), count = 1;
    while (longest > 1) {
        longest >>= 1;
        count += 1;
    }
    return count;
}

static BOOL rowsLieIn(id<MTLBuffer> buffer, MTLPixelFormat format, NSUInteger firstByte, NSUInteger rowByteCount, NSUInteger rowCount) {
    NSUInteger alignment = [buffer.device minimumLinearTextureAlignmentForPixelFormat:format];
    return rowByteCount != 0 && firstByte % alignment == 0 && rowByteCount % alignment == 0 && firstByte <= buffer.length &&
           rowCount <= (buffer.length - firstByte) / rowByteCount;
}

// The textures of the game's pool of targets take turns in heaps of the layer. The game gives two of them the same
// pages only where the stages of one end before those of the other begin (its pool, the function at 0x142473E20);
// its pages of one texture lie scattered, so the layer lays them out itself by the same rule, each at bytes no
// texture has whose stages meet its own. A heap is the GPU's whole from its first use, so the heaps are small.
enum : uint64_t { kBytesOfAHeapOfTurns = 64ull << 20 };

@interface SeamsTurn : NSObject {
  @public
    __weak id<MTLTexture> texture;
    uint64_t firstStage, lastStage, firstByte, byteCount;
}
@end
@implementation SeamsTurn
@end

@interface SeamsHeapOfTurns : NSObject {
  @public
    // Held by its textures alone: the heap goes with the last of them.
    __weak id<MTLHeap> heap;
    uint64_t pool;
    NSMutableArray<SeamsTurn *> *turns;
}
@end
@implementation SeamsHeapOfTurns
@end

// The first byte in `heap` at which `needed` lies on no texture whose stages meet `firstStage ... lastStage`;
// UINT64_MAX where there is none.
static uint64_t firstFreeByte(SeamsHeapOfTurns *heap, uint64_t heapByteCount, MTLSizeAndAlign needed, uint64_t firstStage, uint64_t lastStage) {
    NSMutableArray<SeamsTurn *> *meeting = [NSMutableArray array];
    for (NSInteger at = (NSInteger)heap->turns.count - 1; at >= 0; at--) {
        SeamsTurn *turn = heap->turns[(NSUInteger)at];
        if (!turn->texture) {
            [heap->turns removeObjectAtIndex:(NSUInteger)at];
        } else if (turn->firstStage <= lastStage && firstStage <= turn->lastStage) {
            [meeting addObject:turn];
        }
    }
    [meeting sortUsingComparator:^NSComparisonResult(SeamsTurn *one, SeamsTurn *other) {
        return one->firstByte < other->firstByte ? NSOrderedAscending : one->firstByte > other->firstByte ? NSOrderedDescending : NSOrderedSame;
    }];
    uint64_t at = 0;
    for (SeamsTurn *turn in meeting) {
        if (at + needed.size <= turn->firstByte) {
            break;
        }
        uint64_t behind = turn->firstByte + turn->byteCount;
        if (behind > at) {
            at = (behind + needed.align - 1) / needed.align * needed.align;
        }
    }
    return at + needed.size <= heapByteCount ? at : UINT64_MAX;
}

// The texture in a heap of turns; nil where the description names no pool or the device makes none.
static id<MTLTexture> textureThatTakesTurns(id<MTLDevice> device, MTLTextureDescriptor *descriptor, const uint64_t *words) {
    uint64_t pool = words[GRAPHICS_LAYER_TARGET_TEXTURE_POOL];
    uint64_t firstStage = words[GRAPHICS_LAYER_TARGET_TEXTURE_FIRST_STAGE], lastStage = words[GRAPHICS_LAYER_TARGET_TEXTURE_LAST_STAGE];
    if (!pool || firstStage > lastStage) {
        return nil;
    }
    MTLSizeAndAlign needed = [device heapTextureSizeAndAlignWithDescriptor:descriptor];
    if (needed.size == 0 || needed.align == 0) {
        return nil;
    }
    static NSMutableArray<SeamsHeapOfTurns *> *heaps;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        heaps = [NSMutableArray array];
    });
    @synchronized(heaps) {
        id<MTLHeap> found = nil;
        SeamsHeapOfTurns *foundIn = nil;
        uint64_t firstByte = UINT64_MAX;
        for (NSInteger at = (NSInteger)heaps.count - 1; at >= 0; at--) {
            if (!heaps[(NSUInteger)at]->heap) {
                [heaps removeObjectAtIndex:(NSUInteger)at];
            }
        }
        for (SeamsHeapOfTurns *one in heaps) {
            id<MTLHeap> heap = one->heap;
            if (!heap || one->pool != pool || heap.device != device) {
                continue;
            }
            firstByte = firstFreeByte(one, heap.size, needed, firstStage, lastStage);
            if (firstByte != UINT64_MAX) {
                found = heap;
                foundIn = one;
                break;
            }
        }
        if (!found) {
            MTLHeapDescriptor *described = [MTLHeapDescriptor new];
            described.type = MTLHeapTypePlacement;
            described.storageMode = MTLStorageModePrivate;
            described.hazardTrackingMode = MTLHazardTrackingModeUntracked;
            described.size = (NSUInteger)((MAX(kBytesOfAHeapOfTurns, (uint64_t)needed.size) + 16383) & ~16383ull);
            found = [device newHeapWithDescriptor:described];
            if (!found) {
                return nil;
            }
            seamsMemoryNote(SeamsMemoryTargetsThatTakeTurns, found, device, found.size);
            foundIn = [SeamsHeapOfTurns new];
            foundIn->heap = found;
            foundIn->pool = pool;
            foundIn->turns = [NSMutableArray array];
            [heaps addObject:foundIn];
            firstByte = 0;
        }
        id<MTLTexture> texture = [found newTextureWithDescriptor:descriptor offset:(NSUInteger)firstByte];
        if (texture) {
            SeamsTurn *turn = [SeamsTurn new];
            turn->texture = texture;
            turn->firstStage = firstStage;
            turn->lastStage = lastStage;
            turn->firstByte = firstByte;
            turn->byteCount = needed.size;
            [foundIn->turns addObject:turn];
        }
        return texture;
    }
}

// 64-bit texture atomics are from Apple9 (the M3) on, and Metal ends the process where a texture asks for
// them on an older GPU. The programs converted for one take locks instead (`Target::has_wide_atomics`).
static MTLTextureUsage usageTheDeviceHas(id<MTLDevice> device, MTLPixelFormat format, MTLTextureUsage usage) {
    BOOL lacksAtomics = format == MTLPixelFormatRG32Uint && ![device supportsFamily:MTLGPUFamilyApple9];
    return lacksAtomics ? usage & ~MTLTextureUsageShaderAtomic : usage;
}

id<MTLTexture> seamsMakeTargetTexture(id<MTLDevice> device, const uint64_t words[GRAPHICS_LAYER_TARGET_TEXTURE_WORD_COUNT],
                                      SeamsTargetTextureStatus *status) {
    MTLTextureType type = (MTLTextureType)words[GRAPHICS_LAYER_TARGET_TEXTURE_TYPE];
    NSUInteger width = (NSUInteger)words[GRAPHICS_LAYER_TARGET_TEXTURE_WIDTH], height = (NSUInteger)words[GRAPHICS_LAYER_TARGET_TEXTURE_HEIGHT];
    NSUInteger layerCount = (NSUInteger)words[GRAPHICS_LAYER_TARGET_TEXTURE_LAYER_COUNT];
    NSUInteger mipCount = (NSUInteger)words[GRAPHICS_LAYER_TARGET_TEXTURE_MIP_COUNT];
    MTLTextureUsage usage = (MTLTextureUsage)words[GRAPHICS_LAYER_TARGET_TEXTURE_USAGE];
    BOOL isFlat = type == MTLTextureType2D && layerCount == 1;
    BOOL isAnArray = type == MTLTextureType2DArray && layerCount >= 1;
    BOOL isAVolume = type == MTLTextureType3D && layerCount == 1;
    NSUInteger depth = (NSUInteger)words[GRAPHICS_LAYER_TARGET_TEXTURE_DEPTH];
    if ((!isFlat && !isAnArray && !isAVolume) || (!isAVolume && depth != 1)) {
        *status = SeamsTargetTextureOfATypeNotMade;
        return nil;
    }
    if (width == 0 || height == 0 || depth == 0 || mipCount == 0 || mipCount > mipCountOfAnExtent(width, height, depth)) {
        *status = SeamsTargetTextureOfAnExtentNotMade;
        return nil;
    }
    id<MTLBuffer> buffer = (__bridge id<MTLBuffer>)(void *)(uintptr_t)words[GRAPHICS_LAYER_TARGET_TEXTURE_BUFFER];
    if (!(usage & kUsagesThatWrite) || (usage & ~kUsagesMade) ||
        words[GRAPHICS_LAYER_TARGET_TEXTURE_STORAGE_MODE] != (buffer ? buffer.storageMode : MTLStorageModePrivate)) {
        *status = SeamsTargetTextureOfAUsageOrStorageNotMade;
        return nil;
    }
    NSUInteger sampleCount = (NSUInteger)words[GRAPHICS_LAYER_TARGET_TEXTURE_SAMPLE_COUNT];
    BOOL isACount = sampleCount == 1 || sampleCount == 2 || sampleCount == 4 || sampleCount == 8;
    BOOL ofSamples = sampleCount > 1;
    if (!isACount || (ofSamples && (isAVolume || mipCount != 1 || (usage & (MTLTextureUsageShaderWrite | MTLTextureUsageShaderAtomic)) ||
                                    ![device supportsTextureSampleCount:sampleCount]))) {
        *status = SeamsTargetTextureOfSamplesNotMade;
        return nil;
    }
    MTLTextureDescriptor *descriptor = [MTLTextureDescriptor new];
    descriptor.textureType = !ofSamples ? type : isFlat ? MTLTextureType2DMultisample : MTLTextureType2DMultisampleArray;
    descriptor.pixelFormat = (MTLPixelFormat)words[GRAPHICS_LAYER_TARGET_TEXTURE_PIXEL_FORMAT];
    descriptor.width = width;
    descriptor.height = height;
    descriptor.depth = depth;
    descriptor.arrayLength = layerCount;
    descriptor.mipmapLevelCount = mipCount;
    descriptor.sampleCount = sampleCount;
    descriptor.usage = usageTheDeviceHas(device, descriptor.pixelFormat, usage);
    descriptor.storageMode = buffer ? buffer.storageMode : MTLStorageModePrivate;
    // The order of the work on a texture is said by whoever records it (barriers of the
    // lists), as for every texture a Metal 4 list names; Metal is not asked to track it.
    descriptor.hazardTrackingMode = MTLHazardTrackingModeUntracked;
    if (buffer) {
        NSUInteger firstByte = (NSUInteger)words[GRAPHICS_LAYER_TARGET_TEXTURE_FIRST_BYTE];
        NSUInteger rowByteCount = (NSUInteger)words[GRAPHICS_LAYER_TARGET_TEXTURE_ROW_BYTE_COUNT];
        if (!isFlat || mipCount != 1 || ofSamples || !rowsLieIn(buffer, descriptor.pixelFormat, firstByte, rowByteCount, height)) {
            *status = SeamsTargetTextureOfRowsNotMade;
            return nil;
        }
        id<MTLTexture> inItsRows = [buffer newTextureWithDescriptor:descriptor offset:firstByte bytesPerRow:rowByteCount];
        seamsMemoryNote(SeamsMemoryTargetsOverBuffers, inItsRows, device, 0);
        *status = inItsRows ? SeamsTargetTextureMade : SeamsTargetTextureRefusedByTheDevice;
        return inItsRows;
    }
    id<MTLTexture> texture = textureThatTakesTurns(device, descriptor, words);
    if (texture) {
        *status = SeamsTargetTextureMade;
        return texture;
    }
    texture = [device newTextureWithDescriptor:descriptor];
    seamsMemoryNote(SeamsMemoryTargets, texture, device, texture.allocatedSize);
    *status = texture ? SeamsTargetTextureMade : SeamsTargetTextureRefusedByTheDevice;
    return texture;
}
