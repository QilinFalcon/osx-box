// The native side of the layer's Metal 4 back end: turns the words of one recorded list into
// Metal 4 calls. One call takes a whole list.
//
// The list format is written by src/list.rs; the numbers below are the same as there
// (tests/native_header.rs compares the two files).
//
// The host owns the device, the queue, the command buffer and the order of submission. It
// gives an encoder and an argument table, and knows the pipelines by their handles.
//
// A list is for one sort of encoder. A render list is encoded into a pass the host has open,
// with the host's pipeline and fixed state; it brings the arguments of each stage and the draws.
#pragma once
#import <Metal/Metal.h>
#import "metal4_pass_steps.h"

NS_ASSUME_NONNULL_BEGIN

#define GRAPHICS_LAYER_LIST_FORMAT_MARK 0x5345414D4C340001ull

// The commands of a list, each with its operands (one word each).
enum {
    // pipeline handle
    GRAPHICS_LAYER_COMMAND_SET_COMPUTE_PIPELINE = 1,
    // index in the argument table, GPU address
    GRAPHICS_LAYER_COMMAND_SET_ARGUMENT_ADDRESS = 2,
    // scope, stages after, stages before, visibility options
    GRAPHICS_LAYER_COMMAND_BARRIER = 3,
    // threadgroup counts x, y, z (a zero runs nothing), threads per threadgroup x, y, z
    GRAPHICS_LAYER_COMMAND_DISPATCH = 4,
    // index in the argument table, offset in the list's upload bytes
    GRAPHICS_LAYER_COMMAND_SET_ARGUMENT_TO_UPLOAD = 6,
    // The commands of a render list:
    // render stage, index in that stage's argument table, GPU address
    GRAPHICS_LAYER_COMMAND_SET_STAGE_ARGUMENT_ADDRESS = 7,
    // render stage, index in that stage's argument table, offset in the list's upload bytes
    GRAPHICS_LAYER_COMMAND_SET_STAGE_ARGUMENT_TO_UPLOAD = 8,
    // threadgroup counts x, y, z (a zero draws nothing), threads per object threadgroup x, y, z,
    // threads per mesh threadgroup x, y, z
    GRAPHICS_LAYER_COMMAND_DRAW_MESH_THREADGROUPS = 9,
    // 10 to 26 are the commands of a list that is a whole render pass (metal4_pass_encoder.h).
    // The copies between textures of a compute list (metal4_texture_copies.h). A level is three
    // operands: texture handle, slice, mip level; an origin and a size are three: x, y, z.
    // source texture, target texture: every level of every slice
    GRAPHICS_LAYER_COMMAND_COPY_TEXTURE = 27,
    // source level, target level: the whole level
    GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_LEVEL = 28,
    // source level, source origin, size, target level, target origin
    GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_BOX = 29,
    // 30 is a command of a list that is a whole render pass (metal4_pass_encoder.h).
    // source level, source origin, size, target level, target origin: a box between two
    // formats whose texels or blocks take the same bytes. The bytes of the source's box become
    // the target's, through the host's scratch; the size is the source's, in texels.
    GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_BOX_AS_BYTES = 31,
    // The copies that read or write a buffer (metal4_buffer_copies.h). Bytes of a buffer are
    // two operands: buffer handle, first byte. Both are 0 where the recorder left them open for
    // whoever submits the list to fill in; no host knows a buffer by 0, so a list submitted
    // with a place still open is refused (GRAPHICS_LAYER_LIST_UNKNOWN_BUFFER).
    // source bytes, target bytes, byte count
    GRAPHICS_LAYER_COMMAND_COPY_BUFFER = 32,
    // source bytes, bytes of a row, bytes of an image, size, target level, target origin
    GRAPHICS_LAYER_COMMAND_COPY_BUFFER_TO_TEXTURE = 33,
    // source level, source origin, size, target bytes, bytes of a row, bytes of an image
    GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_TO_BUFFER = 34,
    // threads per threadgroup x, y, z, and the upload offset of the bounded copy of a record of
    // three threadgroup counts, which GRAPHICS_LAYER_COMMAND_BOUND_A_RECORD writes. The list has the
    // barrier between the two.
    GRAPHICS_LAYER_COMMAND_DISPATCH_BY_A_BOUNDED_RECORD = 36,
    // 37 is a command of a list that is a whole render pass (metal4_pass_encoder.h).
    // GPU address of a record of three threadgroup counts, and three upload offsets: the
    // parameters of the bound (12 bytes), the bounded copy (12 bytes) and the word the list
    // adds the threads of its dispatches by such copies up in (4 bytes), the last two each at a
    // multiple of GRAPHICS_LAYER_BOUNDED_RECORD_ALIGNMENT_BYTE_COUNT and not the same. A step in the
    // list's own encoder (GRAPHICS_LAYER_STEP_BOUNDED_COPY_OF_A_DISPATCH_RECORD); the list has the barrier behind
    // what writes the record. Refused with GRAPHICS_LAYER_LIST_NO_STEPS unless the host gave steps.
    GRAPHICS_LAYER_COMMAND_BOUND_A_RECORD = 38,
};

