// Memory the GPU reads as the CPU has it: a buffer over pages that are somebody's already, and
// a texture buffer that shows bytes of a buffer in a format.
// Nothing here knows whose the pages are or how long anything stands: whoever asks holds what
// is made.
#pragma once
#import <Metal/Metal.h>

typedef enum SeamsBufferOverPagesStatus {
    SeamsBufferOverPagesMade = 0,
    // No byte, or the range does not start and end on a page of this system.
    SeamsBufferOverPagesNotWholePages = 1,
    // Longer than the device's longest buffer.
    SeamsBufferOverPagesTooLongForTheDevice = 2,
    // The device gave none: a page of the range is not readable and writable.
    SeamsBufferOverPagesRefusedByTheDevice = 3,
    SeamsBufferOverPagesStatusCount = 4,
} SeamsBufferOverPagesStatus;

// A tile of a range of addresses and of the pages mapped into it.
enum { GRAPHICS_LAYER_TILE_OF_A_RANGE_BYTE_COUNT = 0x10000 };

// Zeroed pages of their own, shared with the CPU: one buffer over a whole placement heap, whose
// tiles a range of addresses can show. The buffer holds its heap (`buffer.heap`), and it is the
// heap that is made resident. Nil where the device gives none.
id<MTLBuffer> _Nullable seamsMakeASection(id<MTLDevice> _Nonnull device, uint64_t byteCount);

// Addresses for the GPU with no page behind them: a placement sparse buffer. A read where nothing
// is mapped gives 0, a write there is dropped. Nil where the device gives none, and past its
// longest buffer.
id<MTLBuffer> _Nullable seamsMakeARangeOfAddresses(id<MTLDevice> _Nonnull device, uint64_t byteCount);

typedef struct SeamsTilesMapped {
    uint64_t firstTile, tileCount, firstTileInTheSection;
} SeamsTilesMapped;

// The tiles of `range` show those of `section` once `queue` has done it, or nothing where
// there is no section. No two entries name the same tile. False, and nothing changes, where an entry
// runs past the end of either.
bool seamsMapTiles(id<MTL4CommandQueue> _Nonnull queue, id<MTLBuffer> _Nonnull range, id<MTLBuffer> _Nullable section,
                   const SeamsTilesMapped *_Nonnull tiles, size_t count);

// The buffer over `[address, address + byteCount)`: the same pages, no copy, shared with the
// CPU and without hazard tracking. Making one takes no memory and is no work of the GPU. The
// GPU goes on reading the pages the buffer was made over, whatever is mapped there afterwards.
id<MTLBuffer> _Nullable seamsMakeBufferOverPages(id<MTLDevice> _Nonnull device, uint64_t address, uint64_t byteCount,
                                                  SeamsBufferOverPagesStatus *_Nonnull status);

typedef enum SeamsTextureBufferStatus {
    SeamsTextureBufferMade = 0,
    // No texel, or the buffer does not hold that many from that byte.
    SeamsTextureBufferOutsideItsBuffer = 1,
    // The bytes begin where the device lets no texture buffer of the format begin.
    SeamsTextureBufferNotWhereOneCanBegin = 2,
    SeamsTextureBufferRefusedByTheDevice = 3,
    SeamsTextureBufferStatusCount = 4,
} SeamsTextureBufferStatus;

// A texture buffer of `texelCount` texels of `pixelFormat`, `texelByteCount` bytes each, over
// `buffer` from `byteOffset`, read by programs and with `written` also written by them. It
// shows the buffer's bytes and holds none of its own.
id<MTLTexture> _Nullable seamsMakeTextureBuffer(id<MTLBuffer> _Nonnull buffer, uint64_t byteOffset, uint64_t texelCount,
                                                 uint64_t texelByteCount, MTLPixelFormat pixelFormat, bool written,
                                                 SeamsTextureBufferStatus *_Nonnull status);
