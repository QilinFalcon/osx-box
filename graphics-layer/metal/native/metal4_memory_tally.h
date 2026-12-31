// What the layer's own Metal objects hold, by kind: a line every ten seconds into the file named by
// `GRAPHICS_LAYER_MEMORY_REPORT`. Without that name nothing is kept and a note is one load and a branch.
#import <Metal/Metal.h>

typedef enum {
    SeamsMemorySections,
    SeamsMemoryRanges,
    SeamsMemoryOverTheGamesPages,
    SeamsMemoryTargets,
    SeamsMemoryTargetsOverBuffers,
    SeamsMemoryStreamedTextures,
    SeamsMemoryTileHeaps,
    SeamsMemoryHeapTextures,
    SeamsMemoryStaging,
    SeamsMemoryUploadBlocks,
    SeamsMemoryScratch,
    SeamsMemoryRayStructures,
    SeamsMemorySharedBuffers,
    SeamsMemoryFramesBetween,
    SeamsMemoryScreen,
    SeamsMemoryTargetsThatTakeTurns,
    SeamsMemoryKindCount,
} SeamsMemoryKind;

/// `made` is counted with `byteCount` until it is deallocated. Nil is not counted.
void seamsMemoryNote(SeamsMemoryKind kind, id made, id<MTLDevice> device, uint64_t byteCount);

/// A command allocator, whose memory grows with what is recorded: the line says what all of them hold now.
void seamsMemoryWatchAnAllocator(id<MTL4CommandAllocator> allocator, id<MTLDevice> device);
