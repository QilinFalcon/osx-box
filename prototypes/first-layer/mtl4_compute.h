// One compute dispatch bound as WinMac's translated shaders expect (SGA-LAYER-SPEC.md section 63), on top of mtl4_lists.
#pragma once
#import "mtl4_lists.h"
typedef enum { ARG_CONSTANTS, ARG_ADDRESS, ARG_SAMPLERS } ArgKind; // a root constant block, a root buffer or table address, the static samplers' table (always last)
typedef struct { ArgKind kind; unsigned dwords; } Arg;
typedef struct { uint64_t address, texture, meta; } HeapEntry; // 24 bytes, one per descriptor slot of the title's heap
typedef struct { id<MTLComputePipelineState> __unsafe_unretained pipeline; MTLSize group; const Arg *args; unsigned n; } Program;
typedef struct { const uint32_t *constants; uint64_t address; } Value;
unsigned l4_layout(const Arg *args, unsigned n, unsigned *offsets); // bytes of the argument buffer; offsets[i] of each
BOOL l4_arguments(Context *c, const Arg *args, unsigned n, const Value *v, MTLGPUAddress *at); // writes the argument buffer; *at stays 0 when there are none
BOOL l4_dispatch(Context *c, const Program *p, MTLGPUAddress resources, MTLGPUAddress samplers, const Value *v, MTLSize groups); // no barrier: the caller sends what mtl4_barrier says
BOOL l4_dispatch_indirect(Context *c, const Program *p, MTLGPUAddress resources, MTLGPUAddress samplers, const Value *v, MTLGPUAddress record);
