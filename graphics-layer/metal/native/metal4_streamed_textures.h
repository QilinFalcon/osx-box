// A texture whose levels come and go while it lives: made once from the description the layer
// hands over in words (`src/streamed_texture.rs`), read through views that begin at a level,
// with pages of a heap of tiles (`metal4_tile_heaps.h`) given to a level and taken from it.
//
// A texture no larger than one tile, all levels together, is made plain with all its memory:
// a sparse one costs a tile at the least, so it could save nothing. The tile's size is the
// device's. Flat textures of one layer or of several, and volumes; a streamed texture of another
// kind is not made. A volume is always plain: the game holds one whole or not at all, so its
// levels never come and go. Of a texture of layers every layer has its own pages for a level and its own tail
// (asked of the device in a trial since deleted: `TEXTURE-LOADING.md` 7.16), and a level changes for all layers at once.
//
// The order is the caller's: bytes are copied into a level after its pages were given, in a
// command buffer whose work waits for the queue's changes of pages (a barrier after
// `MTLStageResourceState`), and pages are taken only when the last list that could read the
// level has run.
#pragma once
#import <Metal/Metal.h>

// The words of a description, in their order.
enum {
    GRAPHICS_LAYER_STREAMED_TEXTURE_PIXEL_FORMAT = 0,
    GRAPHICS_LAYER_STREAMED_TEXTURE_WIDTH = 1,
    GRAPHICS_LAYER_STREAMED_TEXTURE_HEIGHT = 2,
    GRAPHICS_LAYER_STREAMED_TEXTURE_MIP_COUNT = 3,
    GRAPHICS_LAYER_STREAMED_TEXTURE_LAYER_COUNT = 4,
    // The slices of a volume; 1 for a flat texture.
    GRAPHICS_LAYER_STREAMED_TEXTURE_DEPTH = 5,
    GRAPHICS_LAYER_STREAMED_TEXTURE_WORD_COUNT = 6,
};

typedef enum SeamsStreamedTextureStatus {
    SeamsStreamedTextureMade = 0,
    // No texel, no layer, no slice, a volume of layers, or more mips than the extent has.
    SeamsStreamedTextureOfAnExtentNotMade = 1,
    // A page size that is none of Metal's.
    SeamsStreamedTextureOfAPageSizeNotMade = 2,
    // Larger than a tile on a device that gives no pages of a heap to a texture. What stands in
    // for it there (a plain texture with all levels) is not built.
    SeamsStreamedTextureNeedsPagesTheDeviceDoesNotGive = 3,
    SeamsStreamedTextureRefusedByTheDevice = 4,
} SeamsStreamedTextureStatus;

// What was made, as the device says it. All zero but the status where nothing was.
typedef struct SeamsStreamedTextureMadeAs {
    SeamsStreamedTextureStatus status;
    // False: a plain texture with all its memory; no level of it is given or taken pages.
    bool isSparse;
    // The size of a tile in texels of this format.
    uint32_t tileWidth, tileHeight;
    // The levels from this one on share the tail: pages are given to them together, as this
    // level. The count of mips where there is no tail.
    uint32_t firstLevelInTheTail;
    // Of one layer.
    uint32_t tailTileCount;
} SeamsStreamedTextureMadeAs;

// `overPages`: its tiles will be pages that hold its bytes already (`seamsMapPagesOfATexture`), so
// it is sparse whatever its size.
id<MTLTexture> seamsMakeStreamedTexture(id<MTLDevice> device, const uint64_t words[GRAPHICS_LAYER_STREAMED_TEXTURE_WORD_COUNT],
                                        uint32_t pageKibibyteCount, bool overPages, SeamsStreamedTextureMadeAs *madeAs);

// The same of a texture this file made with that page size, asked of the texture again: for
// whoever keeps the texture and not what was said of it.
SeamsStreamedTextureMadeAs seamsHowAStreamedTextureWasMade(id<MTLDevice> device, id<MTLTexture> texture, uint32_t pageKibibyteCount);

// How many tiles `level` takes, all its layers together: of a level above the tail its own, of
// the tail's first level the tail's. 0 for a plain texture, for a level inside the tail and for
// none.
uint32_t seamsTileCountOfALevel(id<MTLTexture> texture, const SeamsStreamedTextureMadeAs *madeAs, uint32_t level);

// A level and the first of the tiles of a heap it gets, as many as `seamsTileCountOfALevel` says:
// one layer's after the other's.
typedef struct SeamsTilesOfALevel {
    uint32_t level;
    uint32_t firstTile;
} SeamsTilesOfALevel;

// One change of the pages of a texture, in one call of the queue's: every level of `gives` gets
// its tiles of `heap`, every level of `takenLevels` loses its pages (what reads it afterwards
// reads nothing). A change of the queue's own; work that reads or writes a level waits for it
// by its barrier. Levels that take no tiles are left out; with nothing left the queue is not
// called. `heap` may be nil where nothing is given. Returns how many levels changed, or 0 where
// there was no memory for the change.
//
// A copy into a level that got its tiles here is work of a list (GRAPHICS_LAYER_COMMAND_COPY_BUFFER_TO_TEXTURE)
// behind a barrier of the list after the queue's MTLStageResourceState.
uint32_t seamsChangeTheTilesOfATexture(id<MTL4CommandQueue> queue, id<MTLTexture> texture, const SeamsStreamedTextureMadeAs *madeAs,
                                       id<MTLHeap> heap, const SeamsTilesOfALevel *gives, uint32_t giveCount,
                                       const uint32_t *takenLevels, uint32_t takeCount);

// Tiles of a level, a box of them, and the first of the pages they are, one row of the box after
// the other. `section` (a buffer that fills its placement heap) has the pages; of the tail the
// box is one row.
typedef struct SeamsPagesOfABox {
    uint32_t level, x, y, width, height, firstPage;
    uint64_t section;
} SeamsPagesOfABox;

// False, and nothing is mapped, where a section has no heap or not those pages.
bool seamsMapPagesOfATexture(id<MTL4CommandQueue> queue, id<MTLTexture> texture, const SeamsPagesOfABox *boxes, uint64_t count);

// The view an entry of a streamed texture holds: the levels from `firstLevel` on, so that a
// program sees the size of that level as the texture's, with every layer. Nil for a level the
// texture has not.
id<MTLTexture> seamsViewOfAStreamedTextureFrom(id<MTLTexture> texture, uint32_t firstLevel);
