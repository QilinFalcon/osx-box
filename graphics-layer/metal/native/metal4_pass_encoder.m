#import "metal4_pass_encoder.h"
#import "metal4_list_words.h"
#import "metal4_pass_targets.h"
#import "metal4_render_commands.h"

// The words of these cross as Metal numbers them; a word up to the last of each is a value.
_Static_assert(MTLPrimitiveTypePoint == 0 && MTLPrimitiveTypeTriangleStrip == 4, "primitives are 0 to 4");
_Static_assert(MTLIndexTypeUInt16 == 0 && MTLIndexTypeUInt32 == 1, "index types are 0 and 1");
_Static_assert(MTLCullModeNone == 0 && MTLCullModeBack == 2, "cull modes are 0 to 2");
_Static_assert(MTLWindingClockwise == 0 && MTLWindingCounterClockwise == 1, "windings are 0 and 1");
_Static_assert(MTLTriangleFillModeFill == 0 && MTLTriangleFillModeLines == 1, "fill modes are 0 and 1");
_Static_assert(MTLDepthClipModeClip == 0 && MTLDepthClipModeClamp == 1, "depth clip modes are 0 and 1");

static float floatOf(uint64_t word) {
    uint32_t bits = (uint32_t)word;
    float value;
    memcpy(&value, &bits, sizeof value);
    return value;
}

static double doubleOf(uint64_t word) {
    double value;
    memcpy(&value, &word, sizeof value);
    return value;
}

static bool fitsACount(uint64_t word) { return word <= UINT32_MAX; }

static bool areCounts(const uint64_t *words, size_t wordCount) {
    for (size_t index = 0; index < wordCount; index++)
        if (!fitsACount(words[index])) return false;
    return true;
}

// Floats that are numbers: not infinite, not NaN.
static bool areFiniteFloats(const uint64_t *words, size_t wordCount) {
    for (size_t index = 0; index < wordCount; index++)
        if (!fitsACount(words[index]) || !isfinite(floatOf(words[index]))) return false;
    return true;
}

static bool isPrimitive(uint64_t word) { return word <= MTLPrimitiveTypeTriangleStrip; }

// Metal asks that the address and the length are multiples of the size of one index. An empty
// address is one nobody filled in; it is sound, and `readsOnlyFilledMemory` keeps it from Metal.
static bool isIndexBuffer(const uint64_t *indexTypeAddressAndByteCount) {
    uint64_t indexType = indexTypeAddressAndByteCount[0], address = indexTypeAddressAndByteCount[1];
    uint64_t byteCount = indexTypeAddressAndByteCount[2];
    if (indexType > MTLIndexTypeUInt32) return false;
    uint64_t indexByteCount = indexType == MTLIndexTypeUInt16 ? 2 : 4;
    return address % indexByteCount == 0 && byteCount != 0 && byteCount % indexByteCount == 0;
}


// `byteCount` bytes of the upload bytes from `offset` on, apart from every other piece of them
// as the results of a step are.
static bool areResultsInUpload(uint64_t offset, size_t byteCount, size_t uploadByteCount) {
    return offset % GRAPHICS_LAYER_STEP_RESULTS_ALIGNMENT_BYTE_COUNT == 0 && offset <= uploadByteCount && byteCount <= uploadByteCount - offset;
}

static SeamsListStatus checkStep(const SeamsCommand *command, size_t uploadByteCount, const SeamsPassHost *host) {
    if (command->operandCount != 4) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
    if (!host->steps) return GRAPHICS_LAYER_LIST_NO_STEPS;
    uint64_t kernel = command->operands[0], reads = command->operands[1], parameters = command->operands[2];
    if (kernel >= GRAPHICS_LAYER_STEP_KERNEL_COUNT || reads % GRAPHICS_LAYER_STEP_READ_ALIGNMENT_BYTE_COUNT != 0) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
    bool parametersPlaced = seamsIsPlacedInUpload(parameters, uploadByteCount) &&
                            seamsStepParametersByteCount(kernel) <= uploadByteCount - parameters;
    bool resultsPlaced = areResultsInUpload(command->operands[3], seamsStepResultsByteCount(kernel), uploadByteCount);
    return parametersPlaced && resultsPlaced ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_BAD_OPERAND;
}

static SeamsListStatus checkMeshDrawOfAStep(const SeamsCommand *command, size_t uploadByteCount) {
    if (command->operandCount != 7) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
    const uint64_t *operands = command->operands;
    bool placed = areResultsInUpload(operands[0], GRAPHICS_LAYER_STEP_THREADGROUP_COUNTS_BYTE_COUNT, uploadByteCount);
    return placed && seamsAreThreadCounts(operands + 1) && seamsAreThreadCounts(operands + 4) ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_BAD_OPERAND;
}

