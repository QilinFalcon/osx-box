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

struct NgSnap
{
    uint data[1];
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
uint cell_state(thread const uint& w)
{
    return w & 3u;
}

static inline __attribute__((always_inline))
float cell_depth(thread const uint& w)
{
    return as_type<float>(w & 4294967292u);
}

static inline __attribute__((always_inline))
float metres(thread const float& d)
{
    float _42;
    if (d > 0.0)
    {
        _42 = 0.0500000007450580596923828125 / d;
    }
    else
    {
        _42 = 100000.0;
    }
    return _42;
}

static inline __attribute__((always_inline))
bool a_shows(thread const int2& o, thread const float2& m, thread const float& depth, constant NgMotion& ng, device NgSnap& snap)
{
    int2 ra = clamp(int2((float2(o) + float2(0.5)) + (m * ng.t)), int2(0), ng.render_size - int2(1));
    float param = as_type<float>(snap.data[(ng.prev + (uint((ra.y * ng.render_size.x) + ra.x) * 2u)) + 1u]);
    float zA = metres(param);
    float param_1 = depth;
    float zP = metres(param_1);
    bool _138 = zA > ((zP * 0.9700000286102294921875) - 0.0500000007450580596923828125);
    bool _148;
    if (_138)
    {
        _148 = zA < ((zP * 1.2999999523162841796875) + 1.0);
    }
    else
    {
        _148 = _138;
    }
    return _148;
}

static inline __attribute__((always_inline))
uint cell_word(thread const float& depth, thread const uint& state)
{
    return (as_type<uint>(fast::max(depth, 0.0)) & 4294967292u) | state;
}

kernel void main0(constant NgMotion& ng [[buffer(0)]], device NgSnap& snap [[buffer(1)]], device NgKeys& keys [[buffer(2)]], device NgField& field [[buffer(3)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 o = int2(gl_GlobalInvocationID.xy);
    bool _164 = any(o >= ng.render_size);
    bool _173;
    if (!_164)
    {
        _173 = (ng.flags & 1u) == 0u;
    }
    else
    {
        _173 = _164;
    }
    if (_173)
    {
        return;
    }
    uint i = uint((o.y * ng.render_size.x) + o.x);
    if (keys.k[i] != 0u)
    {
        return;
    }
    uint w = field.f[(i * 2u) + 1u];
    uint param = w;
    bool _211 = cell_state(param) == 0u;
    bool _228;
    if (!_211)
    {
        uint param_1 = w;
        int2 param_2 = o;
        float2 param_3 = float2(as_type<half2>(field.f[i * 2u]));
        float param_4 = cell_depth(param_1);
        _228 = a_shows(param_2, param_3, param_4, ng, snap);
    }
    else
    {
        _228 = _211;
    }
    if (_228)
    {
        return;
    }
    uint bm = 0u;
    float bz = 1000000015047466219876688855040.0;
    bool found = false;
    int _258;
    int _266;
    int _277;
    int _285;
    for (int k = 0; k < 16; k++)
    {
        int r = 12 << (k >> 2);
        if ((k & 3) == 0)
        {
            _258 = r;
        }
        else
        {
            if ((k & 3) == 1)
            {
                _266 = -r;
            }
            else
            {
                _266 = 0;
            }
            _258 = _266;
        }
        if ((k & 3) == 2)
        {
            _277 = r;
        }
        else
        {
            if ((k & 3) == 3)
            {
                _285 = -r;
            }
            else
            {
                _285 = 0;
            }
            _277 = _285;
        }
        int2 q = clamp(o + int2(_258, _277), int2(0), ng.render_size - int2(1));
        uint j = uint((q.y * ng.render_size.x) + q.x) * 2u;
        uint wq = field.f[j + 1u];
        uint param_5 = wq;
        bool _319 = cell_state(param_5) != 0u;
        bool _327;
        if (_319)
        {
            uint param_6 = wq;
            _327 = cell_depth(param_6) < bz;
        }
        else
        {
            _327 = _319;
        }
        bool _342;
        if (_327)
        {
            uint param_7 = wq;
            int2 param_8 = o;
            float2 param_9 = float2(as_type<half2>(field.f[j]));
            float param_10 = cell_depth(param_7);
            _342 = a_shows(param_8, param_9, param_10, ng, snap);
        }
        else
        {
            _342 = _327;
        }
        if (_342)
        {
            uint param_11 = wq;
            bz = cell_depth(param_11);
            bm = field.f[j];
            found = true;
        }
    }
    if (found)
    {
        field.f[i * 2u] = bm;
        float param_12 = bz;
        uint param_13 = 2u;
        field.f[(i * 2u) + 1u] = cell_word(param_12, param_13);
    }
}

