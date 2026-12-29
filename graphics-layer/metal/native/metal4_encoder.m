#import "metal4_encoder.h"
#import "metal4_buffer_copies.h"
#import "metal4_list_words.h"
#import "metal4_ray_structures.h"
#import "metal4_render_commands.h"
#import "metal4_texture_copies.h"

static const MTLStages knownStages = MTLStageVertex | MTLStageFragment | MTLStageObject | MTLStageMesh | MTLStageDispatch |
                                     MTLStageBlit | MTLStageAccelerationStructure |
                                      MTLStageResourceState;
static const MTL4VisibilityOptions knownVisibility = MTL4VisibilityOptionDevice | MTL4VisibilityOptionResourceAlias;

static SeamsListStatus checkBarrier(const SeamsCommand *command) {
    if (command->operandCount != 4) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
    uint64_t scope = command->operands[0], visibility = command->operands[3];
    bool scopeKnown = scope == GRAPHICS_LAYER_BARRIER_QUEUE_TO_ENCODER || scope == GRAPHICS_LAYER_BARRIER_ENCODER_TO_ENCODER ||
                      scope == GRAPHICS_LAYER_BARRIER_ENCODER_TO_QUEUE;
    bool stagesKnown = !(command->operands[1] & ~(uint64_t)knownStages) && !(command->operands[2] & ~(uint64_t)knownStages);
    bool visibilityKnown = (visibility & MTL4VisibilityOptionDevice) && !(visibility & ~(uint64_t)knownVisibility);
    return scopeKnown && stagesKnown && visibilityKnown ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_BAD_OPERAND;
}

static bool holdsInUpload(uint64_t offset, size_t byteCount, size_t uploadByteCount) {
    return seamsIsPlacedInUpload(offset, uploadByteCount) && byteCount <= uploadByteCount - offset;
}

// A piece the GPU writes shares no stretch of the alignment with a piece written for it.
static bool holdsApartInUpload(uint64_t offset, size_t byteCount, size_t uploadByteCount) {
    return offset % GRAPHICS_LAYER_BOUNDED_RECORD_ALIGNMENT_BYTE_COUNT == 0 && holdsInUpload(offset, byteCount, uploadByteCount);
}

// `pipelineIsSet` follows the list: a dispatch needs a pipeline set before it.
static SeamsListStatus checkCommand(const SeamsCommand *command, size_t uploadByteCount, const SeamsHost *host, bool *pipelineIsSet,
                                    SeamsRayGeometries *rayGeometries) {
    if (seamsIsARayCommand(command)) return seamsCheckRayCommand(command, uploadByteCount, host, rayGeometries);
    switch (command->kind) {
    case GRAPHICS_LAYER_COMMAND_SET_COMPUTE_PIPELINE:
        if (command->operandCount != 1) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        if (!host->computePipeline(host->context, command->operands[0])) return GRAPHICS_LAYER_LIST_UNKNOWN_PIPELINE;
        *pipelineIsSet = true;
        return GRAPHICS_LAYER_LIST_OK;
    case GRAPHICS_LAYER_COMMAND_SET_ARGUMENT_ADDRESS:
        if (command->operandCount != 2) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        return command->operands[0] < GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_BAD_OPERAND;
    case GRAPHICS_LAYER_COMMAND_SET_ARGUMENT_TO_UPLOAD: {
        if (command->operandCount != 2) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        uint64_t offset = command->operands[1];
        bool placed = offset < uploadByteCount && offset % GRAPHICS_LAYER_UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT == 0;
        return command->operands[0] < GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT && placed ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_BAD_OPERAND;
    }
    case GRAPHICS_LAYER_COMMAND_BARRIER:
        return checkBarrier(command);
    case GRAPHICS_LAYER_COMMAND_DISPATCH:
        if (command->operandCount != 6) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        for (size_t axis = 0; axis < 3; axis++)
            if (command->operands[axis] > UINT32_MAX) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
        if (!seamsAreThreadCounts(command->operands + 3)) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
        return *pipelineIsSet ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_DISPATCH_WITHOUT_PIPELINE;
    case GRAPHICS_LAYER_COMMAND_DISPATCH_BY_A_BOUNDED_RECORD:
        if (command->operandCount != 4) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        if (!seamsAreThreadCounts(command->operands)) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
        if (!holdsApartInUpload(command->operands[3], GRAPHICS_LAYER_BOUNDED_RECORD_BYTE_COUNT, uploadByteCount)) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
        return *pipelineIsSet ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_DISPATCH_WITHOUT_PIPELINE;
    case GRAPHICS_LAYER_COMMAND_BOUND_A_RECORD: {
        if (command->operandCount != 4) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        if (!host->steps) return GRAPHICS_LAYER_LIST_NO_STEPS;
        const uint64_t *places = command->operands + 1;
        bool placed = holdsInUpload(places[0], GRAPHICS_LAYER_BOUND_PARAMETERS_BYTE_COUNT, uploadByteCount) &&
                      holdsApartInUpload(places[1], GRAPHICS_LAYER_BOUNDED_RECORD_BYTE_COUNT, uploadByteCount) &&
                      holdsApartInUpload(places[2], GRAPHICS_LAYER_THREADS_OF_THE_LIST_BYTE_COUNT, uploadByteCount) && places[1] != places[2];
        return placed ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_BAD_OPERAND;
    }
    case GRAPHICS_LAYER_COMMAND_COPY_TEXTURE:
    case GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_LEVEL:
    case GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_BOX:
    case GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_BOX_AS_BYTES:
        return seamsCheckTextureCopy(command, host);
    case GRAPHICS_LAYER_COMMAND_COPY_BUFFER:
    case GRAPHICS_LAYER_COMMAND_COPY_BUFFER_TO_TEXTURE:
    case GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_TO_BUFFER:
        return seamsCheckBufferCopy(command, host);
    case GRAPHICS_LAYER_COMMAND_SET_STAGE_ARGUMENT_ADDRESS:
    case GRAPHICS_LAYER_COMMAND_SET_STAGE_ARGUMENT_TO_UPLOAD:
    case GRAPHICS_LAYER_COMMAND_DRAW_MESH_THREADGROUPS:
        return GRAPHICS_LAYER_LIST_COMMAND_OF_ANOTHER_ENCODER;
    default:
        return GRAPHICS_LAYER_LIST_UNKNOWN_COMMAND;
    }
}