// Which operand of a draw of primitives by the results of a step names the results; -1 for
// any other command.
static int resultsOperandOfAPrimitivesDraw(uint64_t kind) {
    switch (kind) {
    case GRAPHICS_LAYER_COMMAND_DRAW_OF_A_STEP: return 1;
    case GRAPHICS_LAYER_COMMAND_DRAW_INDEXED_OF_A_STEP: return 4;
    default: return -1;
    }
}

// What a check has read of a list so far, for what one command says of another. A draw needs
// a pipeline set before it. The results of the steps rise through the list, as the recorder
// places them, so no two steps have the same; a draw by the results of a step stands behind
// its step with no other step between them. No place counts samples twice.
typedef struct ListSoFar {
    bool pipelineIsSet;
    bool hasAStep;
    uint64_t resultsOfTheLastStep;
    bool countsSamples;
    uint64_t placesCounted[GRAPHICS_LAYER_SAMPLE_COUNT_PLACES / 64];
} ListSoFar;
_Static_assert(GRAPHICS_LAYER_SAMPLE_COUNT_PLACES % 64 == 0, "a bit for each place");

// A command that was checked by itself, against the commands before it.
static SeamsListStatus checkAgainstTheListSoFar(const SeamsCommand *command, ListSoFar *soFar) {
    switch (command->kind) {
    case GRAPHICS_LAYER_COMMAND_SET_RENDER_PIPELINE:
        soFar->pipelineIsSet = true;
        return GRAPHICS_LAYER_LIST_OK;
    case GRAPHICS_LAYER_COMMAND_STEP_BEFORE_PASS: {
        uint64_t results = command->operands[3];
        if (soFar->hasAStep && results <= soFar->resultsOfTheLastStep) return GRAPHICS_LAYER_LIST_RESULTS_OF_TWO_STEPS;
        soFar->hasAStep = true;
        soFar->resultsOfTheLastStep = results;
        return GRAPHICS_LAYER_LIST_OK;
    }
    case GRAPHICS_LAYER_COMMAND_COUNT_SAMPLES: {
        uint64_t place = command->operands[0], bit = 1ull << (place % 64);
        // Past the last place: nothing is counted from here.
        if (place == GRAPHICS_LAYER_SAMPLE_COUNT_PLACES) return GRAPHICS_LAYER_LIST_OK;
        if (soFar->placesCounted[place / 64] & bit) return GRAPHICS_LAYER_LIST_NO_PLACE_FOR_THE_SAMPLE_COUNT;
        soFar->placesCounted[place / 64] |= bit;
        soFar->countsSamples = true;
        return GRAPHICS_LAYER_LIST_OK;
    }
    case GRAPHICS_LAYER_COMMAND_DRAW_MESH_THREADGROUPS_OF_A_STEP:
        if (!soFar->hasAStep || command->operands[0] != soFar->resultsOfTheLastStep) return GRAPHICS_LAYER_LIST_NO_STEP_FOR_THE_RESULTS;
        return GRAPHICS_LAYER_LIST_OK;
    case GRAPHICS_LAYER_COMMAND_DRAW_OF_A_STEP:
    case GRAPHICS_LAYER_COMMAND_DRAW_INDEXED_OF_A_STEP: {
        uint64_t results = command->operands[resultsOperandOfAPrimitivesDraw(command->kind)];
        if (!soFar->hasAStep || results != soFar->resultsOfTheLastStep) return GRAPHICS_LAYER_LIST_NO_STEP_FOR_THE_RESULTS;
        return GRAPHICS_LAYER_LIST_OK;
    }
    default:
        return GRAPHICS_LAYER_LIST_OK;
    }
}

// The operands of a fixed state: cull mode, winding, fill mode, depth clip, the three floats of
// the depth bias, then the handle of the depth-stencil state (0: none).
enum {
    FIXED_STATE_DEPTH_BIAS = 4,
    FIXED_STATE_DEPTH_STENCIL = 7,
    FIXED_STATE_OPERAND_COUNT = 8,
};

static SeamsListStatus checkFixedState(const SeamsCommand *command, const SeamsPassHost *host) {
    if (command->operandCount != FIXED_STATE_OPERAND_COUNT) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
    const uint64_t *state = command->operands;
    bool modesKnown = state[0] <= MTLCullModeBack && state[1] <= MTLWindingCounterClockwise && state[2] <= MTLTriangleFillModeLines &&
                      state[3] <= MTLDepthClipModeClamp;
    if (!modesKnown || !areFiniteFloats(state + FIXED_STATE_DEPTH_BIAS, 3)) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
    uint64_t depthStencil = state[FIXED_STATE_DEPTH_STENCIL];
    return !depthStencil || host->depthStencilState(host->context, depthStencil) ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_UNKNOWN_DEPTH_STENCIL_STATE;
}

