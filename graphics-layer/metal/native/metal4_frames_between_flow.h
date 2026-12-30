// The optical flow of the layer's own frame between (`GRAPHICS_LAYER_OWN_BETWEEN_FLOW`): what it keeps and how its
// steps are encoded, for metal4_frames_between.m and for the bench (prototypes/metal-experiments/frames-between.m),
// so that what is measured is what the layer runs. The programs are in metal4_frames_between_own.h.
//
// The steps, as FfxOpticalFlow of the FidelityFX SDK 1.1.3 schedules them (sdk/src/components/opticalflow/
// ffx_opticalflow.cpp), without its scene change detection:
//   the luminance of the picture, and six halvings of it        every picture, also the first of a history
//   from the smallest level to the whole one: search, filter,   between two pictures
//     and the vectors of the level below from this one's
//   the field of the frame between from the vectors             (ffx_frameinterpolation_optical_flow_vector_field.h)
#pragma once
#import <Metal/Metal.h>
#import "metal4_frames_between_own.h"

NS_ASSUME_NONNULL_BEGIN

enum {
    SEAMS_FLOW_LEVELS = SEAMS_OWN_BETWEEN_FLOW_LEVELS,
    // The argument tables of a turn, one for every dispatch: none is changed between two dispatches of a commit.
    SEAMS_FLOW_TABLE_OF_LUMA = 0,
    SEAMS_FLOW_TABLE_OF_SEARCH = SEAMS_FLOW_LEVELS,
    SEAMS_FLOW_TABLE_OF_FILTER = 2 * SEAMS_FLOW_LEVELS,
    SEAMS_FLOW_TABLE_OF_SCALE = 3 * SEAMS_FLOW_LEVELS,
    SEAMS_FLOW_TABLE_OF_FIELD = 4 * SEAMS_FLOW_LEVELS,
    SEAMS_FLOW_TABLES = 4 * SEAMS_FLOW_LEVELS + 1,
    // The smallest picture it is made for: the smallest level still holds a search.
    SEAMS_FLOW_LEAST_WIDTH = 512,
    SEAMS_FLOW_LEAST_HEIGHT = 256,
};

typedef struct SeamsFlowLevel {
    uint32_t level, levelCount, halfTheRows, unused;
} SeamsFlowLevel;

typedef struct SeamsFlow {
    id<MTLComputePipelineState> _Nullable luma, nextLuma, search, filter, scale, field;
    // The luminance of this picture and of the one before, by turns; of every level what the level above foretells,
    // what the search found, and that filtered.
    id<MTLTexture> _Nullable lumas[2][SEAMS_FLOW_LEVELS], predicted[SEAMS_FLOW_LEVELS], found[SEAMS_FLOW_LEVELS], filtered[SEAMS_FLOW_LEVELS];
    id<MTLBuffer> _Nullable fieldBuffer, levels;
    id<MTL4ArgumentTable> _Nullable tables[2][SEAMS_FLOW_TABLES];
    NSUInteger width, height;
    // What is tried beside theirs (all 0 is theirs): the level of the luminance the search ends at (1 half the
    // picture, 2 a quarter), how many of the top levels are left out, and every other row of a block compared.
    int first, leftOutAtTheTop;
    bool halfTheRows;
} SeamsFlow;

// `asked`: "1" theirs, "2" and "3" the search ends at half and at a quarter of the picture; `leftOut` and `halfTheRows`
// may be NULL.
static inline void seamsFlowChoose(SeamsFlow *flow, const char *_Nullable asked, const char *_Nullable leftOut, const char *_Nullable halfTheRows) {
    int first = asked ? atoi(asked) - 1 : 0, top = leftOut ? atoi(leftOut) : 0;
    flow->first = first < 0 ? 0 : first > 2 ? 2 : first;
    flow->leftOutAtTheTop = top < 0 ? 0 : top > 3 ? 3 : top;
    flow->halfTheRows = halfTheRows != NULL;
}

// The size of the vectors of a level: a block is eight texels of the level's luminance.
static inline NSUInteger seamsFlowSizeOfLevel(NSUInteger ofThePicture, int level) {
    NSUInteger size = (ofThePicture + 7) / 8;
    for (int i = 0; i < level; i++) size = (size + 1) / 2;
    return size;
}