SeamsListStatus graphics_layer_metal4_check_compute_list(const uint64_t *words, size_t wordCount, size_t uploadByteCount,
                                                const SeamsHost *host) {
    SeamsReader reader;
    SeamsListStatus status = seamsOpenList(words, wordCount, &reader);
    bool pipelineIsSet = false;
    SeamsRayGeometries rayGeometries = {0};
    while (status == GRAPHICS_LAYER_LIST_OK && !seamsAtEnd(&reader)) {
        SeamsCommand command;
        status = seamsNextCommand(&reader, &command);
        if (status == GRAPHICS_LAYER_LIST_OK) status = checkCommand(&command, uploadByteCount, host, &pipelineIsSet, &rayGeometries);
    }
    // Geometries no build took.
    if (status == GRAPHICS_LAYER_LIST_OK && rayGeometries.count) status = GRAPHICS_LAYER_LIST_GEOMETRIES_DO_NOT_FIT_THE_BUILD;
    return status;
}

static void encodeBarrier(id<MTL4ComputeCommandEncoder> encoder, const SeamsCommand *command) {
    MTLStages after = (MTLStages)command->operands[1], before = (MTLStages)command->operands[2];
    MTL4VisibilityOptions visibility = (MTL4VisibilityOptions)command->operands[3];
    switch (command->operands[0]) {
    case GRAPHICS_LAYER_BARRIER_QUEUE_TO_ENCODER:
        [encoder barrierAfterQueueStages:after beforeStages:before visibilityOptions:visibility];
        break;
    case GRAPHICS_LAYER_BARRIER_ENCODER_TO_ENCODER:
        [encoder barrierAfterEncoderStages:after beforeEncoderStages:before visibilityOptions:visibility];
        break;
    case GRAPHICS_LAYER_BARRIER_ENCODER_TO_QUEUE:
        [encoder barrierAfterStages:after beforeQueueStages:before visibilityOptions:visibility];
        break;
    }
}

// The bounds that stand together from `command` on, `reader` behind it: one dispatch, the reader
// then behind the last of them. One that would read a record at an address nobody filled in is
// left out and counted, and the copy its dispatch reads stays zeros. False if the host has no
// memory for them.
static bool encodeBoundsOfRecords(id<MTL4ComputeCommandEncoder> encoder, SeamsCommand command, SeamsReader *reader, SeamsListUpload upload,
                                  const SeamsHost *host, size_t *skippedCount) {
    size_t most = 1;
    SeamsCommand next;
    for (SeamsReader ahead = *reader; !seamsAtEnd(&ahead); most++) {
        seamsNextCommand(&ahead, &next);
        if (next.kind != GRAPHICS_LAYER_COMMAND_BOUND_A_RECORD) break;
    }
    SeamsStepsOfAKernel bounds = seamsRoomForSteps(host->steps, most);
    if (!bounds.steps) return false;
    for (size_t index = 0; index < most; index++) {
        if (index) seamsNextCommand(reader, &command);
        const uint64_t *operands = command.operands;
        if (!seamsAddressIsFilled(operands[0])) {
            *skippedCount += 1;
            continue;
        }
        bounds.steps[bounds.count++] = (SeamsStep){.reads = operands[0],
                                                   .parameters = upload.gpuAddress + operands[1],
                                                   .results = upload.gpuAddress + operands[2],
                                                   .threadsOfTheList = upload.gpuAddress + operands[3]};
    }
    seamsEncodeSteps(host->steps, encoder, GRAPHICS_LAYER_STEP_BOUNDED_COPY_OF_A_DISPATCH_RECORD, &bounds);
    return true;
}