static SeamsListStatus checkViewport(const SeamsCommand *command) {
    if (command->operandCount != 6) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
    for (size_t index = 0; index < 6; index++)
        if (!isfinite(doubleOf(command->operands[index]))) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
    bool hasAnArea = doubleOf(command->operands[2]) >= 0.0 && doubleOf(command->operands[3]) >= 0.0;
    return hasAnArea ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_BAD_OPERAND;
}

static SeamsListStatus checkScissor(const SeamsCommand *command, SeamsPassExtent extent) {
    if (command->operandCount != 4) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
    const uint64_t *rectangle = command->operands;
    if (!areCounts(rectangle, 4)) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
    bool inside = rectangle[0] + rectangle[2] <= extent.width && rectangle[1] + rectangle[3] <= extent.height;
    return inside ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_SCISSOR_OUTSIDE_THE_TARGETS;
}

bool graphics_layer_metal4_gpu_has_depth_bounds_test(id<MTLDevice> device) { return [device supportsFamily:MTLGPUFamilyApple10]; }
bool graphics_layer_metal4_gpu_has_mesh_draws_by_a_buffer(id<MTLDevice> device) { return [device supportsFamily:MTLGPUFamilyApple9]; }

static SeamsListStatus checkDepthBounds(const SeamsCommand *command, const SeamsPassHost *host) {
    if (command->operandCount != 2) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
    if (!areFiniteFloats(command->operands, 2)) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
    float least = floatOf(command->operands[0]), most = floatOf(command->operands[1]);
    if (!(0.0f <= least && least <= most && most <= 1.0f)) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
    return host->hasDepthBoundsTest ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_NO_DEPTH_BOUNDS_TEST;
}

// What Metal takes for a barrier inside a render pass on this Mac.
static SeamsListStatus checkBarrier(const SeamsCommand *command) {
    if (command->operandCount != 3) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
    const uint64_t canBeWaitedFor = MTLStageVertex | MTLStageObject | MTLStageMesh, canWait = canBeWaitedFor | MTLStageFragment;
    uint64_t after = command->operands[0], before = command->operands[1], visibility = command->operands[2];
    bool stagesTaken = after && !(after & ~canBeWaitedFor) && before && !(before & ~canWait);
    bool visibilityKnown = visibility == MTL4VisibilityOptionDevice ||
                           visibility == (MTL4VisibilityOptionDevice | MTL4VisibilityOptionResourceAlias);
    return stagesTaken && visibilityKnown ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_BAD_OPERAND;
}

static SeamsListStatus checkVertexBuffer(const SeamsCommand *command, const SeamsPassHost *host) {
    if (command->operandCount != 3) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
    uint64_t binding = command->operands[0];
    bool freeForVertexBuffers = binding >= GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT && binding < GRAPHICS_LAYER_MOST_ARGUMENT_TABLE_BUFFER_BINDINGS;
    if (!freeForVertexBuffers || !fitsACount(command->operands[2])) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
    return binding < host->vertexTableBufferBindingCount ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_VERTEX_BUFFER_BEYOND_THE_TABLE;
}

static SeamsListStatus checkStageTexture(const SeamsCommand *command, const SeamsPassHost *host) {
    if (command->operandCount != 3) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
    uint64_t stage = command->operands[0], binding = command->operands[1];
    if (stage >= GRAPHICS_LAYER_RENDER_STAGE_COUNT || binding >= GRAPHICS_LAYER_MOST_ARGUMENT_TABLE_TEXTURE_BINDINGS) return GRAPHICS_LAYER_LIST_BAD_OPERAND;
    id<MTLTexture> texture = host->texture(host->context, command->operands[2]);
    if (!texture) return GRAPHICS_LAYER_LIST_UNKNOWN_TEXTURE;
    bool canBeReadThere = binding < host->stageTableTextureBindingCount[stage] && (texture.usage & MTLTextureUsageShaderRead);
    return canBeReadThere ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_TEXTURE_CANNOT_BE_READ_THERE;
}

static SeamsListStatus checkSampleCounting(const SeamsCommand *command, const SeamsPassHost *host) {
    if (command->operandCount != 1) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
    bool hasThePlace = host->sampleCounts && command->operands[0] <= GRAPHICS_LAYER_SAMPLE_COUNT_PLACES;
    return hasThePlace ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_NO_PLACE_FOR_THE_SAMPLE_COUNT;
}