// The kernels and the tables. False where one is not made.
static inline bool seamsFlowBuild(SeamsFlow *flow, id<MTLDevice> device, id<MTLLibrary> library) {
    id<MTLComputePipelineState> (^kernel)(NSString *) = ^id<MTLComputePipelineState>(NSString *name) {
        id<MTLFunction> function = [library newFunctionWithName:name];
        return function ? [device newComputePipelineStateWithFunction:function error:nil] : nil;
    };
    flow->luma = kernel(@"lumaOfThePicture");
    flow->nextLuma = kernel(@"nextOfTheLumaPyramid");
    flow->search = kernel(@"flowOfALevel");
    flow->filter = kernel(@"flowFiltered");
    flow->scale = kernel(@"flowOfTheNextLevel");
    flow->field = kernel(@"flowFieldOfTheFrame");
    if (!flow->luma || !flow->nextLuma || !flow->search || !flow->filter || !flow->scale || !flow->field) return false;
    MTL4ArgumentTableDescriptor *descriptor = [MTL4ArgumentTableDescriptor new];
    descriptor.maxBufferBindCount = 2;
    descriptor.maxTextureBindCount = 4;
    for (int turn = 0; turn < 2; turn++) {
        for (int table = 0; table < SEAMS_FLOW_TABLES; table++) {
            if (!flow->tables[turn][table]) flow->tables[turn][table] = [device newArgumentTableWithDescriptor:descriptor error:nil];
            if (!flow->tables[turn][table]) return false;
        }
    }
    return true;
}

// The textures and buffers for a picture of this size, from `texture` and `buffer` (which make them resident);
// what was held before goes to `givenBack`. False where one is not made or the picture is too small.
static inline bool seamsFlowSize(SeamsFlow *flow, NSUInteger width, NSUInteger height, id<MTLTexture> _Nullable (^texture)(MTLPixelFormat, NSUInteger, NSUInteger),
                                 id<MTLBuffer> _Nullable (^buffer)(NSUInteger, bool), void (^givenBack)(id<MTLAllocation>)) {
    if (flow->width == width && flow->height == height && flow->fieldBuffer) return true;
    flow->width = flow->height = 0;
    for (int level = 0; level < SEAMS_FLOW_LEVELS; level++) {
        id<MTLTexture> __strong _Nullable *held[5] = {&flow->lumas[0][level], &flow->lumas[1][level], &flow->predicted[level], &flow->found[level], &flow->filtered[level]};
        for (int i = 0; i < 5; i++) {
            if (*held[i]) givenBack(*held[i]);
            *held[i] = nil;
        }
    }
    if (flow->fieldBuffer) givenBack(flow->fieldBuffer);
    if (flow->levels) givenBack(flow->levels);
    flow->fieldBuffer = flow->levels = nil;
    if (width < SEAMS_FLOW_LEAST_WIDTH || height < SEAMS_FLOW_LEAST_HEIGHT) return false;
    bool whole = true;
    for (int level = 0; level < SEAMS_FLOW_LEVELS; level++) {
        NSUInteger w = seamsFlowSizeOfLevel(width, level), h = seamsFlowSizeOfLevel(height, level);
        for (int turn = 0; turn < 2; turn++) whole = (flow->lumas[turn][level] = texture(MTLPixelFormatR8Uint, MAX(width >> level, 1), MAX(height >> level, 1))) && whole;
        whole = (flow->predicted[level] = texture(MTLPixelFormatRG16Sint, w, h)) && whole;
        whole = (flow->found[level] = texture(MTLPixelFormatRG16Sint, w, h)) && whole;
        whole = (flow->filtered[level] = texture(MTLPixelFormatRG16Sint, w, h)) && whole;
    }
    flow->fieldBuffer = buffer(seamsFlowSizeOfLevel(width, 0) * seamsFlowSizeOfLevel(height, 0) * 2 * sizeof(uint32_t), false);
    flow->levels = buffer(SEAMS_FLOW_LEVELS * sizeof(SeamsFlowLevel), true);
    if (!whole || !flow->fieldBuffer || !flow->levels) return false;
    // A level is told its place among the levels that are searched: the last one searched is their level 0.
    const int count = SEAMS_FLOW_LEVELS - flow->leftOutAtTheTop - flow->first;
    for (int level = 0; level < SEAMS_FLOW_LEVELS; level++) {
        ((SeamsFlowLevel *)flow->levels.contents)[level] = (SeamsFlowLevel){(uint32_t)MAX(level - flow->first, 0), (uint32_t)count, flow->halfTheRows, 0};
    }
    flow->width = width;
    flow->height = height;
    return true;
}

static inline void seamsFlowDispatch(id<MTL4ComputeCommandEncoder> encoder, id<MTLComputePipelineState> kernel, id<MTL4ArgumentTable> table, NSUInteger width,
                                     NSUInteger height) {
    [encoder barrierAfterEncoderStages:MTLStageDispatch | MTLStageBlit beforeEncoderStages:MTLStageDispatch visibilityOptions:MTL4VisibilityOptionDevice];
    [encoder setComputePipelineState:kernel];
    [encoder setArgumentTable:table];
    [encoder dispatchThreads:MTLSizeMake(width, height, 1) threadsPerThreadgroup:MTLSizeMake(8, 8, 1)];
}

