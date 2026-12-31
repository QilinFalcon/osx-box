#if !defined(FGNG_LAYOUT) || FGNG_LAYOUT != 3
#error these passes are for a layer that hands them the buffers of layout 3: build the host anew
#endif
#pragma clang diagnostic ignored "-Wmissing-prototypes"
#pragma clang diagnostic ignored "-Wmissing-braces"

#include <metal_stdlib>
#include <simd/simd.h>

using namespace metal;

template<typename T, uint Num>
struct spvUnsafeArray
{
    T elements[Num ? Num : 1];
    
    thread T& operator [] (size_t pos) thread
    {
        return elements[pos];
    }
    constexpr const thread T& operator [] (size_t pos) const thread
    {
        return elements[pos];
    }
    
    device T& operator [] (size_t pos) device
    {
        return elements[pos];
    }
    constexpr const device T& operator [] (size_t pos) const device
    {
        return elements[pos];
    }
    
    constexpr const constant T& operator [] (size_t pos) const constant
    {
        return elements[pos];
    }
    
    threadgroup T& operator [] (size_t pos) threadgroup
    {
        return elements[pos];
    }
    constexpr const threadgroup T& operator [] (size_t pos) const threadgroup
    {
        return elements[pos];
    }
};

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

constant spvUnsafeArray<int, 12> _364 = spvUnsafeArray<int, 12>({ 1, 2, 3, 4, 6, 8, 11, 16, 22, 32, 45, 64 });

static inline __attribute__((always_inline))
uint cell_state(thread const uint& w)
{
    return w & 3u;
}

static inline __attribute__((always_inline))
uint scattered_near(thread const int2& o, constant NgMotion& ng, device NgField& field)
{
    int2 n = (ng.render_size + int2(63)) / int2(64);
    int2 c = o >> int2(6);
    uint near = 0u;
    for (int dy = -1; dy <= 1; dy++)
    {
        for (int dx = -1; dx <= 1; dx++)
        {
            int2 q = c + int2(dx, dy);
            bool _126 = all(q >= int2(0));
            bool _133;
            if (_126)
            {
                _133 = all(q < n);
            }
            else
            {
                _133 = _126;
            }
            bool _163;
            if (_133)
            {
                uint param = field.f[(ng.reach + (uint((q.y * n.x) + q.x) * 2u)) + 1u];
                _163 = cell_state(param) == 2u;
            }
            else
            {
                _163 = _133;
            }
            if (_163)
            {
                near |= (1u << uint((((dy + 1) * 3) + dx) + 1));
            }
        }
    }
    return near;
}

static inline __attribute__((always_inline))
uint near_bit(thread const int& dx, thread const int& dy)
{
    return 1u << uint((((dy + 1) * 3) + dx) + 1);
}

static inline __attribute__((always_inline))
float cell_depth(thread const uint& w)
{
    return as_type<float>((w >> uint(2)) & 4294967292u);
}

static inline __attribute__((always_inline))
float metres(thread const float& d)
{
    float _44;
    if (d > 0.0)
    {
        _44 = 0.0500000007450580596923828125 / d;
    }
    else
    {
        _44 = 100000.0;
    }
    return _44;
}

static inline __attribute__((always_inline))
uint cell_word(thread const float& depth, thread const uint& state)
{
    return (as_type<uint>(fast::clamp(depth, 0.0, 1.99999988079071044921875)) << uint(2)) | state;
}