// The words of a draw this file knows: by given counts, indexed, or from a record.
static SeamsListStatus checkDraw(const SeamsCommand *command, size_t uploadByteCount) {
    const uint64_t *operands = command->operands;
    switch (command->kind) {
    case GRAPHICS_LAYER_COMMAND_DRAW:
        if (command->operandCount != 5) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        return isPrimitive(operands[0]) && areCounts(operands + 1, 4) ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_BAD_OPERAND;
    case GRAPHICS_LAYER_COMMAND_DRAW_INDEXED:
        if (command->operandCount != 8) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        return isPrimitive(operands[0]) && isIndexBuffer(operands + 1) && areCounts(operands + 4, 4) ? GRAPHICS_LAYER_LIST_OK
                                                                                                     : GRAPHICS_LAYER_LIST_BAD_OPERAND;
    case GRAPHICS_LAYER_COMMAND_DRAW_OF_A_STEP:
        if (command->operandCount != 2) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        return isPrimitive(operands[0]) && areResultsInUpload(operands[1], GRAPHICS_LAYER_STEP_DRAW_COUNTS_BYTE_COUNT, uploadByteCount)
                   ? GRAPHICS_LAYER_LIST_OK
                   : GRAPHICS_LAYER_LIST_BAD_OPERAND;
    default: // GRAPHICS_LAYER_COMMAND_DRAW_INDEXED_OF_A_STEP
        if (command->operandCount != 5) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        return isPrimitive(operands[0]) && isIndexBuffer(operands + 1) &&
                       areResultsInUpload(operands[4], GRAPHICS_LAYER_STEP_INDEXED_DRAW_COUNTS_BYTE_COUNT, uploadByteCount)
                   ? GRAPHICS_LAYER_LIST_OK
                   : GRAPHICS_LAYER_LIST_BAD_OPERAND;
    }
}

// Whether a command draws, be it one of this file or the mesh threadgroups of a render list.
static bool isDraw(uint64_t kind) {
    return (kind >= GRAPHICS_LAYER_COMMAND_DRAW && kind <= GRAPHICS_LAYER_COMMAND_DRAW_INDEXED_OF_A_STEP) ||
           kind == GRAPHICS_LAYER_COMMAND_DRAW_MESH_THREADGROUPS_OF_A_STEP || kind == GRAPHICS_LAYER_COMMAND_DRAW_MESH_THREADGROUPS;
}

// One command after the targets, by itself.
static SeamsListStatus checkCommandAlone(const SeamsCommand *command, size_t uploadByteCount, const SeamsPassHost *host,
                                         SeamsPassExtent extent) {
    switch (command->kind) {
    case GRAPHICS_LAYER_COMMAND_BEGIN_PASS:
    case GRAPHICS_LAYER_COMMAND_BEGIN_PASS_WITHOUT_TARGETS:
        return GRAPHICS_LAYER_LIST_TARGETS_AGAIN;
    case GRAPHICS_LAYER_COMMAND_SET_RENDER_PIPELINE:
        if (command->operandCount != 1) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        return host->renderPipeline(host->context, command->operands[0]) ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_UNKNOWN_PIPELINE;
    case GRAPHICS_LAYER_COMMAND_SET_FIXED_STATE:
        return checkFixedState(command, host);
    case GRAPHICS_LAYER_COMMAND_SET_VIEWPORT:
        return checkViewport(command);
    case GRAPHICS_LAYER_COMMAND_SET_SCISSOR:
        return checkScissor(command, extent);
    case GRAPHICS_LAYER_COMMAND_SET_STENCIL_REFERENCE:
        if (command->operandCount != 1) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        return fitsACount(command->operands[0]) ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_BAD_OPERAND;
    case GRAPHICS_LAYER_COMMAND_SET_BLEND_COLOUR:
        if (command->operandCount != 4) return GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT;
        return areFiniteFloats(command->operands, 4) ? GRAPHICS_LAYER_LIST_OK : GRAPHICS_LAYER_LIST_BAD_OPERAND;
    case GRAPHICS_LAYER_COMMAND_SET_VERTEX_BUFFER:
        return checkVertexBuffer(command, host);
    case GRAPHICS_LAYER_COMMAND_SET_STAGE_TEXTURE:
        return checkStageTexture(command, host);
    case GRAPHICS_LAYER_COMMAND_COUNT_SAMPLES:
        return checkSampleCounting(command, host);
    case GRAPHICS_LAYER_COMMAND_PASS_BARRIER:
        return checkBarrier(command);
    case GRAPHICS_LAYER_COMMAND_SET_DEPTH_BOUNDS:
        return checkDepthBounds(command, host);
    case GRAPHICS_LAYER_COMMAND_DRAW:
    case GRAPHICS_LAYER_COMMAND_DRAW_INDEXED:
    case GRAPHICS_LAYER_COMMAND_DRAW_OF_A_STEP:
    case GRAPHICS_LAYER_COMMAND_DRAW_INDEXED_OF_A_STEP:
        return checkDraw(command, uploadByteCount);
    case GRAPHICS_LAYER_COMMAND_STEP_BEFORE_PASS:
        return checkStep(command, uploadByteCount, host);
    case GRAPHICS_LAYER_COMMAND_DRAW_MESH_THREADGROUPS_OF_A_STEP:
        return checkMeshDrawOfAStep(command, uploadByteCount);
    default:
        return seamsCheckRenderCommand(command, uploadByteCount);
    }
}

