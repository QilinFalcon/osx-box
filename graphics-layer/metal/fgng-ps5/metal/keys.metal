#pragma clang diagnostic ignored "-Wunused-variable"

#include <metal_stdlib>
#include <simd/simd.h>
#include <metal_atomic>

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

struct NgDil
{
    uint d[1];
};

struct NgKeys
{
    uint k[1];
};

constant uint3 gl_WorkGroupSize [[maybe_unused]] = uint3(8u, 8u, 1u);

kernel void main0(constant NgMotion& ng [[buffer(0)]], device NgDil& dil [[buffer(1)]], device NgKeys& keys [[buffer(2)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 o = int2(gl_GlobalInvocationID.xy);
    if (any(o >= ng.render_size))
    {
        return;
    }
    uint at = uint((o.y * ng.render_size.x) + o.x) * 2u;
    uint bm = dil.d[at];
    float depth = as_type<float>(dil.d[at + 1u]);
    uint key = as_type<uint>(depth) + 1u;
    int2 f = int2(floor(float2(o) + (float2(as_type<half2>(bm)) * (1.0 - ng.t))));
    for (int j = 0; j < 4; j++)
    {
        int2 q = f + int2(j & 1, j >> 1);
        bool _108 = any(q < int2(0));
        bool _117;
        if (!_108)
        {
            _117 = any(q >= ng.render_size);
        }
        else
        {
            _117 = _108;
        }
        if (_117)
        {
            continue;
        }
        uint i = uint((q.y * ng.render_size.x) + q.x);
        uint _138 = atomic_fetch_max_explicit((device atomic_uint*)&keys.k[i], key, memory_order_relaxed);
    }
}