enum {
    GRAPHICS_LAYER_BOUNDED_RECORD_ALIGNMENT_BYTE_COUNT = 64,
    GRAPHICS_LAYER_BOUND_PARAMETERS_BYTE_COUNT = 12,
    GRAPHICS_LAYER_BOUNDED_RECORD_BYTE_COUNT = 12,
    GRAPHICS_LAYER_THREADS_OF_THE_LIST_BYTE_COUNT = 4,
};

// The stages of a render pipeline that have an argument table of their own.
enum {
    GRAPHICS_LAYER_RENDER_STAGE_VERTEX = 0,
    GRAPHICS_LAYER_RENDER_STAGE_FRAGMENT = 1,
    GRAPHICS_LAYER_RENDER_STAGE_MESH = 2,
    GRAPHICS_LAYER_RENDER_STAGE_OBJECT = 3,
    GRAPHICS_LAYER_RENDER_STAGE_COUNT = 4,
};

enum {
    GRAPHICS_LAYER_BARRIER_QUEUE_TO_ENCODER = 1,
    GRAPHICS_LAYER_BARRIER_ENCODER_TO_ENCODER = 2,
    GRAPHICS_LAYER_BARRIER_ENCODER_TO_QUEUE = 3,
};

// Every piece of a list's upload bytes starts at a multiple of this.
enum { GRAPHICS_LAYER_UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT = 16 };

// How many places every argument table has, read by every translated shader: resource heap,
// sampler heap, argument buffer.
enum { GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT = 3 };

// The places only a pipeline made of a geometry program reads (it runs as an object and a mesh
// stage), in the host's layouts, and how many buffer bindings the tables of those two stages
// need for them.
enum {
    // object stage: the numbers of the draw, or the record of a draw from a record
    GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_GEOMETRY_DRAW = 4,
    // object and mesh stage: the sizes of the threadgroups and where the indices are
    GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_GEOMETRY_DRAW_INFO = 5,
    // object stage: address, byte count and stride of each vertex buffer its vertex program reads
    GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_GEOMETRY_VERTEX_BUFFERS = 6,
    GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT_WITH_GEOMETRY = 7,
};

