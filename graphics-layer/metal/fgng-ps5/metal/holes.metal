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

struct NgSnap
{
    uint data[1];
};

struct NgUiState
{
    uint w[1];
};

struct NgField
{
    uint f[1];
};

struct NgDil
{
    uint d[1];
};

constant uint3 gl_WorkGroupSize [[maybe_unused]] = uint3(8u, 8u, 1u);

static inline __attribute__((always_inline))
float depth_of(thread const uint& slot, thread int2& r, constant NgMotion& ng, device NgSnap& snap)
{
    r = clamp(r, int2(0), ng.render_size - int2(1));
    return as_type<float>(snap.data[(slot + (uint((r.y * ng.render_size.x) + r.x) * 2u)) + 1u]);
}

static inline __attribute__((always_inline))
int2 car_texel(thread float& depth, constant NgMotion& ng, device NgSnap& snap)
{
    int y = int(float(ng.render_size.y) * 0.62000000476837158203125);
    int2 at = int2(int(float(ng.render_size.x) * 0.439999997615814208984375), y);
    depth = -1.0;
    for (int j = 0; j < 5; j++)
    {
        int2 q = int2(int(float(ng.render_size.x) * (0.439999997615814208984375 + (0.02999999932944774627685546875 * float(j)))), y);
        uint param = ng.cur;
        int2 param_1 = q;
        float _171 = depth_of(param, param_1, ng, snap);
        float d = _171;
        if (d > depth)
        {
            depth = d;
            at = q;
        }
    }
    return at;
}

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

static inline __attribute__((always_inline))
float metres(thread const float& d)
{
    float _51;
    if (d > 0.0)
    {
        _51 = 0.0500000007450580596923828125 / d;
    }
    else
    {
        _51 = 100000.0;
    }
    return _51;
}

static inline __attribute__((always_inline))
bool a_shows(thread const int2& o, thread const float2& m, thread const float& depth, constant NgMotion& ng, device NgSnap& snap)
{
    int2 ra = clamp(int2((float2(o) + float2(0.5)) + (m * ng.t)), int2(0), ng.render_size - int2(1));
    float param = as_type<float>(snap.data[(ng.prev + (uint((ra.y * ng.render_size.x) + ra.x) * 2u)) + 1u]);
    float zA = metres(param);
    float param_1 = depth;
    float zP = metres(param_1);
    bool _232 = zA > ((zP * 0.9700000286102294921875) - 0.0500000007450580596923828125);
    bool _242;
    if (_232)
    {
        _242 = zA < ((zP * 1.2999999523162841796875) + 1.0);
    }
    else
    {
        _242 = _232;
    }
    return _242;
}

static inline __attribute__((always_inline))
uint cell_word(thread const float& depth, thread const uint& state)
{
    return (as_type<uint>(fast::clamp(depth, 0.0, 1.99999988079071044921875)) << uint(2)) | state;
}

kernel void main0(constant NgMotion& ng [[buffer(0)]], device NgSnap& snap [[buffer(1)]], device NgField& field [[buffer(3)]], device NgDil& dil [[buffer(4)]], device NgUiState& uist [[buffer(5)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 o = int2(gl_GlobalInvocationID.xy);
    bool _258 = any(o >= ng.render_size);
    bool _266;
    if (!_258)
    {
        _266 = (ng.flags & 1u) == 0u;
    }
    else
    {
        _266 = _258;
    }
    if (_266)
    {
        return;
    }
    if (all(o == int2(0)))
    {
        float param;
        int2 _278 = car_texel(param, ng, snap);
        float car_depth = param;
        int2 car = _278;
        uist.w[1024] = uint(car.x);
        uist.w[1025] = uint(car.y);
        uist.w[1026] = as_type<uint>(car_depth);
    }
    uint i = uint((o.y * ng.render_size.x) + o.x);
    uint w = field.f[(i * 2u) + 1u];
    uint param_1 = w;
    if (cell_state(param_1) == 2u)
    {
        return;
    }
    uint param_2 = w;
    bool _328 = cell_state(param_2) == 0u;
    bool _345;
    if (!_328)
    {
        uint param_3 = w;
        int2 param_4 = o;
        float2 param_5 = float2(as_type<half2>(field.f[i * 2u]));
        float param_6 = cell_depth(param_3);
        _345 = a_shows(param_4, param_5, param_6, ng, snap);
    }
    else
    {
        _345 = _328;
    }
    if (_345)
    {
        return;
    }
    uint bm = 0u;
    float bz = 1000000015047466219876688855040.0;
    bool found = false;
    int _374;
    int _382;
    int _393;
    int _401;
    for (int k = 0; k < 16; k++)
    {
        int r = 12 << (k >> 2);
        if ((k & 3) == 0)
        {
            _374 = r;
        }
        else
        {
            if ((k & 3) == 1)
            {
                _382 = -r;
            }
            else
            {
                _382 = 0;
            }
            _374 = _382;
        }
        if ((k & 3) == 2)
        {
            _393 = r;
        }
        else
        {
            if ((k & 3) == 3)
            {
                _401 = -r;
            }
            else
            {
                _401 = 0;
            }
            _393 = _401;
        }
        int2 q = clamp(o + int2(_374, _393), int2(0), ng.render_size - int2(1));
        uint j = uint((q.y * ng.render_size.x) + q.x) * 2u;
        uint wq = field.f[j + 1u];
        uint param_7 = wq;
        bool _435 = cell_state(param_7) != 0u;
        bool _443;
        if (_435)
        {
            uint param_8 = wq;
            _443 = cell_depth(param_8) < bz;
        }
        else
        {
            _443 = _435;
        }
        bool _458;
        if (_443)
        {
            uint param_9 = wq;
            int2 param_10 = o;
            float2 param_11 = float2(as_type<half2>(field.f[j]));
            float param_12 = cell_depth(param_9);
            _458 = a_shows(param_10, param_11, param_12, ng, snap);
        }
        else
        {
            _458 = _443;
        }
        if (_458)
        {
            uint param_13 = wq;
            bz = cell_depth(param_13);
            bm = field.f[j];
            found = true;
        }
    }
    if (found)
    {
        dil.d[i * 2u] = bm;
        float param_14 = bz;
        uint param_15 = 2u;
        dil.d[(i * 2u) + 1u] = cell_word(param_14, param_15);
        field.f[(i * 2u) + 1u] = (w & 4294967292u) | 3u;
    }
}