// The luminance of `picture` and its halvings, into the levels of `turn`.
static inline void seamsFlowEncodeLuma(SeamsFlow *flow, id<MTL4ComputeCommandEncoder> encoder, int turn, id<MTLTexture> picture) {
    for (int level = flow->first; level < SEAMS_FLOW_LEVELS - flow->leftOutAtTheTop; level++) {
        id<MTL4ArgumentTable> table = flow->tables[turn][SEAMS_FLOW_TABLE_OF_LUMA + level];
        [table setTexture:(level > flow->first ? flow->lumas[turn][level - 1] : picture).gpuResourceID atIndex:0];
        [table setTexture:flow->lumas[turn][level].gpuResourceID atIndex:1];
        seamsFlowDispatch(encoder, level > flow->first ? flow->nextLuma : flow->luma, table, flow->lumas[turn][level].width, flow->lumas[turn][level].height);
    }
}

// The vectors from the picture of `turn` to the one before (the other turn's luminance), and the field of the frame
// between them. `view` is the address of the frame's SeamsOwnBetweenView.
static inline void seamsFlowEncode(SeamsFlow *flow, id<MTL4ComputeCommandEncoder> encoder, int turn, uint64_t view, id<MTLTexture> picture, id<MTLTexture> before) {
    [encoder barrierAfterEncoderStages:MTLStageDispatch | MTLStageBlit beforeEncoderStages:MTLStageBlit visibilityOptions:MTL4VisibilityOptionDevice];
    [encoder fillBuffer:flow->fieldBuffer range:NSMakeRange(0, flow->fieldBuffer.length) value:0];
    const int first = flow->first;
    for (int level = SEAMS_FLOW_LEVELS - 1 - flow->leftOutAtTheTop; level >= first; level--) {
        id<MTLTexture> now = flow->lumas[turn][level], then = flow->lumas[turn ^ 1][level];
        id<MTL4ArgumentTable> search = flow->tables[turn][SEAMS_FLOW_TABLE_OF_SEARCH + level];
        [search setTexture:now.gpuResourceID atIndex:0];
        [search setTexture:then.gpuResourceID atIndex:1];
        [search setTexture:flow->predicted[level].gpuResourceID atIndex:2];
        [search setTexture:flow->found[level].gpuResourceID atIndex:3];
        [search setAddress:flow->levels.gpuAddress + (NSUInteger)level * sizeof(SeamsFlowLevel) atIndex:0];
        [encoder barrierAfterEncoderStages:MTLStageDispatch | MTLStageBlit beforeEncoderStages:MTLStageDispatch visibilityOptions:MTL4VisibilityOptionDevice];
        [encoder setComputePipelineState:flow->search];
        [encoder setArgumentTable:search];
        // A group of 64 threads has two blocks by two.
        [encoder dispatchThreadgroups:MTLSizeMake((flow->found[level].width + 1) / 2, (flow->found[level].height + 1) / 2, 1) threadsPerThreadgroup:MTLSizeMake(64, 1, 1)];
        id<MTL4ArgumentTable> filter = flow->tables[turn][SEAMS_FLOW_TABLE_OF_FILTER + level];
        [filter setTexture:flow->found[level].gpuResourceID atIndex:0];
        [filter setTexture:flow->filtered[level].gpuResourceID atIndex:1];
        seamsFlowDispatch(encoder, flow->filter, filter, flow->filtered[level].width, flow->filtered[level].height);
        if (level == first) break;
        id<MTL4ArgumentTable> scale = flow->tables[turn][SEAMS_FLOW_TABLE_OF_SCALE + level];
        [scale setTexture:now.gpuResourceID atIndex:0];
        [scale setTexture:then.gpuResourceID atIndex:1];
        [scale setTexture:flow->filtered[level].gpuResourceID atIndex:2];
        [scale setTexture:flow->predicted[level - 1].gpuResourceID atIndex:3];
        seamsFlowDispatch(encoder, flow->scale, scale, flow->predicted[level - 1].width, flow->predicted[level - 1].height);
    }
    id<MTL4ArgumentTable> field = flow->tables[turn][SEAMS_FLOW_TABLE_OF_FIELD];
    [field setTexture:picture.gpuResourceID atIndex:0];
    [field setTexture:before.gpuResourceID atIndex:1];
    [field setTexture:flow->filtered[first].gpuResourceID atIndex:2];
    [field setAddress:view atIndex:0];
    [field setAddress:flow->fieldBuffer.gpuAddress atIndex:1];
    seamsFlowDispatch(encoder, flow->field, field, flow->filtered[first].width, flow->filtered[first].height);
}

NS_ASSUME_NONNULL_END
