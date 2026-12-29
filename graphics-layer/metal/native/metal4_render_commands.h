// The render commands a list of either sort may hold: the arguments of each stage and mesh
// threadgroups by given counts. Shared by the list that is encoded into a pass the host has
// open (metal4_encoder.m) and the list that is a whole pass (metal4_pass_encoder.m). For the
// native files of this folder only.
#pragma once
#import "metal4_list_words.h"

NS_ASSUME_NONNULL_BEGIN

static const MTLRenderStages seamsRenderStages[GRAPHICS_LAYER_RENDER_STAGE_COUNT] = {
    [GRAPHICS_LAYER_RENDER_STAGE_VERTEX] = MTLRenderStageVertex,
    [GRAPHICS_LAYER_RENDER_STAGE_FRAGMENT] = MTLRenderStageFragment,
    [GRAPHICS_LAYER_RENDER_STAGE_MESH] = MTLRenderStageMesh,
    [GRAPHICS_LAYER_RENDER_STAGE_OBJECT] = MTLRenderStageObject,
};

// The argument tables of one render encoder, one per stage in the order of the stages, and
// which of them this list has set on the encoder.
typedef struct SeamsStageTables {
    id<MTL4ArgumentTable> _Nonnull const __unsafe_unretained *_Nonnull tables;
    bool isSet[GRAPHICS_LAYER_RENDER_STAGE_COUNT];
} SeamsStageTables;

// The table of a stage, set on the encoder the first time the list names the stage.
static inline id<MTL4ArgumentTable> seamsTableOfStage(id<MTL4RenderCommandEncoder> encoder, SeamsStageTables *stageTables,
                                                      size_t stage) {
    id<MTL4ArgumentTable> table = stageTables->tables[stage];
    if (!stageTables->isSet[stage]) [encoder setArgumentTable:table atStages:seamsRenderStages[stage]];
    stageTables->isSet[stage] = true;
    return table;
}

// Whether the words name a render stage and a place of its argument table that its programs read.
static inline bool seamsStageReadsPlace(uint64_t stage, uint64_t place) {
    if (stage >= GRAPHICS_LAYER_RENDER_STAGE_COUNT) return false;
    if (place < GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT) return true;
    if (place == GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_GEOMETRY_DRAW || place == GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_GEOMETRY_VERTEX_BUFFERS)
        return stage == GRAPHICS_LAYER_RENDER_STAGE_OBJECT;
    if (place == GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_GEOMETRY_DRAW_INFO) return stage == GRAPHICS_LAYER_RENDER_STAGE_OBJECT || stage == GRAPHICS_LAYER_RENDER_STAGE_MESH;
    return false;
}

// A command of a compute list is refused as such; a kind this file does not know is unknown.
static inline SeamsListStatus seamsCheckRenderCommand(const SeamsCommand *command, size_t uploadByteCount) {
    switch (command->kind) {
    case GRAPHICS_LAYER_COMMAND_SET_STAGE_ARGUMENT_ADDRESS:
    case GRAPHICS_LAYER_COMMAND_SET_STAGE_ARGUMENT_TO_UPLOAD: {
        if (command->operandCount != 3) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        bool named = seamsStageReadsPlace(command->operands[0], command->operands[1]);
        bool placed = command->kind == GRAPHICS_LAYER_COMMAND_SET_STAGE_ARGUMENT_ADDRESS ||
                      seamsIsPlacedInUpload(command->operands[2], uploadByteCount);
        return named && placed ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_BAD_OPERAND;
    }
    case GRAPHICS_LAYER_COMMAND_DRAW_MESH_THREADGROUPS:
        if (command->operandCount != 9) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        for (size_t axis = 0; axis < 3; axis++)
            if (command->operands[axis] > UINT32_MAX) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
        return seamsAreThreadCounts(command->operands + 3) && seamsAreThreadCounts(command->operands + 6) ? GRAPHICS_LAYER_LIST_OK
                                                                                                          : GRAPHICS_LAYER_LIST_BAD_OPERAND;
    case GRAPHICS_LAYER_COMMAND_SET_COMPUTE_PIPELINE:
    case GRAPHICS_LAYER_COMMAND_SET_ARGUMENT_ADDRESS:
    case GRAPHICS_LAYER_COMMAND_SET_ARGUMENT_TO_UPLOAD:
    case GRAPHICS_LAYER_COMMAND_BARRIER:
    case GRAPHICS_LAYER_COMMAND_DISPATCH:
        return GRAPHICS_LAYER_LIST_COMMAND_OF_ANOTHER_ENCODER;
    default:
        return GRAPHICS_LAYER_LIST_UNKNOWN_COMMAND;
    }
}

// Only called for a command that `seamsCheckRenderCommand` found sound.
static inline void seamsEncodeRenderCommand(id<MTL4RenderCommandEncoder> encoder, SeamsStageTables *stageTables,
                                            const SeamsCommand *command, SeamsListUpload upload) {
    switch (command->kind) {
    case GRAPHICS_LAYER_COMMAND_SET_STAGE_ARGUMENT_ADDRESS:
    case GRAPHICS_LAYER_COMMAND_SET_STAGE_ARGUMENT_TO_UPLOAD: {
        bool fromUpload = command->kind == GRAPHICS_LAYER_COMMAND_SET_STAGE_ARGUMENT_TO_UPLOAD;
        MTLGPUAddress address = fromUpload ? upload.gpuAddress + command->operands[2] : command->operands[2];
        id<MTL4ArgumentTable> table = seamsTableOfStage(encoder, stageTables, (size_t)command->operands[0]);
        [table setAddress:address atIndex:(NSUInteger)command->operands[1]];
        break;
    }
    case GRAPHICS_LAYER_COMMAND_DRAW_MESH_THREADGROUPS: {
        MTLSize threadgroups = seamsSizeOf(command->operands);
        if (threadgroups.width && threadgroups.height && threadgroups.depth)
            [encoder drawMeshThreadgroups:threadgroups
                threadsPerObjectThreadgroup:seamsSizeOf(command->operands + 3)
                  threadsPerMeshThreadgroup:seamsSizeOf(command->operands + 6)];
        break;
    }
    }
}

NS_ASSUME_NONNULL_END
