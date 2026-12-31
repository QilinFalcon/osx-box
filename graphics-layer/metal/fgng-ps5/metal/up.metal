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

constant spvUnsafeArray<int, 12> _306 = spvUnsafeArray<int, 12>({ 1, 2, 3, 4, 6, 8, 11, 16, 22, 32, 45, 64 });

static inline __attribute__((always_inline))
uint cell_state(thread const uint& w)
{
    return w & 3u;
}

static inline __attribute__((always_inline))
bool scattered_near(thread const int2& o, constant NgMotion& ng, device NgField& field)
{
    int2 n = (ng.render_size + int2(63)) / int2(64);
    int2 c = o >> int2(6);
    bool any_ = false;
    for (int dy = -1; dy <= 1; dy++)
    {
        for (int dx = -1; dx <= 1; dx++)
        {
            int2 q = c + int2(dx, dy);
            bool _119 = all(q >= int2(0));
            bool _126;
            if (_119)
            {
                _126 = all(q < n);
            }
            else
            {
                _126 = _119;
            }
            if (_126)
            {
                bool _161;
                if (!any_)
                {
                    uint param = field.f[(ng.reach + (uint((q.y * n.x) + q.x) * 2u)) + 1u];
                    _161 = cell_state(param) == 2u;
                }
                else
                {
                    _161 = any_;
                }
                any_ = _161;
            }
        }
    }
    return any_;
}

static inline __attribute__((always_inline))
float cell_depth(thread const uint& w)
{
    return as_type<float>(w & 4294967292u);
}

static inline __attribute__((always_inline))
float metres(thread const float& d)
{
    float _38;
    if (d > 0.0)
    {
        _38 = 0.0500000007450580596923828125 / d;
    }
    else
    {
        _38 = 100000.0;
    }
    return _38;
}

static inline __attribute__((always_inline))
uint cell_word(thread const float& depth, thread const uint& state)
{
    return (as_type<uint>(fast::max(depth, 0.0)) & 4294967292u) | state;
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
    bool _224;
    if (level0)
    {
        int2 param_1 = o;
        _224 = scattered_near(param_1, ng, field);
    }
    else
    {
        _224 = level0;
    }
    if (_224)
    {
        float zmin = 1000000015047466219876688855040.0;
        int n = 0;
        int _248;
        int _271;
        spvUnsafeArray<uint, 8> hit_m;
        spvUnsafeArray<float, 8> hit_d;
        spvUnsafeArray<float, 8> hit_z;
        spvUnsafeArray<int, 8> hit_far;
        for (int k = 0; k < 8; k++)
        {
            if (((k == 0) || (k == 4)) || (k == 5))
            {
                _248 = 1;
            }
            else
            {
                _248 = (((k == 1) || (k == 6)) || (k == 7)) ? (-1) : 0;
            }
            if (((k == 2) || (k == 4)) || (k == 6))
            {
                _271 = 1;
            }
            else
            {
                _271 = (((k == 3) || (k == 5)) || (k == 7)) ? (-1) : 0;
            }
            int2 dir = int2(_248, _271);
            for (int s = 0; s < 12; s++)
            {
                int2 q = o + (dir * int2(_306[s]));
                bool _317 = any(q < int2(0));
                bool _326;
                if (!_317)
                {
                    _326 = any(q >= ng.fine_size);
                }
                else
                {
                    _326 = _317;
                }
                if (_326)
                {
                    break;
                }
                uint i = ng.fine + (uint((q.y * ng.fine_size.x) + q.x) * 2u);
                uint w = field.f[i + 1u];
                uint param_2 = w;
                if (cell_state(param_2) == 2u)
                {
                    hit_m[n] = field.f[i];
                    uint param_3 = w;
                    hit_d[n] = cell_depth(param_3);
                    float param_4 = hit_d[n];
                    hit_z[n] = metres(param_4);
                    hit_far[n] = _306[s];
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
                bool _423 = hit_z[i_1] > ((zmin * 1.14999997615814208984375) + 0.20000000298023223876953125);
                bool _439;
                if (_423)
                {
                    bool _427 = pick < 0;
                    bool _438;
                    if (!_427)
                    {
                        _438 = hit_z[i_1] < hit_z[pick];
                    }
                    else
                    {
                        _438 = _427;
                    }
                    _439 = _438;
                }
                else
                {
                    _439 = _423;
                }
                if (_439)
                {
                    pick = i_1;
                }
            }
            if (pick < 0)
            {
                for (int i_2 = 0; i_2 < n; i_2++)
                {
                    bool _459 = pick < 0;
                    bool _470;
                    if (!_459)
                    {
                        _470 = hit_far[i_2] < hit_far[pick];
                    }
                    else
                    {
                        _470 = _459;
                    }
                    if (_470)
                    {
                        pick = i_2;
                    }
                }
            }
            field.f[at] = hit_m[pick];
            float param_5 = hit_d[pick];
            uint param_6 = 1u;
            field.f[at + 1u] = cell_word(param_5, param_6);
            return;
        }
    }
    int2 pc0 = min((o / int2(2)), (ng.coarse_size - int2(1)));
    if (level0)
    {
        uint i_3 = ng.coarse + (uint((pc0.y * ng.coarse_size.x) + pc0.x) * 2u);
        uint w_1 = field.f[i_3 + 1u];
        uint param_7 = w_1;
        if (cell_state(param_7) == 2u)
        {
            field.f[at] = field.f[i_3];
            uint param_8 = w_1;
            float param_9 = cell_depth(param_8);
            uint param_10 = 1u;
            field.f[at + 1u] = cell_word(param_9, param_10);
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
            bool _572 = any(q_1 < int2(0));
            bool _581;
            if (!_572)
            {
                _581 = any(q_1 >= ng.coarse_size);
            }
            else
            {
                _581 = _572;
            }
            if (_581)
            {
                continue;
            }
            uint i_4 = ng.coarse + (uint((q_1.y * ng.coarse_size.x) + q_1.x) * 2u);
            uint w_2 = field.f[i_4 + 1u];
            uint param_11 = w_2;
            bool _607 = cell_state(param_11) != 0u;
            bool _615;
            if (_607)
            {
                uint param_12 = w_2;
                _615 = cell_depth(param_12) < bd;
            }
            else
            {
                _615 = _607;
            }
            if (_615)
            {
                uint param_13 = w_2;
                bd = cell_depth(param_13);
                bm = field.f[i_4];
                found = true;
            }
        }
    }
    if (found)
    {
        field.f[at] = bm;
        float param_14 = bd;
        uint param_15 = 1u;
        field.f[at + 1u] = cell_word(param_14, param_15);
    }
}