typedef enum SeamsListStatus {
    GRAPHICS_LAYER_LIST_OK = 0,
    GRAPHICS_LAYER_LIST_NOT_A_LIST = 1,
    GRAPHICS_LAYER_LIST_WORD_COUNT_DIFFERS = 2,
    GRAPHICS_LAYER_LIST_TRUNCATED = 3,
    GRAPHICS_LAYER_LIST_UNKNOWN_COMMAND = 4,
    GRAPHICS_LAYER_LIST_WRONG_OPERAND_COUNT = 5,
    GRAPHICS_LAYER_LIST_BAD_OPERAND = 6,
    // What only the native side can know:
    GRAPHICS_LAYER_LIST_UNKNOWN_PIPELINE = 7,
    GRAPHICS_LAYER_LIST_DISPATCH_WITHOUT_PIPELINE = 8,
    // A command of a compute list in a render list, or the other way round.
    GRAPHICS_LAYER_LIST_COMMAND_OF_ANOTHER_ENCODER = 9,
    // What a list that is a whole render pass (metal4_pass_encoder.h) can have wrong besides:
    // Its first command is not the targets of the pass.
    GRAPHICS_LAYER_LIST_NO_TARGETS_FIRST = 10,
    GRAPHICS_LAYER_LIST_TARGETS_AGAIN = 11,
    GRAPHICS_LAYER_LIST_UNKNOWN_TEXTURE = 12,
    // A texture cannot be the target the list makes of it: it is no render target, has no such
    // mip level or layer, is of a format the target cannot have, or its sample count differs
    // from another target's.
    GRAPHICS_LAYER_LIST_TEXTURE_DOES_NOT_FIT_ITS_TARGET = 13,
    // A fixed state names a depth-stencil state the host does not know.
    GRAPHICS_LAYER_LIST_UNKNOWN_DEPTH_STENCIL_STATE = 14,
    GRAPHICS_LAYER_LIST_DRAW_WITHOUT_PIPELINE = 15,
    GRAPHICS_LAYER_LIST_SCISSOR_OUTSIDE_THE_TARGETS = 16,
    // A vertex buffer at a binding the vertex stage's argument table does not have.
    GRAPHICS_LAYER_LIST_VERTEX_BUFFER_BEYOND_THE_TABLE = 17,
    // The list is sound, but Metal gave no encoder for its targets. Nothing was encoded.
    GRAPHICS_LAYER_LIST_PASS_NOT_OPENED = 18,
    // The list sets depth bounds and the host's GPU has no depth bounds test.
    GRAPHICS_LAYER_LIST_NO_DEPTH_BOUNDS_TEST = 19,
    // The list holds a step before the pass and the host gave the encoder no steps.
    GRAPHICS_LAYER_LIST_NO_STEPS = 20,
    // A draw by the results of a step, and the last step before it does not write its results
    // there, or there is none.
    GRAPHICS_LAYER_LIST_NO_STEP_FOR_THE_RESULTS = 21,
    // A step whose results do not lie behind those of the step before it: where another step
    // writes, or out of the order the recorder places them in.
    GRAPHICS_LAYER_LIST_RESULTS_OF_TWO_STEPS = 22,
    // A copy from or to a texture that cannot be made as the list asks
    // (metal4_texture_copies.h, metal4_buffer_copies.h).
    GRAPHICS_LAYER_LIST_TEXTURES_DO_NOT_FIT_THE_COPY = 23,
    // A texture for the programs of a stage at a binding the stage's argument table does not
    // have, or a texture no program may read.
    GRAPHICS_LAYER_LIST_TEXTURE_CANNOT_BE_READ_THERE = 24,
    // A copy that goes through bytes, and the host has no scratch or gave none of the size.
    // Nothing was encoded.
    GRAPHICS_LAYER_LIST_NO_SCRATCH_FOR_THE_COPY = 25,
    // A copy names a buffer the host does not know or bytes past its end.
    GRAPHICS_LAYER_LIST_UNKNOWN_BUFFER = 26,
    // A copy between buffers that would read bytes it writes.
    GRAPHICS_LAYER_LIST_BUFFERS_DO_NOT_FIT_THE_COPY = 27,
    // A pass list counts samples at a place the host's counts do not have, at one place
    // twice, or the host gave no counts.
    GRAPHICS_LAYER_LIST_NO_PLACE_FOR_THE_SAMPLE_COUNT = 28,
    // What a list that makes ray structures (metal4_ray_structures.h) can have wrong besides:
    // A structure the host does not know.
    GRAPHICS_LAYER_LIST_UNKNOWN_STRUCTURE = 40,
    // Triangles to make, and the host gave no kernel for them.
    GRAPHICS_LAYER_LIST_NO_RAY_TRIANGLES = 41,
    // A build of a bottom level without exactly its geometries right in front of it.
    GRAPHICS_LAYER_LIST_GEOMETRIES_DO_NOT_FIT_THE_BUILD = 42,
} SeamsListStatus;

@class SeamsRayTriangles, SeamsRayTimes;