SeamsListStatus graphics_layer_metal4_check_pass_list(const uint64_t *words, size_t wordCount, size_t uploadByteCount,
                                             const SeamsPassHost *host, SeamsCheckedPassList *checked) {
    SeamsReader reader;
    SeamsListStatus status = seamsOpenList(words, wordCount, &reader);
    if (status != GRAPHICS_LAYER_LIST_OK) return status;
    if (seamsAtEnd(&reader)) return GRAPHICS_LAYER_LIST_NO_TARGETS_FIRST;
    SeamsCommand command;
    status = seamsNextCommand(&reader, &command);
    if (status != GRAPHICS_LAYER_LIST_OK) return status;
    if (command.kind != GRAPHICS_LAYER_COMMAND_BEGIN_PASS && command.kind != GRAPHICS_LAYER_COMMAND_BEGIN_PASS_WITHOUT_TARGETS)
        return GRAPHICS_LAYER_LIST_NO_TARGETS_FIRST;
    SeamsPassExtent extent;
    status = seamsCheckPassTargets(&command, host, &extent);

    ListSoFar soFar = {0};
    while (status == GRAPHICS_LAYER_LIST_OK && !seamsAtEnd(&reader)) {
        status = seamsNextCommand(&reader, &command);
        if (status == GRAPHICS_LAYER_LIST_OK) status = checkCommandAlone(&command, uploadByteCount, host, extent);
        if (status == GRAPHICS_LAYER_LIST_OK) status = checkAgainstTheListSoFar(&command, &soFar);
        if (status == GRAPHICS_LAYER_LIST_OK && isDraw(command.kind) && !soFar.pipelineIsSet) status = GRAPHICS_LAYER_LIST_DRAW_WITHOUT_PIPELINE;
    }
    if (status == GRAPHICS_LAYER_LIST_OK)
        *checked = (SeamsCheckedPassList){words, wordCount, uploadByteCount, soFar.countsSamples};
    return status;
}

// What the encoding of a pass follows: the tables its list has set, which bindings of the
// vertex stage's table the list set last to an address nobody filled in (one bit a binding),
// and how many draws were left out.
typedef struct PassEncoding {
    SeamsStageTables stageTables;
    uint32_t unfilledVertexBindings;
    size_t skippedDrawCount;
} PassEncoding;

// Whether a draw reads only memory whose address was filled in: its own index buffer and
// record, and for a draw with a vertex stage every vertex buffer of the list. Which bindings a
// pipeline reads is not known here, so one unfilled binding holds back every such draw until
// the list sets that binding to a filled address. Mesh threadgroups read no vertex buffer.
static bool readsOnlyFilledMemory(const SeamsCommand *draw, const PassEncoding *encoding) {
    const uint64_t *operands = draw->operands;
    bool vertexBuffersAreFilled = encoding->unfilledVertexBindings == 0;
    switch (draw->kind) {
    case GRAPHICS_LAYER_COMMAND_DRAW:
        return vertexBuffersAreFilled;
    case GRAPHICS_LAYER_COMMAND_DRAW_INDEXED:
        return vertexBuffersAreFilled && seamsAddressIsFilled(operands[2]);
    case GRAPHICS_LAYER_COMMAND_DRAW_OF_A_STEP:
        return vertexBuffersAreFilled;
    case GRAPHICS_LAYER_COMMAND_DRAW_INDEXED_OF_A_STEP:
        return vertexBuffersAreFilled && seamsAddressIsFilled(operands[2]);
    default: // Mesh threadgroups by given counts, or by the results of a step in the upload bytes.
        return true;
    }
}

