// The title's pipeline description as Metal state (SGA-LAYER-SPEC.md section 74). The engine keeps ready D3D12 records for blend, depth and raster in three tables and names them by index; one program is compiled once and gets a variant per blend record, which is what its derived pipelines are.
#pragma once
#import "mtl4_render.h"
typedef struct { int32_t enable, logic; uint32_t src, dst, op, src_alpha, dst_alpha, op_alpha, logic_op; uint8_t mask, pad[3]; } BlendTarget;
typedef struct { int32_t alpha_to_coverage, independent; BlendTarget target[8]; } BlendRecord;                                    // 0x148 bytes
typedef struct { uint32_t fail, depth_fail, pass, func; } StencilFace;
typedef struct { int32_t depth; uint32_t write, func; int32_t stencil; uint8_t read_mask, write_mask, pad[2]; StencilFace front, back; int32_t bounds; } DepthRecord; // 0x38
typedef struct { uint32_t fill, cull; int32_t front_ccw, bias; float clamp, slope; int32_t clip, multisample, line_aa; uint32_t forced, conservative; } RasterRecord; // 0x2C
typedef struct { uint16_t blend, depth; uint8_t raster, samples, topology, colors[8], depth_format; } PipelineKey; // program object +0x18 to +0x27; formats are DXGI numbers
MTLPixelFormat l4_format(unsigned dxgi);                             // 0: Metal has none
MTLPrimitiveTopologyClass l4_topology(unsigned engine);              // the engine's number (+0x1E)
unsigned l4_samples(unsigned engine);                                // the engine's number (+0x1D, low 7 bits)
id<MTLDepthStencilState> l4_depth_state(id<MTLDevice> d, const DepthRecord *r, BOOL has_depth, BOOL has_stencil);
void l4_raster(const RasterRecord *r, DrawState *s);                 // fills cull, winding, fill, clip and bias
id<MTLRenderPipelineState> l4_pipeline(id<MTL4Compiler> c, MTL4RenderPipelineDescriptor *d, const PipelineKey *k, NSError **e); // d: functions and vertex layout set by the caller; blending stays open
id<MTLRenderPipelineState> l4_pipeline_variant(id<MTL4Compiler> c, id<MTLRenderPipelineState> base, const PipelineKey *k, const BlendRecord *b, NSError **e);
