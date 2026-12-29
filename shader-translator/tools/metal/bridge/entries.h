// The entries of the native library, as crates/winmac-gpu/src/metal/bridge.rs calls them. Every
// struct holds 64-bit words and byte arrays alone, so both sides lay it out alike; both sides
// must match, and `init` checks the ABI. An entry runs on the caller's native stack.
#pragma once
#include <stdint.h>

typedef uint64_t u64;

// Raised with any change of the entries or their structs, on both sides.
enum { ABI = 101 };

struct init_args {
    u64 abi, ok;
    // Samplers of this system take a bias of their own.
    u64 samplers_have_a_bias;
    char err[128];
    // The folder for converted programs; empty: none.
    char cache[512];
};

enum { PROGRAM_REFUSED = 0, PROGRAM_CONVERTED = 1, PROGRAM_NOT_CACHED = 2, NO_ROOM_FOR_THE_PROGRAM = 3 };

struct converted_program_args {
    // The container with its root signature.
    u64 dxil, dxil_len;
    // A pixel program whose second target is the first one's second source.
    u64 dual_source;
    u64 with_bounds, from_the_cache_only;
    // Where the library is written, and behind it the converter's reflection as text.
    u64 bytes, capacity;
    // Also where the room did not reach: what is needed.
    u64 library_len, reflection_len;
    u64 status;
    char name[128];
    char err[256];
};

// One element of the title's vertex layout: the semantic's name as the title gave it,
// DXGI_FORMAT, the vertex buffer slot, the byte offset in a vertex.
struct layout_element {
    char semantic[40];
    u64 semantic_index, format, slot, offset, per_instance, step_rate;
};

enum { LAYOUT_ELEMENTS = 16 };

struct rectangle_stages_args {
    u64 vertex, vertex_len, geometry, geometry_len;
    u64 with_bounds;
    u64 element_count;
    struct layout_element element[LAYOUT_ELEMENTS];
    // Where the libraries are written, one behind the other: object stage, mesh stage, fetch of a vertex.
    u64 bytes, capacity;
    // fetch_len 0: no vertex layout, nothing to link.
    u64 object_len, mesh_len, fetch_len;
    u64 vertex_output_byte_count, payload_byte_count, triangles_per_mesh_threadgroup, runs_of_the_mesh_stage;
    char object_name[128], mesh_name[128], fetch_name[128];
    u64 ok;
    char err[256];
};

struct vm_remap_args { u64 target, src, size, flags, ok, kr, out_addr; };
struct vm_detach_args { u64 target, size, ok; };

struct poll_mouse_args {
    double dx, dy, scroll_y, pressure;
    u64 buttons, captured, stage, pressure_seen, pressure_capable, ok;
};

struct thread_qos_args { u64 qos_class, rt_period_ns, rt_comp_ns, rt_constraint_ns, ok, qos_rc, rt_kr; };

uint32_t converted_program(void *);
uint32_t rectangle_stages(void *);
uint32_t alias_title_memory(void *);
uint32_t detach_title_memory(void *);
uint32_t poll_mouse(void *);
uint32_t set_thread_qos(void *);