// Encodes the steps of a checked list into a compute pass of their own. `stepCount` is how many
// were encoded, `skippedCount` how many read an address nobody filled in and were left out.
// False if Metal gives no compute pass, or the host no memory for the steps.
static bool encodeSteps(id<MTL4CommandBuffer> commandBuffer, const uint64_t *words, size_t wordCount, SeamsListUpload upload,
                        const SeamsPassHost *host, size_t *stepCount, size_t *skippedCount) {
    SeamsReader first, reader;
    seamsOpenList(words, wordCount, &first);
    SeamsCommand command;
    size_t most[GRAPHICS_LAYER_STEP_KERNEL_COUNT] = {0};
    for (reader = first; !seamsAtEnd(&reader);) {
        seamsNextCommand(&reader, &command);
        if (command.kind == GRAPHICS_LAYER_COMMAND_STEP_BEFORE_PASS) most[command.operands[0]] += 1;
    }
    SeamsStepsOfAKernel ofKernels[GRAPHICS_LAYER_STEP_KERNEL_COUNT] = {0};
    for (size_t kernel = 0; kernel < GRAPHICS_LAYER_STEP_KERNEL_COUNT; kernel++) {
        if (most[kernel] && !(ofKernels[kernel] = seamsRoomForSteps(host->steps, most[kernel])).steps) return false;
    }
    for (reader = first; !seamsAtEnd(&reader);) {
        seamsNextCommand(&reader, &command);
        if (command.kind != GRAPHICS_LAYER_COMMAND_STEP_BEFORE_PASS) continue;
        const uint64_t *operands = command.operands;
        if (!seamsAddressIsFilled(operands[1])) {
            *skippedCount += 1;
            continue;
        }
        SeamsStepsOfAKernel *ofTheKernel = &ofKernels[operands[0]];
        ofTheKernel->steps[ofTheKernel->count++] =
            (SeamsStep){.reads = operands[1], .parameters = upload.gpuAddress + operands[2], .results = upload.gpuAddress + operands[3]};
        *stepCount += 1;
    }
    if (*stepCount == 0) return true;
    id<MTL4ComputeCommandEncoder> encoder = seamsBeginSteps(host->steps, commandBuffer);
    if (!encoder) return false;
    for (size_t kernel = 0; kernel < GRAPHICS_LAYER_STEP_KERNEL_COUNT; kernel++) seamsEncodeSteps(host->steps, encoder, kernel, &ofKernels[kernel]);
    [encoder endEncoding];
    return true;
}

// A vertex buffer whose address nobody filled in is not set; its binding is remembered.
static void encodeVertexBuffer(id<MTL4RenderCommandEncoder> encoder, PassEncoding *encoding, const uint64_t *operands) {
    uint32_t bindingBit = 1u << operands[0];
    if (!seamsAddressIsFilled(operands[1])) {
        encoding->unfilledVertexBindings |= bindingBit;
        return;
    }
    encoding->unfilledVertexBindings &= ~bindingBit;
    [seamsTableOfStage(encoder, &encoding->stageTables, GRAPHICS_LAYER_RENDER_STAGE_VERTEX) setAddress:operands[1]
                                                                             attributeStride:(NSUInteger)operands[2]
                                                                                     atIndex:(NSUInteger)operands[0]];
}

static void encodeFixedState(id<MTL4RenderCommandEncoder> encoder, const uint64_t *state, const SeamsPassHost *host) {
    uint64_t depthStencil = state[FIXED_STATE_DEPTH_STENCIL];
    [encoder setDepthStencilState:depthStencil ? host->depthStencilState(host->context, depthStencil) : nil];
    [encoder setCullMode:(MTLCullMode)state[0]];
    [encoder setFrontFacingWinding:(MTLWinding)state[1]];
    [encoder setTriangleFillMode:(MTLTriangleFillMode)state[2]];
    [encoder setDepthClipMode:(MTLDepthClipMode)state[3]];
    const uint64_t *bias = state + FIXED_STATE_DEPTH_BIAS;
    [encoder setDepthBias:floatOf(bias[0]) slopeScale:floatOf(bias[1]) clamp:floatOf(bias[2])];
}

// A draw by given counts; a count of zero draws nothing.
static void encodeDraw(id<MTL4RenderCommandEncoder> encoder, const uint64_t *operands) {
    NSUInteger vertexCount = (NSUInteger)operands[2], instanceCount = (NSUInteger)operands[3];
    if (vertexCount == 0 || instanceCount == 0) return;
    [encoder drawPrimitives:(MTLPrimitiveType)operands[0]
                vertexStart:(NSUInteger)operands[1]
                vertexCount:vertexCount
              instanceCount:instanceCount
               baseInstance:(NSUInteger)operands[4]];
}

