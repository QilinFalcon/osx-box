// Targets, clears and draws of sga on Metal 4 (SGA-LAYER-SPEC.md sections 40, 41, 66), on top of mtl4_lists and mtl4_compute.
// Rules taken from the engine: a render pass can only begin at the targets step of a draw; a clear is always the whole view and is followed by use as a target, so it becomes a load action; asking for the same targets again changes nothing.
#pragma once
#import "mtl4_compute.h"
typedef struct { id<MTLTexture> __unsafe_unretained texture; unsigned level, slice; } Target;
typedef struct { Target color[8], depth, stencil; unsigned colors, layers, width, height; } Targets; // width and height: only for a pass without any target (the engine draws into written textures alone), from its viewport
typedef enum { STAGE_VERTEX, STAGE_FRAGMENT, STAGE_MESH, STAGE_OBJECT, STAGES } Stage;
typedef struct { id<MTLRenderPipelineState> __unsafe_unretained pipeline; id<MTLDepthStencilState> __unsafe_unretained depth; MTLCullMode cull; MTLWinding winding; MTLTriangleFillMode fill; MTLDepthClipMode clip; float bias, slope, clamp; } DrawState;
typedef struct { Targets now, open; unsigned clear; MTLClearColor colors[8]; double depth; uint32_t stencil; // `clear`: bit i = colour i, 8 = depth, 9 = stencil, waiting for the next pass
	id<MTL4RenderCommandEncoder> __strong encoder; id<MTL4ArgumentTable> __strong tables[STAGES]; DrawState last; BOOL has; unsigned passes, draws, bound; Context *list; } Render;
void l4_render(Render *r, Context *c, id<MTLDevice> device);
void l4_targets(Render *r, const Targets *t);
void l4_clear(Render *r, unsigned mask, const MTLClearColor *colors, double depth, uint32_t stencil);
id<MTL4RenderCommandEncoder> l4_pass(Render *r);     // begins the pass if it is not open: viewport, scissor, references and barriers go on this encoder
void l4_end_pass(Render *r);                         // also runs clears that no draw followed
void l4_state(Render *r, const DrawState *s);
void l4_vertices(Render *r, unsigned slot, MTLGPUAddress at, unsigned stride);
void l4_bind(Render *r, Stage s, const Arg *args, unsigned n, MTLGPUAddress resources, MTLGPUAddress samplers, const Value *v);
void l4_draw(Render *r, MTLPrimitiveType type, unsigned start, unsigned count, unsigned instances, unsigned first);
void l4_draw_indexed(Render *r, MTLPrimitiveType type, unsigned count, MTLIndexType wide, MTLGPUAddress indices, NSUInteger bytes, unsigned instances, int base, unsigned first);
void l4_draw_mesh(Render *r, MTLSize groups, MTLSize object, MTLSize mesh);
void l4_draw_indirect(Render *r, MTLPrimitiveType type, MTLGPUAddress record);
void l4_draw_indexed_indirect(Render *r, MTLPrimitiveType type, MTLIndexType wide, MTLGPUAddress indices, NSUInteger bytes, MTLGPUAddress record);
void l4_draw_mesh_indirect(Render *r, MTLGPUAddress record, MTLSize object, MTLSize mesh);
