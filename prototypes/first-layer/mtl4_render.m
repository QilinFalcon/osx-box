#import "mtl4_render.h"
static const MTLRenderStages STAGE[STAGES] = {MTLRenderStageVertex, MTLRenderStageFragment, MTLRenderStageMesh, MTLRenderStageObject};
static void finish(void *r) { l4_end_pass(r); }
void l4_render(Render *r, Context *c, id<MTLDevice> device) {
	memset((void *)r, 0, sizeof *r); r->list = c; c->render = r; c->end_render = finish;
	for (int i = 0; i < STAGES; i++) { MTL4ArgumentTableDescriptor *t = [MTL4ArgumentTableDescriptor new]; t.maxBufferBindCount = 31; t.supportAttributeStrides = i == STAGE_VERTEX; r->tables[i] = [device newArgumentTableWithDescriptor:t error:nil]; }
}
static BOOL same(const Targets *a, const Targets *b) {
	if (a->colors != b->colors || a->layers != b->layers || a->width != b->width || a->height != b->height) return NO;
	#define SAME(x) (a->x.texture == b->x.texture && a->x.level == b->x.level && a->x.slice == b->x.slice)
	for (unsigned i = 0; i < a->colors; i++) if (!SAME(color[i])) return NO; return SAME(depth) && SAME(stencil);
}
void l4_targets(Render *r, const Targets *t) { if (same(&r->now, t)) return; l4_end_pass(r); r->now = *t; }
void l4_clear(Render *r, unsigned mask, const MTLClearColor *colors, double depth, uint32_t stencil) {
	for (unsigned i = 0; i < 8; i++) if (mask >> i & 1) { if (i < r->now.colors && r->now.color[i].texture) r->colors[i] = colors[i]; else mask &= ~(1u << i); }
	if (!r->now.depth.texture) mask &= ~0x100u; if (!r->now.stencil.texture) mask &= ~0x200u; if (!mask) return;
	if (r->encoder) { [r->encoder endEncoding]; r->encoder = nil; } // draws before the clear stay before it
	if (mask & 0x100) r->depth = depth; if (mask & 0x200) r->stencil = stencil; r->clear |= mask;
}
static void attach(MTLRenderPassAttachmentDescriptor *a, const Target *t, BOOL clear) { a.texture = t->texture; a.level = t->level; if (t->texture.textureType == MTLTextureType3D) a.depthPlane = t->slice; else a.slice = t->slice; a.loadAction = clear ? MTLLoadActionClear : MTLLoadActionLoad; a.storeAction = MTLStoreActionStore; }
id<MTL4RenderCommandEncoder> l4_pass(Render *r) {
	if (r->encoder) return r->encoder; Context *c = r->list; l4_open(c); if (c->compute) { [c->compute endEncoding]; c->compute = nil; }
	MTL4RenderPassDescriptor *d = [MTL4RenderPassDescriptor new]; const Targets *t = &r->now; for (unsigned i = 0; i < t->colors; i++) if (t->color[i].texture) { attach(d.colorAttachments[i], &t->color[i], r->clear >> i & 1); d.colorAttachments[i].clearColor = r->colors[i]; }
	if (t->depth.texture) { attach(d.depthAttachment, &t->depth, r->clear >> 8 & 1); d.depthAttachment.clearDepth = r->depth; } if (t->stencil.texture) { attach(d.stencilAttachment, &t->stencil, r->clear >> 9 & 1); d.stencilAttachment.clearStencil = r->stencil; }
	BOOL any = t->depth.texture || t->stencil.texture; for (unsigned i = 0; i < t->colors; i++) any |= t->color[i].texture != nil; if (!any) { d.renderTargetWidth = MAX(t->width, 1u); d.renderTargetHeight = MAX(t->height, 1u); d.defaultRasterSampleCount = 1; }
	d.renderTargetArrayLength = t->layers > 1 ? t->layers : 0; r->encoder = [c->buffer renderCommandEncoderWithDescriptor:d]; r->clear = 0; r->has = NO; r->bound = 0; r->passes++; return r->encoder;
}
void l4_end_pass(Render *r) { if (r->clear && !r->encoder) l4_pass(r); if (r->encoder) { [r->encoder endEncoding]; r->encoder = nil; } }
void l4_state(Render *r, const DrawState *s) {
	id<MTL4RenderCommandEncoder> e = l4_pass(r); const DrawState *l = &r->last; BOOL all = !r->has;
	if (all || l->pipeline != s->pipeline) [e setRenderPipelineState:s->pipeline]; if (s->depth && (all || l->depth != s->depth)) [e setDepthStencilState:s->depth];
	if (all || l->cull != s->cull) [e setCullMode:s->cull]; if (all || l->winding != s->winding) [e setFrontFacingWinding:s->winding]; if (all || l->fill != s->fill) [e setTriangleFillMode:s->fill]; if (all || l->clip != s->clip) [e setDepthClipMode:s->clip];
	if (all || l->bias != s->bias || l->slope != s->slope || l->clamp != s->clamp) [e setDepthBias:s->bias slopeScale:s->slope clamp:s->clamp]; id<MTLDepthStencilState> depth = s->depth ?: (all ? nil : l->depth); r->last = *s; r->last.depth = depth; r->has = YES;
}
static void table(Render *r, Stage s) { if (!(r->bound >> s & 1)) { [l4_pass(r) setArgumentTable:r->tables[s] atStages:STAGE[s]]; r->bound |= 1u << s; } }
// Tables are read at the draw, so changing one after a draw does not touch that draw.
void l4_vertices(Render *r, unsigned slot, MTLGPUAddress at, unsigned stride) { table(r, STAGE_VERTEX); if (slot < 25) [r->tables[STAGE_VERTEX] setAddress:at attributeStride:stride atIndex:6 + slot]; }
void l4_bind(Render *r, Stage s, const Arg *args, unsigned n, MTLGPUAddress resources, MTLGPUAddress samplers, const Value *v) {
	l4_pass(r); MTLGPUAddress at = 0; if (!l4_arguments(r->list, args, n, v, &at)) return; table(r, s); id<MTL4ArgumentTable> t = r->tables[s]; [t setAddress:resources atIndex:0]; [t setAddress:samplers atIndex:1]; [t setAddress:at atIndex:2];
}
void l4_draw(Render *r, MTLPrimitiveType type, unsigned start, unsigned count, unsigned instances, unsigned first) { if (count && instances) { [r->encoder drawPrimitives:type vertexStart:start vertexCount:count instanceCount:instances baseInstance:first]; r->draws++; } }
void l4_draw_indexed(Render *r, MTLPrimitiveType type, unsigned count, MTLIndexType wide, MTLGPUAddress at, NSUInteger bytes, unsigned instances, int base, unsigned first) { if (count && instances) { [r->encoder drawIndexedPrimitives:type indexCount:count indexType:wide indexBuffer:at indexBufferLength:bytes instanceCount:instances baseVertex:base baseInstance:first]; r->draws++; } }
void l4_draw_mesh(Render *r, MTLSize g, MTLSize object, MTLSize mesh) { if (g.width && g.height && g.depth) { [r->encoder drawMeshThreadgroups:g threadsPerObjectThreadgroup:object threadsPerMeshThreadgroup:mesh]; r->draws++; } }
void l4_draw_indirect(Render *r, MTLPrimitiveType type, MTLGPUAddress record) { [r->encoder drawPrimitives:type indirectBuffer:record]; r->draws++; }
void l4_draw_indexed_indirect(Render *r, MTLPrimitiveType type, MTLIndexType wide, MTLGPUAddress at, NSUInteger bytes, MTLGPUAddress record) { [r->encoder drawIndexedPrimitives:type indexType:wide indexBuffer:at indexBufferLength:bytes indirectBuffer:record]; r->draws++; }
void l4_draw_mesh_indirect(Render *r, MTLGPUAddress record, MTLSize object, MTLSize mesh) { [r->encoder drawMeshThreadgroupsWithIndirectBuffer:record threadsPerObjectThreadgroup:object threadsPerMeshThreadgroup:mesh]; r->draws++; }