static void encodeDrawIndexed(id<MTL4RenderCommandEncoder> encoder, const uint64_t *operands) {
    NSUInteger indexCount = (NSUInteger)operands[4], instanceCount = (NSUInteger)operands[5];
    if (indexCount == 0 || instanceCount == 0) return;
    [encoder drawIndexedPrimitives:(MTLPrimitiveType)operands[0]
                        indexCount:indexCount
                         indexType:(MTLIndexType)operands[1]
                       indexBuffer:operands[2]
                 indexBufferLength:(NSUInteger)operands[3]
                     instanceCount:instanceCount
                        baseVertex:(NSInteger)(int32_t)(uint32_t)operands[6]
                      baseInstance:(NSUInteger)operands[7]];
}

// Only called for a command of a pass list that was checked.
static void encodePassCommand(id<MTL4RenderCommandEncoder> encoder, PassEncoding *encoding, const SeamsCommand *command,
                              SeamsListUpload upload, const SeamsPassHost *host) {
    const uint64_t *operands = command->operands;
    if (isDraw(command->kind) && !readsOnlyFilledMemory(command, encoding)) {
        encoding->skippedDrawCount += 1;
        return;
    }
    switch (command->kind) {
    case GRAPHICS_LAYER_COMMAND_SET_RENDER_PIPELINE:
        [encoder setRenderPipelineState:host->renderPipeline(host->context, operands[0])];
        break;
    case GRAPHICS_LAYER_COMMAND_SET_FIXED_STATE:
        encodeFixedState(encoder, operands, host);
        break;
    case GRAPHICS_LAYER_COMMAND_SET_VIEWPORT:
        [encoder setViewport:(MTLViewport){doubleOf(operands[0]), doubleOf(operands[1]), doubleOf(operands[2]),
                                           doubleOf(operands[3]), doubleOf(operands[4]), doubleOf(operands[5])}];
        break;
    case GRAPHICS_LAYER_COMMAND_SET_SCISSOR:
        [encoder setScissorRect:(MTLScissorRect){(NSUInteger)operands[0], (NSUInteger)operands[1], (NSUInteger)operands[2],
                                                 (NSUInteger)operands[3]}];
        break;
    case GRAPHICS_LAYER_COMMAND_SET_STENCIL_REFERENCE:
        [encoder setStencilReferenceValue:(uint32_t)operands[0]];
        break;
    case GRAPHICS_LAYER_COMMAND_SET_BLEND_COLOUR:
        [encoder setBlendColorRed:floatOf(operands[0]) green:floatOf(operands[1]) blue:floatOf(operands[2]) alpha:floatOf(operands[3])];
        break;
    case GRAPHICS_LAYER_COMMAND_SET_DEPTH_BOUNDS:
        [encoder setDepthTestMinBound:floatOf(operands[0]) maxBound:floatOf(operands[1])];
        break;
    case GRAPHICS_LAYER_COMMAND_SET_VERTEX_BUFFER:
        encodeVertexBuffer(encoder, encoding, operands);
        break;
    case GRAPHICS_LAYER_COMMAND_SET_STAGE_TEXTURE:
        [seamsTableOfStage(encoder, &encoding->stageTables, (size_t)operands[0])
            setTexture:host->texture(host->context, operands[2]).gpuResourceID
               atIndex:(NSUInteger)operands[1]];
        break;
    case GRAPHICS_LAYER_COMMAND_COUNT_SAMPLES:
        if (operands[0] == GRAPHICS_LAYER_SAMPLE_COUNT_PLACES) [encoder setVisibilityResultMode:MTLVisibilityResultModeDisabled offset:0];
        else [encoder setVisibilityResultMode:MTLVisibilityResultModeCounting offset:(NSUInteger)operands[0] * sizeof(uint64_t)];
        break;
    case GRAPHICS_LAYER_COMMAND_PASS_BARRIER:
        [encoder barrierAfterEncoderStages:(MTLStages)operands[0]
                       beforeEncoderStages:(MTLStages)operands[1]
                         visibilityOptions:(MTL4VisibilityOptions)operands[2]];
        break;
    case GRAPHICS_LAYER_COMMAND_DRAW:
        encodeDraw(encoder, operands);
        break;
    case GRAPHICS_LAYER_COMMAND_DRAW_INDEXED:
        encodeDrawIndexed(encoder, operands);
        break;
    case GRAPHICS_LAYER_COMMAND_DRAW_OF_A_STEP:
        [encoder drawPrimitives:(MTLPrimitiveType)operands[0] indirectBuffer:upload.gpuAddress + operands[1]];
        break;
    case GRAPHICS_LAYER_COMMAND_DRAW_INDEXED_OF_A_STEP:
        [encoder drawIndexedPrimitives:(MTLPrimitiveType)operands[0]
                             indexType:(MTLIndexType)operands[1]
                           indexBuffer:operands[2]
                     indexBufferLength:(NSUInteger)operands[3]
                        indirectBuffer:upload.gpuAddress + operands[4]];
        break;
    case GRAPHICS_LAYER_COMMAND_STEP_BEFORE_PASS:
        // Encoded in front of the pass.
        break;
    case GRAPHICS_LAYER_COMMAND_DRAW_MESH_THREADGROUPS_OF_A_STEP:
        if (!host->hasMeshDrawsByABuffer) {
            encoding->skippedDrawCount += 1;
            break;
        }
        [encoder drawMeshThreadgroupsWithIndirectBuffer:upload.gpuAddress + operands[0]
                            threadsPerObjectThreadgroup:seamsSizeOf(operands + 1)
                              threadsPerMeshThreadgroup:seamsSizeOf(operands + 4)];
        break;
    default:
        seamsEncodeRenderCommand(encoder, &encoding->stageTables, command, upload);
        break;
    }
}

