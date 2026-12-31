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

static inline __attribute__((always_inline))
uint cell_word(thread const float& depth, thread const uint& state)
{
    return (as_type<uint>(fast::max(depth, 0.0)) & 4294967292u) | state;
}

kernel void main0(constant NgMotion& ng [[buffer(0)]], device NgDil& dil [[buffer(1)]], device NgKeys& keys [[buffer(2)]], device NgField& field [[buffer(3)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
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
        bool _123 = any(q < int2(0));
        bool _132;
        if (!_123)
        {
            _132 = any(q >= ng.render_size);
        }
        else
        {
            _132 = _123;
        }
        if (_132)
        {
            continue;
        }
        uint i = uint((q.y * ng.render_size.x) + q.x);
        if (keys.k[i] == key)
        {
            field.f[i * 2u] = bm;
            float param = depth;
            uint param_1 = 2u;
            field.f[(i * 2u) + 1u] = cell_word(param, param_1);
        }
    }
}

