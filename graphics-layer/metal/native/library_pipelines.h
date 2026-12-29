// The entries of the layer's native library for pipelines (`library.h`, numbers 24 and 25): a
// pipeline made by Metal 4's compiler from the bytes of Metal libraries, as the shader
// translation gives them. A pipeline is held once for whoever asked and goes back through
// GRAPHICS_LAYER_LIBRARY_GIVE_BACK.
#pragma once
#import <Metal/Metal.h>

enum { GRAPHICS_LAYER_PIPELINE_MOST_COLOURS = 8, GRAPHICS_LAYER_PIPELINE_MESSAGE_BYTE_COUNT = 512 };

// A function by its name in the bytes of a library. Library 0: the pipeline has no such stage.
typedef struct SeamsProgram {
    uint64_t library, libraryByteCount, name;
    // A function linked into this one, which calls it by its name; library 0: none.
    uint64_t linkedLibrary, linkedLibraryByteCount, linkedName;
    // The stages of the converter's emulation take two constants: no tessellation, and how
    // many bytes the vertex program writes for a vertex. 0: a program without constants.
    uint64_t vertexOutputByteCount;
} SeamsProgram;

typedef struct SeamsPipelineColour {
    // MTLPixelFormat; 0: no target here.
    uint64_t pixelFormat, blends;
    // MTLBlendFactor and MTLBlendOperation: source, target, operation.
    uint64_t colour[3], alpha[3];
    // MTLColorWriteMask.
    uint64_t writeMask;
} SeamsPipelineColour;

typedef struct SeamsVertexAttribute {
    // The place in the vertex descriptor, MTLVertexFormat, the byte in a vertex.
    uint64_t attribute, format, offset;
    // The buffer binding it is read from, whose stride the draw says.
    uint64_t buffer, stepFunction, stepRate;
} SeamsVertexAttribute;

typedef struct SeamsLibraryComputePipeline {
    SeamsProgram program;
    // Every dispatch of the pipeline has this threadgroup.
    uint64_t threadsPerThreadgroup[3];
    // 0: not made, and the message says why.
    uint64_t pipeline;
    char message[GRAPHICS_LAYER_PIPELINE_MESSAGE_BYTE_COUNT];
} SeamsLibraryComputePipeline;

typedef struct SeamsLibraryRenderPipeline {
    // A vertex stage, or a mesh stage with or without an object stage before it.
    SeamsProgram vertex, object, mesh, fragment;
    SeamsPipelineColour colours[GRAPHICS_LAYER_PIPELINE_MOST_COLOURS];
    uint64_t rasterSampleCount, alphaToCoverage;
    // For a vertex stage: MTLPrimitiveTopologyClass and SeamsVertexAttribute.
    uint64_t topology, attributes, attributeCount;
    // For a mesh stage whose every draw has this threadgroup; zeros: the draws say.
    uint64_t threadsPerMeshThreadgroup[3];
    // 0: not made, and the message says why.
    uint64_t pipeline;
    uint64_t mostThreadsPerObjectThreadgroup;
    char message[GRAPHICS_LAYER_PIPELINE_MESSAGE_BYTE_COUNT];
} SeamsLibraryRenderPipeline;

// Called once, when the library has its device. False: the device has no Metal 4 compiler.
BOOL graphics_layer_library_pipelines_use(id<MTLDevice> device);

int32_t graphics_layer_library_compute_pipeline(void *words);
int32_t graphics_layer_library_render_pipeline(void *words);