typedef struct SeamsHost {
    void *_Nullable context;
    // The compute pipeline the host knows by this handle, or nil. It must stay alive until the
    // command buffer has been committed.
    id<MTLComputePipelineState> _Nullable (*_Nonnull computePipeline)(void *_Nullable context, uint64_t handle);
    // The texture the host knows by this handle, or nil; alive as long. Asked for the copies of
    // a list only.
    id<MTLTexture> _Nullable (*_Nonnull texture)(void *_Nullable context, uint64_t handle);
    // A buffer of at least `byteCount` bytes that blits may write and read, the caller's alone
    // and alive until the command buffer is done; nil if the host can give none. Asked at most
    // once for a list, and only for one with a copy that goes through bytes
    // (GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_BOX_AS_BYTES). NULL: the host has no scratch.
    id<MTLBuffer> _Nullable (*_Nullable scratchBuffer)(void *_Nullable context, size_t byteCount);
    // The buffer the host knows by this handle, or nil; alive as the textures are. Asked for
    // the copies of a list that read or write a buffer. NULL: the host knows of no buffers.
    id<MTLBuffer> _Nullable (*_Nullable buffer)(void *_Nullable context, uint64_t handle);
    // The steps a list of dispatches bounds its records with, or nil: a list with
    // GRAPHICS_LAYER_COMMAND_BOUND_A_RECORD is then refused. The host has called
    // seamsStepsRunIn for the command buffer the list is encoded into.
    SeamsPassSteps *__unsafe_unretained _Nullable steps;
    // The structure the host knows by this handle, or nil; alive as the textures are. Asked for
    // the ray commands of a list. NULL: the host knows of no structures.
    id<MTLAccelerationStructure> _Nullable (*_Nullable accelerationStructure)(void *_Nullable context, uint64_t handle);
    // The kernel that makes the triangles of bottom levels, or nil: a list that makes
    // triangles is then refused.
    SeamsRayTriangles *__unsafe_unretained _Nullable rayTriangles;
    // Who takes the time of every ray command, or nil.
    SeamsRayTimes *__unsafe_unretained _Nullable rayTimes;
    // Told behind every dispatch, copy, ray command and barrier of a list of dispatches, with the pipeline
    // that is set, for whoever takes the time inside a list; the list goes on in the encoder it answers.
    // NULL: nobody does.
    id<MTL4ComputeCommandEncoder> _Nonnull (*_Nullable encoded)(void *_Nullable context, id<MTL4ComputeCommandEncoder> _Nonnull encoder, uint64_t commandKind,
                                                               uint64_t pipeline);
} SeamsHost;

// A list's own upload bytes, where the host put them for the GPU. The host keeps them alive
// as long as the command buffer the list is encoded into.
typedef struct SeamsListUpload {
    MTLGPUAddress gpuAddress;
    size_t byteCount;
} SeamsListUpload;

// Checks a list completely without encoding anything.
SeamsListStatus graphics_layer_metal4_check_compute_list(const uint64_t *words, size_t wordCount, size_t uploadByteCount,
                                                const SeamsHost *host);

// Encodes a list into `encoder`, with `argumentTable` (at least GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT
// buffer bindings) as its argument table. The list is checked first: unless the result is
// GRAPHICS_LAYER_LIST_OK, nothing at all was encoded.
//
// A copy is encoded where it stands, as work of the blit stage. If a copy of
// the list goes through bytes, the host's scratch is asked for first, one buffer for all of
// them: without it the result is GRAPHICS_LAYER_LIST_NO_SCRATCH_FOR_THE_COPY.
//
// A dispatch whose counts are read from a record at an address nobody filled in (an empty
// word: the memory was not placed for the GPU) is left out, and everything else is encoded.
// `skippedDispatchCount` is how many were left out.
SeamsListStatus graphics_layer_metal4_encode_compute_list(id<MTL4ComputeCommandEncoder> encoder, id<MTL4ArgumentTable> argumentTable,
                                                 const uint64_t *words, size_t wordCount, SeamsListUpload upload,
                                                 const SeamsHost *host, size_t *skippedDispatchCount);

// The stages of the encoder a list has work for: MTLStageBlit if it holds a copy, MTLStageDispatch if it holds anything else but barriers. For a host that orders
// the encoder's earlier work in front of the list. A list that cannot be read has none. Ray
// commands add MTLStageAccelerationStructure, and MTLStageDispatch where triangles are made.
MTLStages graphics_layer_metal4_stages_of_compute_list(const uint64_t *words, size_t wordCount);

// Checks a render list completely without encoding anything.
SeamsListStatus graphics_layer_metal4_check_render_list(const uint64_t *words, size_t wordCount, size_t uploadByteCount);

// Encodes a render list into `encoder`, whose pass is open and whose pipeline and fixed state the
// host has set. `argumentTables` holds one table per render stage, in the order of the stages
// above (each with at least GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT buffer bindings; those of the object and
// the mesh stage with GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT_WITH_GEOMETRY if a list may name the places of
// a geometry pipeline); the tables of the stages the list names are set on the encoder. The list is checked first: unless the result is
// GRAPHICS_LAYER_LIST_OK, nothing at all was encoded.
SeamsListStatus graphics_layer_metal4_encode_render_list(id<MTL4RenderCommandEncoder> encoder,
                                                id<MTL4ArgumentTable> _Nonnull const argumentTables[_Nonnull GRAPHICS_LAYER_RENDER_STAGE_COUNT],
                                                const uint64_t *words, size_t wordCount, SeamsListUpload upload);

NS_ASSUME_NONNULL_END
