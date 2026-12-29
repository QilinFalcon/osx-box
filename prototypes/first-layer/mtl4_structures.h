// The table from the title's structure addresses to Metal structures, and the title's instance records written as Metal's (SGA-LAYER-SPEC.md section 73). On the console a structure is bytes at an address and an instance names it by that address; a Metal structure is an object, so the address becomes its name.
#pragma once
#import <Metal/Metal.h>
typedef struct { float transform[12]; uint32_t id_mask, contribution_flags; uint64_t structure; } TitleInstance; // 64 bytes: 24-bit id + 8-bit mask, 24-bit contribution + 8 option bits (the same values in Metal)
typedef struct { uint64_t structure, contributions; uint64_t rest[6]; } TopHeader; // what a translated shader's structure slot points at: the top level's resource id, the address of one dword an instance
void l4_structure_put(uint64_t address, id<MTLAccelerationStructure> s, uint64_t now); // built or copied there; what stood there is let go once the queue has passed `now` (the value the next commit will get)
id<MTLAccelerationStructure> l4_structure_get(uint64_t address);                      // nil: nothing was built there
unsigned l4_structures_end(uint64_t from, uint64_t to, uint64_t now);                 // the title frees [from, to): the structures named there end; how many
void l4_structures_passed(uint64_t done);                                             // the GPU has finished everything up to `done`
unsigned l4_structures_waiting(void);
unsigned l4_instances(const TitleInstance *from, unsigned n, id<MTLAccelerationStructure> stand_in, MTLIndirectAccelerationStructureInstanceDescriptor *records, uint32_t *contributions); // how many name nothing: they get the stand-in and mask 0, so the instances after them keep their numbers. The top level's descriptor must say MTLMatrixLayoutRowMajor