kernel void main0(constant NgMotion& ng [[buffer(0)]], device NgField& field [[buffer(1)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 o = int2(gl_GlobalInvocationID.xy);
    if (any(o >= ng.fine_size))
    {
        return;
    }
    uint at = ng.fine + (uint((o.y * ng.fine_size.x) + o.x) * 2u);
    uint param = field.f[at + 1u];
    if (cell_state(param) != 0u)
    {
        return;
    }
    bool level0 = (ng.flags & 4u) != 0u;
    uint _246;
    if (level0)
    {
        int2 param_1 = o;
        _246 = scattered_near(param_1, ng, field);
    }
    else
    {
        _246 = 0u;
    }
    uint near = _246;
    if (near != 0u)
    {
        float zmin = 1000000015047466219876688855040.0;
        int n = 0;
        int _279;
        int _301;
        spvUnsafeArray<uint, 8> hit_m;
        spvUnsafeArray<float, 8> hit_d;
        spvUnsafeArray<float, 8> hit_z;
        spvUnsafeArray<int, 8> hit_far;
        for (int k = 0; k < 8; k++)
        {
            if (((k == 0) || (k == 4)) || (k == 5))
            {
                _279 = 1;
            }
            else
            {
                _279 = (((k == 1) || (k == 6)) || (k == 7)) ? (-1) : 0;
            }
            if (((k == 2) || (k == 4)) || (k == 6))
            {
                _301 = 1;
            }
            else
            {
                _301 = (((k == 3) || (k == 5)) || (k == 7)) ? (-1) : 0;
            }
            int2 dir = int2(_279, _301);
            int param_2 = 0;
            int param_3 = 0;
            int param_4 = dir.x;
            int param_5 = 0;
            int param_6 = 0;
            int param_7 = dir.y;
            int param_8 = dir.x;
            int param_9 = dir.y;
            if ((near & (((near_bit(param_2, param_3) | near_bit(param_4, param_5)) | near_bit(param_6, param_7)) | near_bit(param_8, param_9))) == 0u)
            {
                continue;
            }
            for (int s = 0; s < 12; s++)
            {
                int2 q = o + (dir * int2(_364[s]));
                bool _375 = any(q < int2(0));
                bool _384;
                if (!_375)
                {
                    _384 = any(q >= ng.fine_size);
                }
                else
                {
                    _384 = _375;
                }
                if (_384)
                {
                    break;
                }
                uint i = ng.fine + (uint((q.y * ng.fine_size.x) + q.x) * 2u);
                uint w = field.f[i + 1u];
                uint param_10 = w;
                if (cell_state(param_10) == 2u)
                {
                    hit_m[n] = field.f[i];
                    uint param_11 = w;
                    hit_d[n] = cell_depth(param_11);
                    float param_12 = hit_d[n];
                    hit_z[n] = metres(param_12);
                    hit_far[n] = _364[s];
                    zmin = fast::min(zmin, hit_z[n]);
                    n++;
                    break;
                }
            }
        }
        if (n > 0)
        {
            int pick = -1;
            for (int i_1 = 0; i_1 < n; i_1++)
            {
                bool _481 = hit_z[i_1] > ((zmin * 1.14999997615814208984375) + 0.20000000298023223876953125);
                bool _497;
                if (_481)
                {
                    bool _485 = pick < 0;
                    bool _496;
                    if (!_485)
                    {
                        _496 = hit_z[i_1] < hit_z[pick];
                    }
                    else
                    {
                        _496 = _485;
                    }
                    _497 = _496;
                }
                else
                {
                    _497 = _481;
                }
                if (_497)
                {
                    pick = i_1;
                }
            }
            if (pick < 0)
            {
                for (int i_2 = 0; i_2 < n; i_2++)
                {
                    bool _517 = pick < 0;
                    bool _528;
                    if (!_517)
                    {
                        _528 = hit_far[i_2] < hit_far[pick];
                    }
                    else
                    {
                        _528 = _517;
                    }
                    if (_528)
                    {
                        pick = i_2;
                    }
                }
            }
            field.f[at] = hit_m[pick];
            float param_13 = hit_d[pick];
            uint param_14 = 1u;
            field.f[at + 1u] = cell_word(param_13, param_14);
            return;
        }
    }
    int2 pc0 = min((o / int2(2)), (ng.coarse_size - int2(1)));
    if (level0)
    {
        uint i_3 = ng.coarse + (uint((pc0.y * ng.coarse_size.x) + pc0.x) * 2u);
        uint w_1 = field.f[i_3 + 1u];
        uint param_15 = w_1;
        if (cell_state(param_15) == 2u)
        {
            field.f[at] = field.f[i_3];
            uint param_16 = w_1;
            float param_17 = cell_depth(param_16);
            uint param_18 = 1u;
            field.f[at + 1u] = cell_word(param_17, param_18);
            return;
        }
    }
    uint bm = 0u;
    float bd = 1000000015047466219876688855040.0;
    bool found = false;
    for (int dy = -1; dy <= 1; dy++)
    {
        for (int dx = -1; dx <= 1; dx++)
        {
            int2 q_1 = pc0 + int2(dx, dy);
            bool _631 = any(q_1 < int2(0));
            bool _640;
            if (!_631)
            {
                _640 = any(q_1 >= ng.coarse_size);
            }
            else
            {
                _640 = _631;
            }
            if (_640)
            {
                continue;
            }
            uint i_4 = ng.coarse + (uint((q_1.y * ng.coarse_size.x) + q_1.x) * 2u);
            uint w_2 = field.f[i_4 + 1u];
            uint param_19 = w_2;
            bool _666 = cell_state(param_19) != 0u;
            bool _674;
            if (_666)
            {
                uint param_20 = w_2;
                _674 = cell_depth(param_20) < bd;
            }
            else
            {
                _674 = _666;
            }
            if (_674)
            {
                uint param_21 = w_2;
                bd = cell_depth(param_21);
                bm = field.f[i_4];
                found = true;
            }
        }
    }
    if (found)
    {
        field.f[at] = bm;
        float param_22 = bd;
        uint param_23 = 1u;
        field.f[at + 1u] = cell_word(param_22, param_23);
    }
}

