#import "mtl4_compute.h"
unsigned l4_layout(const Arg *a, unsigned n, unsigned *offsets) {
	unsigned at = 0; for (unsigned i = 0; i < n; i++) { if (a[i].kind == ARG_CONSTANTS) { offsets[i] = at; at += 4 * a[i].dwords; } else { at = (at + 7) & ~7u; offsets[i] = at; at += 8; } } return at;
}
BOOL l4_arguments(Context *c, const Arg *args, unsigned n, const Value *v, MTLGPUAddress *place) {
	unsigned offsets[64]; if (n > 64) return NO; unsigned size = l4_layout(args, n, offsets);
	if (size) { char *to = l4_upload(c, size, place); if (!to) return NO; memset(to, 0, size); for (unsigned i = 0; i < n; i++) { if (args[i].kind != ARG_CONSTANTS) memcpy(to + offsets[i], &v[i].address, 8); else if (v[i].constants) memcpy(to + offsets[i], v[i].constants, 4 * args[i].dwords); } }
	return YES;
}
static id<MTL4ComputeCommandEncoder> bind(Context *c, const Program *p, MTLGPUAddress resources, MTLGPUAddress samplers, const Value *v) {
	MTLGPUAddress at = 0; if (!l4_arguments(c, p->args, p->n, v, &at)) return nil;
	id<MTL4ComputeCommandEncoder> e = l4_compute(c);
	[c->table setAddress:resources atIndex:0]; [c->table setAddress:samplers atIndex:1]; [c->table setAddress:at atIndex:2]; [e setComputePipelineState:p->pipeline]; return e;
}
BOOL l4_dispatch(Context *c, const Program *p, MTLGPUAddress r, MTLGPUAddress s, const Value *v, MTLSize g) {
	if (!g.width || !g.height || !g.depth) return YES; id<MTL4ComputeCommandEncoder> e = bind(c, p, r, s, v); [e dispatchThreadgroups:g threadsPerThreadgroup:p->group]; return e != nil;
}
BOOL l4_dispatch_indirect(Context *c, const Program *p, MTLGPUAddress r, MTLGPUAddress s, const Value *v, MTLGPUAddress record) {
	id<MTL4ComputeCommandEncoder> e = bind(c, p, r, s, v); [e dispatchThreadgroupsWithIndirectBuffer:record threadsPerThreadgroup:p->group]; return e != nil;
}
