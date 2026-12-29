// The copies of a compute list that read or write a buffer (src/list.rs: CopyBuffer,
// CopyBufferToTexture, CopyTextureToBuffer): checked against the buffers
// and textures the host knows, then encoded as work of the blit stage. For the native files of
// this folder only.
//
// A list names bytes of a buffer by the buffer's handle (SeamsHost.buffer) and their first
// byte in it. A copy is refused (GRAPHICS_LAYER_LIST_UNKNOWN_BUFFER) when the host does not know the
// buffer or the bytes go on past its end, and (GRAPHICS_LAYER_LIST_BUFFERS_DO_NOT_FIT_THE_COPY) when it
// would read bytes it writes.
//
// Between a buffer and a texture a box of one level is copied, row after row of
// `rowByteCount` bytes and image after image of `imageByteCount`, as Metal lays a box in
// bytes. Refused with GRAPHICS_LAYER_LIST_TEXTURES_DO_NOT_FIT_THE_COPY: a texture that is multisampled,
// memoryless or for a drawable alone, or holds depth or stencil, or is of a format whose bytes
// are not known here; a slice or level there is none of; a box that leaves its level or, in a
// format of blocks, ends inside a block and not at the far edge; rows shorter than the box's,
// or not whole blocks; images shorter than the box's rows, or not whole rows.
#pragma once
#import "metal4_list_words.h"

NS_ASSUME_NONNULL_BEGIN

static inline bool seamsIsABufferCopy(const SeamsCommand *command) {
    return command->kind == GRAPHICS_LAYER_COMMAND_COPY_BUFFER || command->kind == GRAPHICS_LAYER_COMMAND_COPY_BUFFER_TO_TEXTURE || command->kind == GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_TO_BUFFER;
}

// Only for a command of one of the three kinds.
SeamsListStatus seamsCheckBufferCopy(const SeamsCommand *command, const SeamsHost *host);

// Only for a command that was checked.
void seamsEncodeBufferCopy(id<MTL4ComputeCommandEncoder> encoder, const SeamsCommand *command, const SeamsHost *host);

NS_ASSUME_NONNULL_END
