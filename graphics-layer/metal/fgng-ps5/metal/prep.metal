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

struct NgSnap
{
    uint data[1];
};

struct NgDil
{
    uint d[1];
};

struct NgKeys
{
    uint k[1];
};

struct NgField
{
    uint f[1];
};

constant uint3 gl_WorkGroupSize [[maybe_unused]] = uint3(8u, 8u, 1u);

kernel void main0(constant NgMotion& ng [[buffer(0)]], device NgKeys& keys [[buffer(1)]], device NgField& field [[buffer(2)]], device NgSnap& snap [[buffer(3)]], device NgDil& dil [[buffer(4)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (any(p >= ng.render_size))
    {
        return;
    }
    uint i = uint((p.y * ng.render_size.x) + p.x);
    float bd = -1.0;
    uint bm = 0u;
    for (int dy = -1; dy <= 1; dy++)
    {
        for (int dx = -1; dx <= 1; dx++)
        {
            int2 q = clamp(p + int2(dx, dy), int2(0), ng.render_size - int2(1));
            uint j = ng.cur + (uint((q.y * ng.render_size.x) + q.x) * 2u);
            float d = as_type<float>(snap.data[j + 1u]);
            if (d > bd)
            {
                bd = d;
                bm = snap.data[j];
            }
        }
    }
    dil.d[i * 2u] = bm;
    dil.d[(i * 2u) + 1u] = as_type<uint>(fast::max(bd, 0.0));
    keys.k[i] = 0u;
    field.f[i * 2u] = 0u;
    field.f[(i * 2u) + 1u] = 0u;
}

