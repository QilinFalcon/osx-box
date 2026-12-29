// The copies between textures of a compute list (src/list.rs: CopyTexture, CopyTextureLevel,
// CopyTextureBox, CopyTextureBoxAsBytes): checked against the textures the host knows, then
// encoded as work of the blit stage. For the native files of this folder only.
//
// What a copy is refused for, beyond its words (GRAPHICS_LAYER_LIST_TEXTURES_DO_NOT_FIT_THE_COPY): the
// two are not of one pixel format; one is multisampled, memoryless or for a drawable alone; a
// slice or level there is none of; levels of different sizes for a whole level, or textures of
// different kinds, sizes or counts of levels and slices for a whole texture; a box that leaves
// its source level or, placed at its origin, its target level; and in a format of blocks a
// corner of a box that is neither a corner of a block nor at the far edge of its level.
// Boxes are written for plain formats and the BC formats (blocks of four by four); a box in
// another format of blocks is refused.
//
// A box as bytes is the copy between two formats, which Metal makes between no two textures:
// the box is read into a buffer and the buffer written into the target. Both formats are plain
// or BC, and a texel or block of the one takes the bytes of a texel or block of the other. One
// side may instead be a plane of a format of depth or stencil, whose texels lie in the buffer
// as their numbers alone (two bytes of a depth of 16 bits, four of a depth of floats, one of
// stencil; of a format with both planes the one that fits the other side's bytes); never both
// sides. So many blocks as the source's box holds are written from the
// target's origin; where they reach past the far edge of the target's level, inside their
// last block, they end at the edge (the last block of a small level). Refused as the other
// boxes are, and with GRAPHICS_LAYER_LIST_NO_SCRATCH_FOR_THE_COPY if the host has no scratch.
#pragma once
#import "metal4_list_words.h"

NS_ASSUME_NONNULL_BEGIN

static inline bool seamsIsATextureCopy(const SeamsCommand *command) {
    return command->kind == GRAPHICS_LAYER_COMMAND_COPY_TEXTURE || command->kind == GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_LEVEL ||
           command->kind == GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_BOX || command->kind == GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_BOX_AS_BYTES;
}

// Only for a command of one of the four kinds.
SeamsListStatus seamsCheckTextureCopy(const SeamsCommand *command, const SeamsHost *host);

// Only for a command that was checked: the bytes of scratch it needs, 0 unless it goes through
// bytes, and for one that does the size of the box it writes in its target.
size_t seamsScratchByteCountOfTextureCopy(const SeamsCommand *command, const SeamsHost *host);
MTLSize seamsWrittenSizeOfTextureCopyAsBytes(const SeamsCommand *command, const SeamsHost *host);

// The scratch all copies of a checked list need together: one after the other they use the
// same bytes, so it is the most any of them needs.
size_t seamsScratchByteCountOfList(const uint64_t *words, size_t wordCount, const SeamsHost *host);

// Only for a command that was checked. `scratch`: of at least the bytes the copy needs; not
// read for a copy that needs none. A copy through bytes orders its two blits itself; a later
// use of the scratch needs a barrier between blits in front of it.
void seamsEncodeTextureCopy(id<MTL4ComputeCommandEncoder> encoder, const SeamsCommand *command, const SeamsHost *host,
                            id<MTLBuffer> _Nullable scratch);

NS_ASSUME_NONNULL_END
