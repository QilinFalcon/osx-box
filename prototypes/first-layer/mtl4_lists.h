// Command lists of sga on Metal 4 (SGA-LAYER-SPEC.md sections 45, 56, 57, 59). Rules taken from the engine:
// - one command buffer per list; it goes back to the pool right after the commit, not when the GPU is done;
// - an allocator belongs to the upload block it started in and is reset when the GPU is done with that block;
// - contexts record on their own threads without a shared lock on the hot path; the order is fixed only at the commit, up to 256 lists a batch.
#pragma once
#import <Metal/Metal.h>
typedef struct Block Block;
typedef struct { id<MTL4CommandBuffer> __unsafe_unretained buffer; Block *used[8]; unsigned n; } List; // a closed list, with the upload blocks it used
typedef struct { id<MTL4CommandBuffer> __unsafe_unretained buffer; id<MTL4ComputeCommandEncoder> __strong compute; id<MTL4ArgumentTable> __strong table; Block *block; List list; void *render; void (*end_render)(void *); } Context; // render: the pass piece (mtl4_render), ended before a compute encoder or the end of the list
typedef struct { unsigned buffers, blocks, lists, commits, waits, over, errors; } Counts;
void l4_start(id<MTLDevice> device, id<MTL4CommandQueue> queue, unsigned blockLimit);
void l4_context(Context *c);
void l4_open(Context *c);                                       // when something needs a list and there is none
void *l4_upload(Context *c, NSUInteger size, MTLGPUAddress *at); // 256-byte aligned, lives until the GPU has finished the list
id<MTL4ComputeCommandEncoder> l4_compute(Context *c);
List l4_close(Context *c);
uint64_t l4_commit(List *lists, unsigned n);                    // in order; returns the value the queue's event gets
BOOL l4_wait(uint64_t value, unsigned ms);
void l4_scope(void);  // drops what l4_residency added since the last call (the first call only starts a scope); the GPU must be done with it
void l4_strict(void); // tools: end the process at the first GPU error or timeout
Counts l4_counts(void);
double l4_gpu_ms(void); // GPU time of all commits whose feedback has come
void l4_residency(id<MTLAllocation> a);