// The command that begins a pass list. Only called for a list that was checked.
static SeamsCommand targetsOfCheckedList(const uint64_t *words, size_t wordCount, SeamsReader *reader) {
    seamsOpenList(words, wordCount, reader);
    SeamsCommand targets;
    seamsNextCommand(reader, &targets);
    return targets;
}

MTL4RenderPassDescriptor *graphics_layer_metal4_descriptor_of_pass_list(const SeamsCheckedPassList *list, const SeamsPassHost *host) {
    SeamsReader reader;
    SeamsCommand targets = targetsOfCheckedList(list->words, list->wordCount, &reader);
    return seamsPassDescriptor(&targets, host);
}

SeamsListStatus graphics_layer_metal4_encode_pass_list(id<MTL4CommandBuffer> commandBuffer,
                                              id<MTL4ArgumentTable> _Nonnull const argumentTables[_Nonnull GRAPHICS_LAYER_RENDER_STAGE_COUNT],
                                              const SeamsCheckedPassList *list, uint64_t uploadGpuAddress, const SeamsPassHost *host,
                                              size_t *skippedDrawCount) {
    *skippedDrawCount = 0;
    const uint64_t *words = list->words;
    size_t wordCount = list->wordCount;
    SeamsListUpload upload = {uploadGpuAddress, list->uploadByteCount};
    SeamsReader reader;
    SeamsCommand command = targetsOfCheckedList(words, wordCount, &reader);
    MTL4RenderPassDescriptor *descriptor = seamsPassDescriptor(&command, host);
    if (list->countsSamples) {
        // Added to what a place holds, so that the pass leaves alone the places it does not name.
        descriptor.visibilityResultBuffer = host->sampleCounts.buffer;
        descriptor.visibilityResultType = MTLVisibilityResultTypeAccumulate;
        [commandBuffer useResidencySet:host->sampleCounts.residencySet];
    }
    size_t stepCount = 0, skippedStepCount = 0;
    if (!encodeSteps(commandBuffer, words, wordCount, upload, host, &stepCount, &skippedStepCount)) return GRAPHICS_LAYER_LIST_PASS_NOT_OPENED;
    id<MTL4RenderCommandEncoder> encoder = [commandBuffer renderCommandEncoderWithDescriptor:descriptor];
    if (!encoder) return GRAPHICS_LAYER_LIST_PASS_NOT_OPENED;
    // The results of the steps are read as the counts of draws and by the object and mesh
    // stages. Metal's headers name no stage for the reading of a draw's counts, so every stage
    // of the pass waits.
    if (stepCount)
        [encoder barrierAfterQueueStages:seamsStageOfSteps
                            beforeStages:MTLStageVertex | MTLStageObject | MTLStageMesh | MTLStageFragment
                       visibilityOptions:MTL4VisibilityOptionDevice];
    host->passOpened(host->context, encoder);
    PassEncoding encoding = {.stageTables = {.tables = argumentTables}, .skippedDrawCount = skippedStepCount};
    while (!seamsAtEnd(&reader)) {
        seamsNextCommand(&reader, &command);
        encodePassCommand(encoder, &encoding, &command, upload, host);
    }
    *skippedDrawCount = encoding.skippedDrawCount;
    host->passEnds(host->context, encoder);
    [encoder endEncoding];
    return GRAPHICS_LAYER_LIST_OK;
}
