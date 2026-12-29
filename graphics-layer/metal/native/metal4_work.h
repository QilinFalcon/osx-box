// Recorded lists of the layer as one commit of its queue: their upload bytes, the argument
// tables, an encoder for each list, and the order between them.
#pragma once
#import "metal4_where_a_commit_is.h"
#import "metal4_encoder.h"
#import "metal4_pass_encoder.h"
#import "metal4_queue.h"
#import "metal4_upscale.h"

NS_ASSUME_NONNULL_BEGIN

enum {
    // A list of dispatches and copies.
    GRAPHICS_LAYER_WORK_COMPUTE = 0,
    GRAPHICS_LAYER_WORK_PASS = 1,
    // The words of an upscale (metal4_upscale.h). One that is not encoded is counted in its
    // results and refuses nothing.
    GRAPHICS_LAYER_WORK_UPSCALE = 2,
};

typedef struct SeamsWork {
    uint64_t kind;
    const uint64_t *words;
    size_t wordCount;
    const void *_Nullable uploadBytes;
    size_t uploadByteCount;
    // Of an upscale only.
    _Atomic(uint64_t) *_Nullable results;
    // Where the game asked for the work, for its name in a capture; 0 where that is not known.
    uint64_t place;
    // Not 0: it reads what the stage that builds ray structures writes (`waits_for_ray_structures` of
    // the list). An upscale always waits.
    uint64_t waitsForRayStructures;
} SeamsWork;

// What the handles in the lists name.
typedef struct SeamsObjects {
    void *_Nullable context;
    id<MTLComputePipelineState> _Nullable (*_Nonnull computePipeline)(void *_Nullable context, uint64_t handle);
    id<MTLRenderPipelineState> _Nullable (*_Nonnull renderPipeline)(void *_Nullable context, uint64_t handle);
    id<MTLDepthStencilState> _Nullable (*_Nonnull depthStencilState)(void *_Nullable context, uint64_t handle);
    id<MTLTexture> _Nullable (*_Nonnull texture)(void *_Nullable context, uint64_t handle);
    id<MTLBuffer> _Nullable (*_Nonnull buffer)(void *_Nullable context, uint64_t handle);
    id<MTLAccelerationStructure> _Nullable (*_Nonnull accelerationStructure)(void *_Nullable context, uint64_t handle);
} SeamsObjects;

typedef struct SeamsCommitResult {
    // Not GRAPHICS_LAYER_LIST_OK: a list was refused, and nothing was committed.
    SeamsListStatus status;
    size_t refusedWork;
    uint64_t commit;
    // Commands whose memory had no address for the GPU.
    size_t skippedCommandCount;
} SeamsCommitResult;

// The timestamps of all of them lie in one counter heap, made for the first and kept.
enum { GRAPHICS_LAYER_MOST_TIMED_COMMITS = 192, GRAPHICS_LAYER_MOST_TIMESTAMPS = 4096 };

typedef enum SeamsTimesStatus {
    GRAPHICS_LAYER_TIMES_GIVEN = 0,
    // The GPU has not run the commit yet: ask again.
    GRAPHICS_LAYER_TIMES_NOT_RUN_YET = 1,
    // The commit was not timed, its times were given before, or they do not fit.
    GRAPHICS_LAYER_TIMES_NONE = 2,
} SeamsTimesStatus;

// GRAPHICS_LAYER_TIME_INSIDE=<hexadecimal place> in the environment: of a timed commit, the pieces from that place
// in the game (told by its last four digits, which the image's address leaves alone) have the time of
// each command inside them written to the error stream. A tool; unset, nothing of it runs.

// The top bit of the way of the trial says the same of every piece, while the game runs (frame_book/trial.rs).
#define GRAPHICS_LAYER_EVERY_COMMAND_IS_TIMED (1ull << 63)

// Used by the one thread that commits.
API_AVAILABLE(macos(26.0))
@interface SeamsWorkQueue : NSObject
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device queue:(SeamsQueue *)queue objects:(SeamsObjects)objects;
@property(nonatomic, readonly) SeamsQueue *queue;
@property(nonatomic, readonly, nullable) SeamsPassSteps *steps;
@property(nonatomic, readonly) SeamsSampleCounts *sampleCounts;
// Nil: every upscale is refused, and no frames in between are made.
@property(nonatomic, nullable) SeamsUpscaler *upscaler;
@property(nonatomic, nullable) SeamsFramesBetween *framesBetween;
// Every list waits for all work before it: of this commit and of the earlier ones.
// `timed`: the GPU notes its clock in front of each piece of work and behind it, in the
// heap of timestamps (`timesOfCommit:`). Not timed, nothing is written. A commit asked for while GRAPHICS_LAYER_MOST_TIMED_COMMITS wait is not timed.
// `where`: kept up to date while the commit is encoded (metal4_where_a_commit_is.h).
// When the works of the next commit were handed in, as SeamsOpenCommandBuffer has it.
@property(nonatomic) double handedInAt;
@property(nonatomic) BOOL timesEveryCommand;
- (SeamsCommitResult)commit:(const SeamsWork *)works count:(size_t)count timed:(bool)timed where:(nullable SeamsWhereACommitIs *)where;
// The GPU's clock in front of and behind each piece of the timed commit `commit`, two
// words a piece in the order of its pieces, in ticks of `ticksASecond`; given once, then
// forgotten.
- (SeamsTimesStatus)timesOfCommit:(uint64_t)commit into:(uint64_t *)times capacity:(size_t)capacity count:(size_t *)count ticksASecond:(uint64_t *)ticksASecond;
@end

NS_ASSUME_NONNULL_END
