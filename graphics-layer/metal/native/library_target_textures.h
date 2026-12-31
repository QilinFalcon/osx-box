// The entries of the layer's native library (library.h) for the textures the GPU writes: a
// whole texture from the layer's description (metal4_target_textures.h), and a view of some
// levels and slices of it in a format of the view's own (of a texture of samples the view is
// of Metal's type of samples for the flat type or the array asked). Each makes one object as it is told
// and decides nothing.
//
// A texture is resident from its making and is given back through GRAPHICS_LAYER_LIBRARY_GIVE_BACK.
// A view is no allocation of its own: whoever made it lets it go
// (GRAPHICS_LAYER_LIBRARY_LET_A_VIEW_GO) when no list that names it can still run, before its texture.
#pragma once
#include <stdint.h>

enum {
    GRAPHICS_LAYER_LIBRARY_TARGET_TEXTURE = 21,
    GRAPHICS_LAYER_LIBRARY_VIEW_OF_A_TARGET_TEXTURE = 22,
};

enum { GRAPHICS_LAYER_LIBRARY_TARGET_TEXTURE_WORD_COUNT = 17 };

typedef struct SeamsLibraryTargetTexture {
    uint64_t words[GRAPHICS_LAYER_LIBRARY_TARGET_TEXTURE_WORD_COUNT];
    // SeamsTargetTextureStatus; `texture` is 0 unless it is 0.
    uint64_t status, texture, resourceId;
} SeamsLibraryTargetTexture;

typedef enum SeamsLibraryTargetViewStatus {
    SeamsLibraryTargetViewMade = 0,
    // No texture, or levels or slices the texture does not have.
    SeamsLibraryTargetViewOutsideItsTexture = 1,
    // Neither a flat view of one slice nor an array of flat ones nor cubes; of a texture of
    // samples, anything but those two; of a volume, anything but a volume, and a volume of
    // anything else.
    SeamsLibraryTargetViewOfATypeNotMade = 2,
    // Another format than the texture's, of a texture not made to be seen in one.
    SeamsLibraryTargetViewOfATextureSeenInItsFormatOnly = 3,
    SeamsLibraryTargetViewRefusedByTheDevice = 4,
} SeamsLibraryTargetViewStatus;

typedef struct SeamsLibraryViewOfATargetTexture {
    uint64_t texture, pixelFormat, textureType, firstLevel, levelCount, firstSlice, sliceCount;
    // Not 0: whoever reads through the view finds the texture's first component in the
    // second, 0 in the first and third and 1 in the fourth (MTLTextureSwizzleChannels).
    uint64_t firstComponentAsTheSecond;
    // SeamsLibraryTargetViewStatus; `view` is 0 unless it is 0.
    uint64_t status, view, resourceId;
} SeamsLibraryViewOfATargetTexture;

int32_t graphics_layer_library_target_texture(void *words);
int32_t graphics_layer_library_view_of_a_target_texture(void *words);
