#if !defined(FGNG_LAYOUT) || FGNG_LAYOUT != 3
#error these passes are for a layer that hands them the buffers of layout 3: build the host anew
#endif
#pragma clang diagnostic ignored "-Wmissing-prototypes"

#include <metal_stdlib>
#include <simd/simd.h>

using namespace metal;

struct NgMotion
{
    int2 render_size;
    int2 display_size;
    float t;
    uint cur;
    uint prev;
    uint flags;
    int2 fine_size;
    uint fine;
    uint reach;
    int2 coarse_size;
    uint coarse;
    uint pad1;
};

struct NgField
{
    uint f[1];
};

constant uint3 gl_WorkGroupSize [[maybe_unused]] = uint3(8u, 8u, 1u);

static inline __attribute__((always_inline))
uint cell_state(thread const uint& w)
{
    return w & 3u;
}

static inline __attribute__((always_inline))
float cell_depth(thread const uint& w)
{
    return as_type<float>((w >> uint(2)) & 4294967292u);
}

kernel void main0(constant NgMotion& ng [[buffer(0)]], device NgField& field [[buffer(1)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 o = int2(gl_GlobalInvocationID.xy);
    if (any(o >= ng.coarse_size))
    {
        return;
    }
    uint bm = 0u;
    uint bw = 0u;
    float bd = 1000000015047466219876688855040.0;
    for (int j = 0; j < 4; j++)
    {
        int2 q = (o * int2(2)) + int2(j & 1, j >> 1);
        if (any(q >= ng.fine_size))
        {
            continue;
        }
        uint i = ng.fine + (uint((q.y * ng.fine_size.x) + q.x) * 2u);
        uint w = field.f[i + 1u];
        uint param = w;
        bool _124 = cell_state(param) != 0u;
        bool _132;
        if (_124)
        {
            uint param_1 = w;
            _132 = cell_depth(param_1) < bd;
        }
        else
        {
            _132 = _124;
        }
        if (_132)
        {
            uint param_2 = w;
            bd = cell_depth(param_2);
            bm = field.f[i];
            bw = w;
        }
    }
    uint i_1 = ng.coarse + (uint((o.y * ng.coarse_size.x) + o.x) * 2u);
    field.f[i_1] = bm;
    field.f[i_1 + 1u] = bw;
}

