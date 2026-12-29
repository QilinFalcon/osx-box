// The words of a recorded list, whatever its commands are: the header and how a command and
// its operands are laid out (src/words.rs). For the native files of this folder only.
#pragma once
#import "metal4_encoder.h"
#import "metal4_where_a_commit_is.h"

NS_ASSUME_NONNULL_BEGIN

enum { GRAPHICS_LAYER_HEADER_WORD_COUNT = 2, GRAPHICS_LAYER_OPERAND_COUNT_SHIFT = 32 };

typedef struct SeamsCommand {
    uint64_t kind;
    size_t operandCount;
    const uint64_t *operands;
} SeamsCommand;

// Walks the commands of a list. `position` counts words after the header.
typedef struct SeamsReader {
    const uint64_t *commandWords;
    size_t commandWordCount;
    size_t position;
} SeamsReader;

static inline SeamsListStatus seamsOpenList(const uint64_t *words, size_t wordCount, SeamsReader *reader) {
    if (wordCount < GRAPHICS_LAYER_HEADER_WORD_COUNT || words[0] != GRAPHICS_LAYER_LIST_FORMAT_MARK) return GRAPHICS_LAYER_LIST_NOT_A_LIST;
    if (words[1] != wordCount) return GRAPHICS_LAYER_LIST_WORD_COUNT_DIFFERS;
    *reader = (SeamsReader){words + GRAPHICS_LAYER_HEADER_WORD_COUNT, wordCount - GRAPHICS_LAYER_HEADER_WORD_COUNT, 0};
    return GRAPHICS_LAYER_LIST_OK;
}

static inline bool seamsAtEnd(const SeamsReader *reader) { return reader->position == reader->commandWordCount; }

static inline SeamsListStatus seamsNextCommand(SeamsReader *reader, SeamsCommand *command) {
    uint64_t head = reader->commandWords[reader->position];
    size_t operandCount = (size_t)(head >> GRAPHICS_LAYER_OPERAND_COUNT_SHIFT);
    if (operandCount > reader->commandWordCount - reader->position - 1) return GRAPHICS_LAYER_LIST_TRUNCATED;
    seamsNoteACommand(reader->position, head & ((1ull << GRAPHICS_LAYER_OPERAND_COUNT_SHIFT) - 1));
    *command = (SeamsCommand){head & ((1ull << GRAPHICS_LAYER_OPERAND_COUNT_SHIFT) - 1), operandCount,
                              reader->commandWords + reader->position + 1};
    reader->position += 1 + operandCount;
    return GRAPHICS_LAYER_LIST_OK;
}

// An address the list left open for whoever submits it (of a record of counts, an index buffer
// or a vertex buffer) and that nobody filled in is an empty word. Such a list is sound; the
// encoders leave out what would read the address, and the word never reaches Metal.
static inline bool seamsAddressIsFilled(uint64_t address) { return address != 0; }

// Threads per threadgroup: three counts that fit 32 bits and are not zero.
static inline bool seamsAreThreadCounts(const uint64_t *counts) {
    for (size_t axis = 0; axis < 3; axis++)
        if (counts[axis] == 0 || counts[axis] > UINT32_MAX) return false;
    return true;
}

static inline MTLSize seamsSizeOf(const uint64_t *counts) { return MTLSizeMake(counts[0], counts[1], counts[2]); }

static inline bool seamsIsPlacedInUpload(uint64_t offset, size_t uploadByteCount) {
    return offset < uploadByteCount && offset % GRAPHICS_LAYER_UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT == 0;
}

NS_ASSUME_NONNULL_END