// Only called for a command of a list that was checked.
static void encodeCommand(id<MTL4ComputeCommandEncoder> encoder, id<MTL4ArgumentTable> argumentTable, const SeamsCommand *command,
                          SeamsListUpload upload, const SeamsHost *host, id<MTLBuffer> _Nullable scratch) {
    switch (command->kind) {
    case GRAPHICS_LAYER_COMMAND_SET_COMPUTE_PIPELINE:
        [encoder setComputePipelineState:host->computePipeline(host->context, command->operands[0])];
        break;
    case GRAPHICS_LAYER_COMMAND_SET_ARGUMENT_ADDRESS:
        [argumentTable setAddress:command->operands[1] atIndex:(NSUInteger)command->operands[0]];
        break;
    case GRAPHICS_LAYER_COMMAND_SET_ARGUMENT_TO_UPLOAD:
        [argumentTable setAddress:upload.gpuAddress + command->operands[1] atIndex:(NSUInteger)command->operands[0]];
        break;
    case GRAPHICS_LAYER_COMMAND_BARRIER:
        encodeBarrier(encoder, command);
        break;
    case GRAPHICS_LAYER_COMMAND_DISPATCH: {
        MTLSize threadgroups = seamsSizeOf(command->operands);
        if (threadgroups.width && threadgroups.height && threadgroups.depth)
            [encoder dispatchThreadgroups:threadgroups threadsPerThreadgroup:seamsSizeOf(command->operands + 3)];
        break;
    }
    case GRAPHICS_LAYER_COMMAND_DISPATCH_BY_A_BOUNDED_RECORD:
        [encoder dispatchThreadgroupsWithIndirectBuffer:upload.gpuAddress + command->operands[3]
                                  threadsPerThreadgroup:seamsSizeOf(command->operands)];
        break;
    case GRAPHICS_LAYER_COMMAND_COPY_TEXTURE:
    case GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_LEVEL:
    case GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_BOX:
        seamsEncodeTextureCopy(encoder, command, host, scratch);
        break;
    case GRAPHICS_LAYER_COMMAND_COPY_BUFFER:
    case GRAPHICS_LAYER_COMMAND_COPY_BUFFER_TO_TEXTURE:
    case GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_TO_BUFFER:
        seamsEncodeBufferCopy(encoder, command, host);
        break;
    case GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_BOX_AS_BYTES:
        // The scratch is one for the list: this copy waits for the blits that used it before.
        [encoder barrierAfterEncoderStages:MTLStageBlit beforeEncoderStages:MTLStageBlit visibilityOptions:MTL4VisibilityOptionDevice];
        seamsEncodeTextureCopy(encoder, command, host, scratch);
        break;
    }
}

SeamsListStatus graphics_layer_metal4_encode_compute_list(id<MTL4ComputeCommandEncoder> encoder, id<MTL4ArgumentTable> argumentTable,
                                                 const uint64_t *words, size_t wordCount, SeamsListUpload upload,
                                                 const SeamsHost *host, size_t *skippedDispatchCount) {
    *skippedDispatchCount = 0;
    SeamsListStatus status = graphics_layer_metal4_check_compute_list(words, wordCount, upload.byteCount, host);
    if (status != GRAPHICS_LAYER_LIST_OK) return status;
    size_t scratchByteCount = seamsScratchByteCountOfList(words, wordCount, host);
    id<MTLBuffer> scratch = scratchByteCount ? host->scratchBuffer(host->context, scratchByteCount) : nil;
    if (scratchByteCount && scratch.length < scratchByteCount) return GRAPHICS_LAYER_LIST_NO_SCRATCH_FOR_THE_COPY;
    SeamsReader reader;
    seamsOpenList(words, wordCount, &reader);
    [encoder setArgumentTable:argumentTable];
    uint64_t pipelineOfTheList = 0;
    // A kernel of the layer's left its own table and pipeline in the encoder.
    bool theListsOwnAreOut = false;
    SeamsRayGeometries rayGeometries = {0};
    while (!seamsAtEnd(&reader)) {
        SeamsCommand command;
        seamsNextCommand(&reader, &command);
        if (command.kind == GRAPHICS_LAYER_COMMAND_SET_COMPUTE_PIPELINE) pipelineOfTheList = command.operands[0];
        bool isADispatch = command.kind == GRAPHICS_LAYER_COMMAND_DISPATCH || command.kind == GRAPHICS_LAYER_COMMAND_DISPATCH_BY_A_BOUNDED_RECORD;
        if (isADispatch && theListsOwnAreOut) {
            [encoder setArgumentTable:argumentTable];
            [encoder setComputePipelineState:host->computePipeline(host->context, pipelineOfTheList)];
            theListsOwnAreOut = false;
        }
        if (command.kind == GRAPHICS_LAYER_COMMAND_MAKE_TRIANGLES || command.kind == GRAPHICS_LAYER_COMMAND_BOUND_A_RECORD) theListsOwnAreOut = true;
        if (seamsIsARayCommand(&command)) {
            seamsEncodeRayCommand(encoder, &command, upload, host, &rayGeometries);
        } else if (command.kind == GRAPHICS_LAYER_COMMAND_BOUND_A_RECORD) {
            if (!encodeBoundsOfRecords(encoder, command, &reader, upload, host, skippedDispatchCount)) return GRAPHICS_LAYER_LIST_NO_SCRATCH_FOR_THE_COPY;
        } else {
            encodeCommand(encoder, argumentTable, &command, upload, host, scratch);
        }
        bool isWork = command.kind != GRAPHICS_LAYER_COMMAND_SET_COMPUTE_PIPELINE && command.kind != GRAPHICS_LAYER_COMMAND_SET_ARGUMENT_ADDRESS &&
                      command.kind != GRAPHICS_LAYER_COMMAND_SET_ARGUMENT_TO_UPLOAD && command.kind != GRAPHICS_LAYER_COMMAND_BARRIER;
        if (host->encoded && (isWork || command.kind == GRAPHICS_LAYER_COMMAND_BARRIER)) {
            id<MTL4ComputeCommandEncoder> behind = host->encoded(host->context, encoder, command.kind, pipelineOfTheList);
            if (behind != encoder) theListsOwnAreOut = true;
            encoder = behind;
        }
    }
    return GRAPHICS_LAYER_LIST_OK;
}

MTLStages graphics_layer_metal4_stages_of_compute_list(const uint64_t *words, size_t wordCount) {
    SeamsReader reader;
    SeamsListStatus status = seamsOpenList(words, wordCount, &reader);
    MTLStages stages = 0;
    while (status == GRAPHICS_LAYER_LIST_OK && !seamsAtEnd(&reader)) {
        SeamsCommand command;
        status = seamsNextCommand(&reader, &command);
        if (status != GRAPHICS_LAYER_LIST_OK) return 0;
        if (seamsIsATextureCopy(&command) || seamsIsABufferCopy(&command)) stages |= MTLStageBlit;
        else if (command.kind == GRAPHICS_LAYER_COMMAND_MAKE_TRIANGLES) stages |= MTLStageDispatch;
        else if (seamsIsARayCommand(&command)) stages |= MTLStageAccelerationStructure;
        else if (command.kind != GRAPHICS_LAYER_COMMAND_BARRIER) stages |= MTLStageDispatch;
    }
    return status == GRAPHICS_LAYER_LIST_OK ? stages : 0;
}

SeamsListStatus graphics_layer_metal4_check_render_list(const uint64_t *words, size_t wordCount, size_t uploadByteCount) {
    SeamsReader reader;
    SeamsListStatus status = seamsOpenList(words, wordCount, &reader);
    while (status == GRAPHICS_LAYER_LIST_OK && !seamsAtEnd(&reader)) {
        SeamsCommand command;
        status = seamsNextCommand(&reader, &command);
        if (status == GRAPHICS_LAYER_LIST_OK) status = seamsCheckRenderCommand(&command, uploadByteCount);
    }
    return status;
}

SeamsListStatus graphics_layer_metal4_encode_render_list(id<MTL4RenderCommandEncoder> encoder,
                                                id<MTL4ArgumentTable> _Nonnull const argumentTables[_Nonnull GRAPHICS_LAYER_RENDER_STAGE_COUNT],
                                                const uint64_t *words, size_t wordCount, SeamsListUpload upload) {
    SeamsListStatus status = graphics_layer_metal4_check_render_list(words, wordCount, upload.byteCount);
    if (status != GRAPHICS_LAYER_LIST_OK) return status;
    SeamsReader reader;
    seamsOpenList(words, wordCount, &reader);
    SeamsStageTables stageTables = {.tables = argumentTables};
    while (!seamsAtEnd(&reader)) {
        SeamsCommand command;
        seamsNextCommand(&reader, &command);
        seamsEncodeRenderCommand(encoder, &stageTables, &command, upload);
    }
    return GRAPHICS_LAYER_LIST_OK;
}
