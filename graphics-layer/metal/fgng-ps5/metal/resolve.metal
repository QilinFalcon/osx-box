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

// Implementation of signed integer mod accurate to SPIR-V specification
template<typename Tx, typename Ty>
inline Tx spvSMod(Tx x, Ty y)
{
    Tx remainder = x - y * (x / y);
    return select(Tx(remainder + y), remainder, remainder == 0 || (x >= 0) == (y >= 0));
}

struct Point
{
    float2 m;
    float depth;
    short hole;
    short own;
    short band;
    short ring;
    short carried;
    float2 mA;
    float2 seamB;
    float2 seamA;
    float2 seamM;
    float2 seamA0;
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

struct NgSnap
{
    uint data[1];
};

struct NgField
{
    uint f[1];
};

struct NgUiBuf
{
    uint w[1];
};

struct NgUiState
{
    uint w[1];
};

struct NgDil
{
    uint d[1];
};

constant uint3 gl_WorkGroupSize [[maybe_unused]] = uint3(8u, 8u, 1u);

struct NgUi
{
    uint flags;
    uint frame;
    uint maskB;
    uint maskA;
    uint list;
    uint ntimes;
    float t0;
    float t1;
    int2 render_size;
    float to_render;
    uint snapB;
    int2 display_size;
    uint sampB;
    uint result;
};

constant spvUnsafeArray<int2, 4> _561 = spvUnsafeArray<int2, 4>({ int2(1, 0), int2(-1, 0), int2(0, 1), int2(0, -1) });

static inline __attribute__((always_inline))
bool scene_frame(thread const int2& p, thread const float& t, texture2d<float> older, sampler olderSmplr, texture2d<float> newer, sampler newerSmplr, texture2d<float, access::write> dst)
{
    if (true)
    {
        return false;
    }
    if (false)
    {
        dst.write(mix(older.read(uint2(p), 0), newer.read(uint2(p), 0), float4(t)), uint2(p));
    }
    else
    {
        float4 _3177;
        if (t < 0.5)
        {
            _3177 = older.read(uint2(p), 0);
        }
        else
        {
            _3177 = newer.read(uint2(p), 0);
        }
        dst.write(_3177, uint2(p));
    }
    return true;
}

static inline __attribute__((always_inline))
float4 px(texture2d<float> s, sampler sSmplr, thread const int2& q, constant NgMotion& ng)
{
    return s.read(uint2(clamp(q, int2(0), ng.display_size - int2(1))), 0) * 255.0;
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
uint texel(thread int2& r, constant NgMotion& ng)
{
    r = clamp(r, int2(0), ng.render_size - int2(1));
    return uint((r.y * ng.render_size.x) + r.x) * 2u;
}

static inline __attribute__((always_inline))
float2 motion_of(thread const uint& slot, thread const int2& r, constant NgMotion& ng, const device NgSnap& snap)
{
    int2 param = r;
    uint _877 = texel(param, ng);
    return float2(as_type<half2>(snap.data[slot + _877]));
}

static inline __attribute__((always_inline))
bool no_motion(thread const float2& v)
{
    return dot(v, v) >= 2560000.0;
}

static inline __attribute__((always_inline))
bool on_screen(thread const float2& q, thread const float2& size)
{
    bool _901 = all(q >= float2(0.0));
    bool _908;
    if (_901)
    {
        _908 = all(q < size);
    }
    else
    {
        _908 = _901;
    }
    return _908;
}

static inline __attribute__((always_inline))
float2 own_at(thread const uint& slot, thread const float2& x, thread const float& s, constant NgMotion& ng, const device NgSnap& snap)
{
    uint param = slot;
    int2 param_1 = int2(x / float2(s));
    return motion_of(param, param_1, ng, snap) * s;
}

static inline __attribute__((always_inline))
float depth_of(thread const uint& slot, thread const int2& r, constant NgMotion& ng, const device NgSnap& snap)
{
    int2 param = r;
    uint _865 = texel(param, ng);
    return as_type<float>(snap.data[(slot + _865) + 1u]);
}

static inline __attribute__((always_inline))
float metres(thread const float& d)
{
    float _307;
    if (d > 0.0)
    {
        _307 = 0.0500000007450580596923828125 / d;
    }
    else
    {
        _307 = 100000.0;
    }
    return _307;
}

static inline __attribute__((always_inline))
float3 ad3(thread const float4& a, thread const float4& b)
{
    return abs(a.xyz - b.xyz);
}

static inline __attribute__((always_inline))
float mx3(thread const float3& v)
{
    return fast::max(v.x, fast::max(v.y, v.z));
}

static inline __attribute__((always_inline))
void fill_fix(thread Point& pt, thread const int2& p, thread const int2& r, thread const float& t, thread const float& s, thread const float2& size, thread const float4& pa, thread const float4& pb, constant NgMotion& ng, const device NgSnap& snap, const device NgField& field)
{
    float2 c = float2(p) + float2(0.5);
    uint param = ng.prev;
    int2 param_1 = r;
    float2 mA0 = motion_of(param, param_1, ng, snap) * s;
    uint param_2 = ng.cur;
    int2 param_3 = r;
    float2 mB0 = motion_of(param_2, param_3, ng, snap) * s;
    bool _949;
    if (bool(pt.hole))
    {
        _949 = dot(mB0, mB0) > 64.0;
    }
    else
    {
        _949 = bool(pt.hole);
    }
    bool _960;
    if (_949)
    {
        bool _958;
        if (true)
        {
            float2 param_4 = mB0;
            _958 = no_motion(param_4);
        }
        else
        {
            _958 = true;
        }
        _960 = !_958;
    }
    else
    {
        _960 = _949;
    }
    if (_960)
    {
        float2 d = fast::normalize(mB0) * 12.0;
        float2 qBt = c - (mB0 * (1.0 - t));
        float2 param_5 = qBt;
        float2 param_6 = size;
        bool offB = !on_screen(param_5, param_6);
        float2 q = c;
        for (int i = 0; i < 48; i++)
        {
            q += d;
            float2 param_7 = q;
            float2 param_8 = size;
            if (!on_screen(param_7, param_8))
            {
                break;
            }
            int2 rq = clamp(int2(q / float2(s)), int2(0), ng.render_size - int2(1));
            uint cell = uint((rq.y * ng.render_size.x) + rq.x);
            uint param_9 = field.f[(cell * 2u) + 1u];
            if (cell_state(param_9) != 2u)
            {
                continue;
            }
            float2 me = float2(as_type<half2>(field.f[cell * 2u])) * s;
            float2 qf = c + (me * t);
            float2 qBe = c - (me * (1.0 - t));
            bool _1073;
            if (!offB)
            {
                float2 param_10 = qBe;
                float2 param_11 = size;
                _1073 = !on_screen(param_10, param_11);
            }
            else
            {
                _1073 = offB;
            }
            bool _1081;
            if (_1073)
            {
                float2 param_12 = qf;
                float2 param_13 = size;
                _1081 = on_screen(param_12, param_13);
            }
            else
            {
                _1081 = _1073;
            }
            bool _1088;
            if (_1081)
            {
                _1088 = dot(me, me) < 2560000.0;
            }
            else
            {
                _1088 = _1081;
            }
            if (_1088)
            {
                pt.m = me / float2(s);
                uint param_14 = field.f[(cell * 2u) + 1u];
                pt.depth = cell_depth(param_14);
                pt.band = short(true);
                pt.own = short(true);
                if (dot(me, me) > 64.0)
                {
                    float2 u = fast::normalize(me);
                    float2 be = fast::clamp(q - (me * (1.0 - t)), float2(0.5), size - float2(0.5));
                    float2 bi = fast::clamp(be + (u * 48.0), float2(0.5), size - float2(0.5));
                    float2 sa = fast::clamp(q + (me * t), float2(0.5), size - float2(0.5));
                    float2 ai = fast::clamp(sa + (u * 48.0), float2(0.5), size - float2(0.5));
                    float lb = dot(bi - be, u);
                    float la = dot(ai - sa, u);
                    bool _1223;
                    if (true)
                    {
                        uint param_15 = ng.cur;
                        float2 param_16 = be;
                        float param_17 = s;
                        float2 param_18 = own_at(param_15, param_16, param_17, ng, snap);
                        bool _1180 = no_motion(param_18);
                        bool _1194;
                        if (!_1180)
                        {
                            uint param_19 = ng.cur;
                            float2 param_20 = bi;
                            float param_21 = s;
                            float2 param_22 = own_at(param_19, param_20, param_21, ng, snap);
                            _1194 = no_motion(param_22);
                        }
                        else
                        {
                            _1194 = _1180;
                        }
                        bool _1208;
                        if (!_1194)
                        {
                            uint param_23 = ng.prev;
                            float2 param_24 = sa;
                            float param_25 = s;
                            float2 param_26 = own_at(param_23, param_24, param_25, ng, snap);
                            _1208 = no_motion(param_26);
                        }
                        else
                        {
                            _1208 = _1194;
                        }
                        bool _1222;
                        if (!_1208)
                        {
                            uint param_27 = ng.prev;
                            float2 param_28 = ai;
                            float param_29 = s;
                            float2 param_30 = own_at(param_27, param_28, param_29, ng, snap);
                            _1222 = no_motion(param_30);
                        }
                        else
                        {
                            _1222 = _1208;
                        }
                        _1223 = _1222;
                    }
                    else
                    {
                        _1223 = true;
                    }
                    bool sky = _1223;
                    if (((lb > 24.0) && (la > 24.0)) && (!sky))
                    {
                        uint param_31 = ng.cur;
                        float2 param_32 = be;
                        float param_33 = s;
                        uint param_34 = ng.cur;
                        float2 param_35 = bi;
                        float param_36 = s;
                        float2 k = (own_at(param_31, param_32, param_33, ng, snap) - own_at(param_34, param_35, param_36, ng, snap)) / float2(lb);
                        float den = 1.0 - ((1.0 - t) * dot(k, u));
                        if (den > 0.3499999940395355224609375)
                        {
                            float lm = length(me);
                            float sx = fast::clamp(dot(q - c, u) / den, 0.0, 1.5 * lm);
                            float2 mx = me + (k * sx);
                            if (dot(mx, mx) > ((6.25 * lm) * lm))
                            {
                                mx = me;
                            }
                            float2 qx = c + (mx * t);
                            float2 param_37 = qx;
                            float2 param_38 = size;
                            if (on_screen(param_37, param_38))
                            {
                                uint param_39 = ng.prev;
                                float2 param_40 = sa;
                                float param_41 = s;
                                float2 a0 = own_at(param_39, param_40, param_41, ng, snap);
                                uint param_42 = ng.prev;
                                float2 param_43 = ai;
                                float param_44 = s;
                                pt.mA = a0 + (((a0 - own_at(param_42, param_43, param_44, ng, snap)) / float2(la)) * fast::clamp(dot(sa - qx, u), 0.0, 1.5 * lm));
                                pt.m = mx / float2(s);
                                uint param_45 = ng.prev;
                                int2 param_46 = int2(qx / float2(s));
                                pt.depth = depth_of(param_45, param_46, ng, snap);
                                pt.carried = short(true);
                                pt.seamB = be;
                                pt.seamA = sa;
                                pt.seamM = me;
                                pt.seamA0 = a0;
                            }
                        }
                    }
                }
            }
            break;
        }
    }
    bool _1386;
    if (bool(pt.hole))
    {
        _1386 = !bool(pt.band);
    }
    else
    {
        _1386 = bool(pt.hole);
    }
    if (_1386)
    {
        float2 mm = mA0;
        bool inside = true;
        for (int i_1 = 0; (i_1 < 3) && inside; i_1++)
        {
            float2 q_1 = c + (mm * t);
            float2 param_47 = q_1;
            float2 param_48 = size;
            inside = on_screen(param_47, param_48);
            if (inside)
            {
                uint param_49 = ng.prev;
                float2 param_50 = q_1;
                float param_51 = s;
                mm = own_at(param_49, param_50, param_51, ng, snap);
            }
        }
        float2 qf_1 = c + (mm * t);
        bool _1440;
        if (inside)
        {
            float2 param_52 = qf_1;
            float2 param_53 = size;
            _1440 = on_screen(param_52, param_53);
        }
        else
        {
            _1440 = inside;
        }
        bool _1447;
        if (_1440)
        {
            _1447 = dot(mm, mm) < 2560000.0;
        }
        else
        {
            _1447 = _1440;
        }
        if (_1447)
        {
            pt.m = mm / float2(s);
            uint param_54 = ng.prev;
            int2 param_55 = int2(qf_1 / float2(s));
            pt.depth = depth_of(param_54, param_55, ng, snap);
            pt.own = short(true);
        }
    }
    float m2 = (dot(pt.m, pt.m) * s) * s;
    bool _1478 = m2 > 64.0;
    bool _1488;
    if (_1478)
    {
        _1488 = dot(mA0, mA0) < (0.0199999995529651641845703125 * m2);
    }
    else
    {
        _1488 = _1478;
    }
    bool _1497;
    if (_1488)
    {
        _1497 = dot(mB0, mB0) < (0.0199999995529651641845703125 * m2);
    }
    else
    {
        _1497 = _1488;
    }
    if (_1497)
    {
        uint param_56 = ng.prev;
        int2 param_57 = r;
        float dA0 = depth_of(param_56, param_57, ng, snap);
        uint param_58 = ng.cur;
        int2 param_59 = r;
        float dB0 = depth_of(param_58, param_59, ng, snap);
        float param_60 = dA0;
        float zA0 = metres(param_60);
        float param_61 = dB0;
        float zB0 = metres(param_61);
        float4 param_62 = pa;
        float4 param_63 = pb;
        float3 param_64 = ad3(param_62, param_63);
        bool _1529 = mx3(param_64) < 10.0;
        bool _1544;
        if (_1529)
        {
            _1544 = abs(zA0 - zB0) < ((0.07999999821186065673828125 * fast::min(zA0, zB0)) + 0.100000001490116119384765625);
        }
        else
        {
            _1544 = _1529;
        }
        if (_1544)
        {
            pt.m = mix(mA0, mB0, float2(t)) / float2(s);
            pt.depth = fast::max(dA0, dB0);
            pt.hole = short(false);
            pt.band = short(false);
            pt.carried = short(false);
            pt.own = short(true);
        }
    }
    bool _1569;
    if (false)
    {
        _1569 = !bool(pt.hole);
    }
    else
    {
        _1569 = false;
    }
    bool _1575;
    if (_1569)
    {
        _1575 = !bool(pt.own);
    }
    else
    {
        _1575 = _1569;
    }
    if (_1575)
    {
        float2 m = pt.m * s;
        float param_65 = pt.depth;
        float far = (metres(param_65) * 1.2999999523162841796875) + 1.0;
        float2 qA = c + (m * t);
        float2 qB = c - (m * (1.0 - t));
        float2 param_66 = qA;
        float2 param_67 = size;
        bool _1608 = on_screen(param_66, param_67);
        bool _1616;
        if (_1608)
        {
            float2 param_68 = qB;
            float2 param_69 = size;
            _1616 = on_screen(param_68, param_69);
        }
        else
        {
            _1616 = _1608;
        }
        bool _1623;
        if (_1616)
        {
            _1623 = dot(mB0, mB0) < 2560000.0;
        }
        else
        {
            _1623 = _1616;
        }
        bool _1640;
        if (_1623)
        {
            uint param_70 = ng.prev;
            int2 param_71 = int2(qA / float2(s));
            float param_72 = depth_of(param_70, param_71, ng, snap);
            _1640 = metres(param_72) >= far;
        }
        else
        {
            _1640 = _1623;
        }
        if (_1640)
        {
            uint param_73 = ng.cur;
            int2 param_74 = int2(qB / float2(s));
            float param_75 = depth_of(param_73, param_74, ng, snap);
            bool _1657 = metres(param_75) >= far;
            bool _1687;
            if (!_1657)
            {
                bool _1665 = dot(m, m) > 16.0;
                bool _1686;
                if (_1665)
                {
                    uint param_76 = ng.cur;
                    float2 param_77 = qB;
                    float param_78 = s;
                    _1686 = length(own_at(param_76, param_77, param_78, ng, snap) - m) > ((0.25 * length(m)) + 6.0);
                }
                else
                {
                    _1686 = _1665;
                }
                _1687 = _1686;
            }
            else
            {
                _1687 = _1657;
            }
            bool otherB = _1687;
            uint param_79 = ng.cur;
            int2 param_80 = r;
            float dB0_1 = depth_of(param_79, param_80, ng, snap);
            bool _1703;
            if (otherB)
            {
                float param_81 = dB0_1;
                _1703 = metres(param_81) >= far;
            }
            else
            {
                _1703 = otherB;
            }
            if (_1703)
            {
                pt.m = mB0 / float2(s);
                pt.depth = dB0_1;
                pt.ring = short(true);
            }
        }
    }
}

static inline __attribute__((always_inline))
float2 sharp(thread const float2& q)
{
    float2 f = fract(q - float2(0.5));
    for (int k = 0; k < 4; k++)
    {
        f = (f * f) * (float2(3.0) - (f * 2.0));
    }
    return (floor(q - float2(0.5)) + float2(0.5)) + f;
}

static inline __attribute__((always_inline))
bool hud_fresh(thread const uint& frame, thread const uint& word)
{
    return ((frame - (word >> 5u)) & 134217727u) <= 1u;
}

static inline __attribute__((always_inline))
bool hud_large(thread const uint& frame, thread const uint& word)
{
    uint param = frame;
    uint param_1 = word;
    bool _2081 = hud_fresh(param, param_1);
    bool _2087;
    if (_2081)
    {
        _2087 = (word & 4u) != 0u;
    }
    else
    {
        _2087 = _2081;
    }
    return _2087;
}

static inline __attribute__((always_inline))
bool ui_map_large(const device NgUiState& uist)
{
    uint param = 0u;
    uint param_1 = uist.w[0];
    return hud_large(param, param_1);
}

static inline __attribute__((always_inline))
uint hud_answer(thread const uint& flags, thread const uint& frame, thread const uint& word)
{
    if ((flags & 32u) != 0u)
    {
        return 3u;
    }
    uint _1921;
    if (((frame - (word >> 5u)) & 134217727u) <= 1u)
    {
        _1921 = word & 3u;
    }
    else
    {
        _1921 = 0u;
    }
    return _1921;
}

static inline __attribute__((always_inline))
uint ui_hud(const device NgUiState& uist)
{
    uint param = 0u;
    uint param_1 = 0u;
    uint param_2 = uist.w[0];
    return hud_answer(param, param_1, param_2);
}

static inline __attribute__((always_inline))
uint hud_map_rules(thread const uint& flags, thread const uint& answer)
{
    bool _1988 = (flags & 16u) != 0u;
    bool _1994;
    if (_1988)
    {
        _1994 = (flags & 2u) == 0u;
    }
    else
    {
        _1994 = _1988;
    }
    bool rules = _1994;
    bool _2002;
    if (rules)
    {
        _2002 = (answer & 1u) != 0u;
    }
    else
    {
        _2002 = rules;
    }
    bool up = _2002;
    bool _2013;
    if (rules)
    {
        _2013 = ((flags & 128u) != 0u) || up;
    }
    else
    {
        _2013 = rules;
    }
    bool on = _2013;
    return uint(up) | (on ? 2u : 0u);
}

static inline __attribute__((always_inline))
float hud_map_side(thread const uint& side, thread const bool& large)
{
    if (large)
    {
        float _1943;
        if (side == 0u)
        {
            _1943 = 94.0;
        }
        else
        {
            float _1950;
            if (side == 1u)
            {
                _1950 = 1669.0;
            }
            else
            {
                _1950 = (side == 2u) ? 868.0 : 2075.0;
            }
            _1943 = _1950;
        }
        return _1943;
    }
    float _1965;
    if (side == 0u)
    {
        _1965 = 94.0;
    }
    else
    {
        float _1971;
        if (side == 1u)
        {
            _1971 = 1797.0;
        }
        else
        {
            _1971 = (side == 2u) ? 638.0 : 2075.0;
        }
        _1965 = _1971;
    }
    return _1965;
}

static inline __attribute__((always_inline))
bool on_minimap(thread float2& q, thread const float& grow, thread const float& k, thread const bool& large)
{
    q /= float2(k);
    uint param = 0u;
    bool param_1 = large;
    uint param_2 = 1u;
    bool param_3 = large;
    float2 lo = float2(hud_map_side(param, param_1), hud_map_side(param_2, param_3));
    uint param_4 = 2u;
    bool param_5 = large;
    uint param_6 = 3u;
    bool param_7 = large;
    float2 hi = float2(hud_map_side(param_4, param_5), hud_map_side(param_6, param_7));
    return distance(q, fast::clamp(q, lo, hi)) <= (30.5 + grow);
}

static inline __attribute__((always_inline))
bool hud_compass_px(thread const uint& flags, thread const uint& answer, thread const float& k)
{
    bool _2024 = (flags & 16u) != 0u;
    bool _2030;
    if (_2024)
    {
        _2030 = (flags & 2u) == 0u;
    }
    else
    {
        _2030 = _2024;
    }
    bool _2037;
    if (_2030)
    {
        _2037 = (flags & 256u) == 0u;
    }
    else
    {
        _2037 = _2030;
    }
    bool rules = _2037;
    bool _2041 = rules && (k == 1.0);
    bool _2047;
    if (_2041)
    {
        _2047 = (answer & 2u) != 0u;
    }
    else
    {
        _2047 = _2041;
    }
    return _2047;
}

static inline __attribute__((always_inline))
bool in_compass(thread const float2& q, thread const float& k)
{
    float2 i = floor(q);
    bool _638 = i.x >= (1320.0 * k);
    bool _647;
    if (_638)
    {
        _647 = i.x < (2520.0 * k);
    }
    else
    {
        _647 = _638;
    }
    bool _656;
    if (_647)
    {
        _656 = i.y >= (30.0 * k);
    }
    else
    {
        _656 = _647;
    }
    bool _664;
    if (_656)
    {
        _664 = i.y < (170.0 * k);
    }
    else
    {
        _664 = _656;
    }
    return _664;
}

static inline __attribute__((always_inline))
bool ui_opaque_at(texture2d<float> s, sampler sSmplr, thread const float2& q, constant NgMotion& ng)
{
    int2 i = int2(floor(q - float2(0.5)));
    int2 param = i;
    bool _715 = px(s, sSmplr, param, ng).w >= 200.0;
    bool _725;
    if (!_715)
    {
        int2 param_1 = i + int2(1, 0);
        _725 = px(s, sSmplr, param_1, ng).w >= 200.0;
    }
    else
    {
        _725 = _715;
    }
    bool _735;
    if (!_725)
    {
        int2 param_2 = i + int2(0, 1);
        _735 = px(s, sSmplr, param_2, ng).w >= 200.0;
    }
    else
    {
        _735 = _725;
    }
    bool _745;
    if (!_735)
    {
        int2 param_3 = i + int2(1);
        _745 = px(s, sSmplr, param_3, ng).w >= 200.0;
    }
    else
    {
        _745 = _735;
    }
    return _745;
}

static inline __attribute__((always_inline))
bool like_near(texture2d<float> s, sampler sSmplr, thread const float4& v, thread const int2& q, thread const float& thr, constant NgMotion& ng)
{
    bool found = false;
    int _794;
    int _801;
    int _811;
    int _818;
    for (int k = 0; (k < 13) && (!found); k++)
    {
        int2 d = int2(0);
        if (k >= 9)
        {
            d = int2((((k - 9) & 1) == 0) ? 5 : (-5), (k < 11) ? 5 : (-5));
        }
        else
        {
            if (k >= 1)
            {
                int r = (k < 5) ? 3 : 6;
                int j = (k - 1) & 3;
                if (j == 0)
                {
                    _794 = r;
                }
                else
                {
                    if (j == 1)
                    {
                        _801 = -r;
                    }
                    else
                    {
                        _801 = 0;
                    }
                    _794 = _801;
                }
                if (j == 2)
                {
                    _811 = r;
                }
                else
                {
                    if (j == 3)
                    {
                        _818 = -r;
                    }
                    else
                    {
                        _818 = 0;
                    }
                    _811 = _818;
                }
                d = int2(_794, _811);
            }
        }
        int2 param = q + d;
        float4 w = px(s, sSmplr, param, ng);
        float4 param_1 = w;
        float4 param_2 = v;
        float3 param_3 = ad3(param_1, param_2);
        bool _841 = mx3(param_3) <= thr;
        bool _852;
        if (_841)
        {
            _852 = abs(w.w - v.w) <= 10.0;
        }
        else
        {
            _852 = _841;
        }
        found = _852;
    }
    return found;
}

static inline __attribute__((always_inline))
bool on_compass_line(thread const float2& q, thread const float& k)
{
    float2 i = floor(q);
    bool _674 = i.y >= (64.0 * k);
    bool _683;
    if (_674)
    {
        _683 = i.y < (78.0 * k);
    }
    else
    {
        _683 = _674;
    }
    bool _692;
    if (_683)
    {
        _692 = i.x >= (1340.0 * k);
    }
    else
    {
        _692 = _683;
    }
    bool _701;
    if (_692)
    {
        _701 = i.x < (2500.0 * k);
    }
    else
    {
        _701 = _692;
    }
    return _701;
}

static inline __attribute__((always_inline))
bool off_level(thread const float& a)
{
    bool _415 = a > 2.0;
    bool _422;
    if (_415)
    {
        _422 = abs(a - 85.0) > 2.0;
    }
    else
    {
        _422 = _415;
    }
    bool _429;
    if (_422)
    {
        _429 = abs(a - 170.0) > 2.0;
    }
    else
    {
        _429 = _422;
    }
    return _429;
}

static inline __attribute__((always_inline))
bool tch(thread const float& a)
{
    bool _394 = a > 0.5;
    bool _402;
    if (_394)
    {
        _402 = abs(a - 85.0) > 0.5;
    }
    else
    {
        _402 = _394;
    }
    bool _410;
    if (_402)
    {
        _410 = abs(a - 170.0) > 0.5;
    }
    else
    {
        _410 = _402;
    }
    return _410;
}

static inline __attribute__((always_inline))
bool touched_at(texture2d<float> s, sampler sSmplr, thread const float2& q, constant NgMotion& ng)
{
    int2 i = int2(floor(q - float2(0.5)));
    bool t = false;
    for (int k = 0; k < 4; k++)
    {
        bool _465;
        if (!t)
        {
            int2 param = i + int2(k & 1, k >> 1);
            float param_1 = px(s, sSmplr, param, ng).w;
            _465 = tch(param_1);
        }
        else
        {
            _465 = t;
        }
        t = _465;
    }
    return t;
}

static inline __attribute__((always_inline))
bool ui_px(texture2d<float> own, sampler ownSmplr, texture2d<float> other, sampler otherSmplr, thread const int2& q, constant NgMotion& ng)
{
    int2 param = q;
    float4 a = px(own, ownSmplr, param, ng);
    if (a.w < 215.0)
    {
        return false;
    }
    int2 param_1 = q;
    float4 b = px(other, otherSmplr, param_1, ng);
    bool _488 = b.w >= 215.0;
    bool _500;
    if (_488)
    {
        float4 param_2 = a;
        float4 param_3 = b;
        float3 param_4 = ad3(param_2, param_3);
        _500 = mx3(param_4) < 64.0;
    }
    else
    {
        _500 = _488;
    }
    return _500;
}

static inline __attribute__((always_inline))
bool ui_at(texture2d<float> own, sampler ownSmplr, texture2d<float> other, sampler otherSmplr, thread const float2& q, constant NgMotion& ng)
{
    int2 i = int2(floor(q - float2(0.5)));
    int2 param = i;
    bool _511 = ui_px(own, ownSmplr, other, otherSmplr, param, ng);
    bool _520;
    if (!_511)
    {
        int2 param_1 = i + int2(1, 0);
        _520 = ui_px(own, ownSmplr, other, otherSmplr, param_1, ng);
    }
    else
    {
        _520 = _511;
    }
    bool _529;
    if (!_520)
    {
        int2 param_2 = i + int2(0, 1);
        _529 = ui_px(own, ownSmplr, other, otherSmplr, param_2, ng);
    }
    else
    {
        _529 = _520;
    }
    bool _538;
    if (!_529)
    {
        int2 param_3 = i + int2(1);
        _538 = ui_px(own, ownSmplr, other, otherSmplr, param_3, ng);
    }
    else
    {
        _538 = _529;
    }
    return _538;
}

static inline __attribute__((always_inline))
float2 ui_scale(constant NgMotion& ng)
{
    return float2(3840.0, 2160.0) / float2(ng.display_size);
}

static inline __attribute__((always_inline))
bool uim(thread const uint& base, thread int2& q, const device NgUiBuf& uibuf)
{
    q = clamp(q, int2(0), int2(3839, 2159));
    return ((uibuf.w[(base + (uint(q.y) * 120u)) + uint(q.x >> 5)] >> uint(q.x & 31)) & 1u) != 0u;
}

static inline __attribute__((always_inline))
bool uim_at(thread const uint& base, thread const float2& q, const device NgUiBuf& uibuf)
{
    int2 i = int2(floor(q - float2(0.5)));
    uint param = base;
    int2 param_1 = i;
    bool _3235 = uim(param, param_1, uibuf);
    uint param_2 = base;
    int2 param_3 = i + int2(1, 0);
    bool _3241 = uim(param_2, param_3, uibuf);
    uint param_4 = base;
    int2 param_5 = i + int2(0, 1);
    bool _3247 = uim(param_4, param_5, uibuf);
    uint param_6 = base;
    int2 param_7 = i + int2(1);
    bool _3253 = uim(param_6, param_7, uibuf);
    return any(bool4(_3235, _3241, _3247, _3253));
}

static inline __attribute__((always_inline))
bool drive_hold(thread const bool& always, thread const uint& frame, thread const uint& word)
{
    bool _2100;
    if (!always)
    {
        _2100 = (word >> uint(8)) != (frame & 16777215u);
    }
    else
    {
        _2100 = always;
    }
    bool _2108;
    if (!_2100)
    {
        _2108 = (word & 63u) != 0u;
    }
    else
    {
        _2108 = _2100;
    }
    return _2108;
}

static inline __attribute__((always_inline))
bool darker(thread const float4& a, thread const float4& b)
{
    float la = dot(a.xyz, float3(0.2989999949932098388671875, 0.58700001239776611328125, 0.114000000059604644775390625));
    float lb = dot(b.xyz, float3(0.2989999949932098388671875, 0.58700001239776611328125, 0.114000000059604644775390625));
    return fast::min(la, lb) <= (0.800000011920928955078125 * fast::max(la, lb));
}

static inline __attribute__((always_inline))
float4 mean4(texture2d<float> s, sampler sSmplr, thread const float2& q, thread const float2& size)
{
    float4 sum = float4(0.0);
    for (int k = 0; k < 4; k++)
    {
        sum += s.sample(sSmplr, ((q + float2(((k & 1) != 0) ? 8.0 : (-8.0), ((k & 2) != 0) ? 8.0 : (-8.0))) / size), level(0.0));
    }
    return sum;
}

static inline __attribute__((always_inline))
float2 dim_gap(thread const float4& a, thread const float4& b)
{
    float la = 63.75 * dot(a.xyz, float3(0.2989999949932098388671875, 0.58700001239776611328125, 0.114000000059604644775390625));
    float lb = 63.75 * dot(b.xyz, float3(0.2989999949932098388671875, 0.58700001239776611328125, 0.114000000059604644775390625));
    return float2((lb - la) / fast::max(lb, 16.0), lb);
}

static inline __attribute__((always_inline))
bool dim_still(thread const float4& a, thread const float4& b)
{
    float4 param = a;
    float4 param_1 = b;
    float4 param_2 = b;
    float4 param_3 = a;
    return fast::max(dim_gap(param, param_1).x, dim_gap(param_2, param_3).x) <= 0.125;
}

static inline __attribute__((always_inline))
bool dim_darker(thread const float4& a, thread const float4& b, thread const float& share)
{
    float4 param = a;
    float4 param_1 = b;
    float2 g = dim_gap(param, param_1);
    bool _2233 = g.x > share;
    bool _2239;
    if (_2233)
    {
        _2239 = g.y < 64.0;
    }
    else
    {
        _2239 = _2233;
    }
    return _2239;
}

static inline __attribute__((always_inline))
bool car_at(thread const float2& q, thread const float2& m, thread const int2& r, thread const float& s, thread const float& car_depth, constant NgMotion& ng, const device NgSnap& snap)
{
    int2 x = int2(q / float2(s));
    uint param = ng.cur;
    int2 param_1 = x;
    float2 mq = motion_of(param, param_1, ng, snap) * s;
    uint param_2 = ng.cur;
    int2 param_3 = x;
    float d = depth_of(param_2, param_3, ng, snap);
    bool _2288 = (16.0 * dot(mq, mq)) < dot(m, m);
    bool _2295;
    if (_2288)
    {
        _2295 = d >= (0.5 * car_depth);
    }
    else
    {
        _2295 = _2288;
    }
    bool _2307;
    if (_2295)
    {
        uint param_4 = ng.cur;
        int2 param_5 = r;
        _2307 = (1.5 * d) >= depth_of(param_4, param_5, ng, snap);
    }
    else
    {
        _2307 = _2295;
    }
    return _2307;
}

static inline __attribute__((always_inline))
bool under_car(thread const float2& q, thread const float2& m, thread const int2& r, thread const float& s, thread const float2& size, thread const float& car_depth, constant NgMotion& ng, const device NgSnap& snap)
{
    float2 param = q;
    float2 param_1 = m;
    int2 param_2 = r;
    float param_3 = s;
    float param_4 = car_depth;
    bool _2320 = car_at(param, param_1, param_2, param_3, param_4, ng, snap);
    bool _2344;
    if (!_2320)
    {
        float2 param_5 = q + (fast::normalize(m) * ((200.0 * size.y) / 2160.0));
        float2 param_6 = m;
        int2 param_7 = r;
        float param_8 = s;
        float param_9 = car_depth;
        _2344 = car_at(param_5, param_6, param_7, param_8, param_9, ng, snap);
    }
    else
    {
        _2344 = _2320;
    }
    return _2344;
}

static inline __attribute__((always_inline))
bool held(thread const int2& p, thread const int2& r, thread const float2& qA, thread const float2& qB, thread const float4& cA, thread const float4& cB, thread const float4& pa, thread const float4& pb, thread const bool& visA, thread const bool& visB, thread const float2& m, thread const float& s, thread const float2& size, thread const bool& travel, thread const float& car_depth, constant NgMotion& ng, texture2d<float> older, sampler olderSmplr, texture2d<float> newer, sampler newerSmplr, const device NgSnap& snap)
{
    float2 c = float2(p) + float2(0.5);
    bool hold = false;
    float4 bA = float4(0.0);
    float4 bB = float4(0.0);
    bool means = false;
    float4 sqA = float4(0.0);
    float4 sqB = float4(0.0);
    bool sampled = false;
    bool may = true;
    bool asked = false;
    uint param = ng.cur;
    int2 param_1 = r;
    float2 m5 = motion_of(param, param_1, ng, snap) * s;
    float2 hA = c + (m5 * 0.5);
    float2 hB = c - (m5 * 0.5);
    bool _2402;
    if (!false)
    {
        bool _2390 = all(fast::min(hA, hB) >= float2(9.0));
        bool _2401;
        if (_2390)
        {
            _2401 = all(fast::max(hA, hB) <= (size - float2(9.0)));
        }
        else
        {
            _2401 = _2390;
        }
        _2402 = _2401;
    }
    else
    {
        _2402 = false;
    }
    bool inside = _2402;
    bool _2416;
    if (travel)
    {
        uint param_2 = ng.cur;
        int2 param_3 = r;
        _2416 = depth_of(param_2, param_3, ng, snap) >= (0.5 * car_depth);
    }
    else
    {
        _2416 = travel;
    }
    bool _2423;
    if (_2416)
    {
        _2423 = dot(m5, m5) > 4.0;
    }
    else
    {
        _2423 = _2416;
    }
    bool _2431;
    if (_2423)
    {
        _2431 = dot(m5, m5) < 1000000.0;
    }
    else
    {
        _2431 = _2423;
    }
    bool half5 = _2431 && inside;
    bool _2436 = false && travel;
    bool _2448;
    if (_2436)
    {
        uint param_4 = ng.cur;
        int2 param_5 = r;
        _2448 = depth_of(param_4, param_5, ng, snap) >= (0.5 * car_depth);
    }
    else
    {
        _2448 = _2436;
    }
    bool contact = _2448;
    bool _2452 = dot(m, m) > 4.0;
    bool _2469;
    if (_2452)
    {
        bool _2457 = visA && visB;
        bool _2468;
        if (!_2457)
        {
            bool _2467;
            if (travel)
            {
                _2467 = visA || visB;
            }
            else
            {
                _2467 = travel;
            }
            _2468 = _2467;
        }
        else
        {
            _2468 = _2457;
        }
        _2469 = _2468;
    }
    else
    {
        _2469 = _2452;
    }
    if (_2469)
    {
        float4 lone = select(cB, cA, bool4(visA));
        float _2483;
        if (visA && visB)
        {
            float4 param_6 = cA;
            float4 param_7 = cB;
            float3 param_8 = ad3(param_6, param_7);
            _2483 = mx3(param_8);
        }
        else
        {
            float4 param_9 = lone;
            float4 param_10 = pa;
            float3 param_11 = ad3(param_9, param_10);
            float4 param_12 = lone;
            float4 param_13 = pb;
            float3 param_14 = ad3(param_12, param_13);
            _2483 = fast::min(mx3(param_11), mx3(param_14));
        }
        float err = _2483;
        float4 param_15 = pa;
        float4 param_16 = pb;
        float3 param_17 = ad3(param_15, param_16);
        float still = mx3(param_17);
        float relax = fast::min(30.0, fast::max(0.0, (0.5 * length(m)) - 6.0));
        float base = fast::min(71.0, fast::max(25.0, 0.75 * still));
        float _2537;
        if (visA && visB)
        {
            _2537 = fast::min(71.0, fast::max(25.0, 0.75 * still) + relax);
        }
        else
        {
            _2537 = base;
        }
        float tol = _2537;
        bool _2551 = still < 24.0;
        bool _2569;
        if (!_2551)
        {
            bool _2561;
            if (true)
            {
                _2561 = !(visA && visB);
            }
            else
            {
                _2561 = true;
            }
            bool _2568;
            if (_2561)
            {
                _2568 = err > (2.0 * still);
            }
            else
            {
                _2568 = _2561;
            }
            _2569 = _2568;
        }
        else
        {
            _2569 = _2551;
        }
        bool put = _2569;
        hold = ((err > tol) && (err > still)) && put;
        if (hold && true)
        {
            bool _2586;
            if (visA && visB)
            {
                float4 param_18 = cA;
                float4 param_19 = cB;
                _2586 = darker(param_18, param_19);
            }
            else
            {
                float4 param_20 = lone;
                float4 param_21 = pa;
                bool _2599 = darker(param_20, param_21);
                bool _2607;
                if (_2599)
                {
                    float4 param_22 = lone;
                    float4 param_23 = pb;
                    _2607 = darker(param_22, param_23);
                }
                else
                {
                    _2607 = _2599;
                }
                _2586 = _2607;
            }
            hold = _2586;
        }
        if ((((((!hold) && travel) && visA) && visB) && true) && (!contact))
        {
            float2 param_24 = qA;
            float2 param_25 = size;
            sqA = mean4(older, olderSmplr, param_24, param_25);
            float2 param_26 = qB;
            float2 param_27 = size;
            sqB = mean4(newer, newerSmplr, param_26, param_27);
            sampled = true;
            float4 param_28 = sqA;
            float4 param_29 = sqB;
            float3 param_30 = ad3(param_28, param_29);
            bool _2641 = (63.75 * mx3(param_30)) > 16.0;
            bool _2649;
            if (_2641)
            {
                float4 param_31 = sqA;
                float4 param_32 = sqB;
                _2649 = darker(param_31, param_32);
            }
            else
            {
                _2649 = _2641;
            }
            may = _2649;
        }
        asked = ((!hold) && travel) && may;
    }
    bool _2657 = !hold;
    bool _2663;
    if (_2657)
    {
        _2663 = asked || half5;
    }
    else
    {
        _2663 = _2657;
    }
    if (_2663)
    {
        float2 param_33 = c;
        float2 param_34 = size;
        bA = mean4(older, olderSmplr, param_33, param_34);
        float2 param_35 = c;
        float2 param_36 = size;
        bB = mean4(newer, newerSmplr, param_35, param_36);
        means = true;
    }
    if (asked)
    {
        float4 param_37 = bA;
        float4 param_38 = bB;
        float3 param_39 = ad3(param_37, param_38);
        float sb = 63.75 * mx3(param_39);
        bool _2695;
        if (true)
        {
            _2695 = !(visA && visB);
        }
        else
        {
            _2695 = true;
        }
        bool loneMeans = _2695;
        if ((sb < 24.0) || loneMeans)
        {
            float4 _2704;
            if (sampled)
            {
                _2704 = sqA;
            }
            else
            {
                float4 _2710;
                if (visA)
                {
                    float2 param_40 = qA;
                    float2 param_41 = size;
                    _2710 = mean4(older, olderSmplr, param_40, param_41);
                }
                else
                {
                    _2710 = float4(0.0);
                }
                _2704 = _2710;
            }
            float4 bqA = _2704;
            float4 _2723;
            if (sampled)
            {
                _2723 = sqB;
            }
            else
            {
                float4 _2729;
                if (visB)
                {
                    float2 param_42 = qB;
                    float2 param_43 = size;
                    _2729 = mean4(newer, newerSmplr, param_42, param_43);
                }
                else
                {
                    _2729 = float4(0.0);
                }
                _2723 = _2729;
            }
            float4 bqB = _2723;
            float4 bL = select(bqB, bqA, bool4(visA));
            float _2750;
            if (visA && visB)
            {
                float4 param_44 = bqA;
                float4 param_45 = bqB;
                float3 param_46 = ad3(param_44, param_45);
                _2750 = mx3(param_46);
            }
            else
            {
                float4 param_47 = bL;
                float4 param_48 = bA;
                float3 param_49 = ad3(param_47, param_48);
                float4 param_50 = bL;
                float4 param_51 = bB;
                float3 param_52 = ad3(param_50, param_51);
                _2750 = fast::min(mx3(param_49), mx3(param_52));
            }
            float eb = _2750;
            bool _2783 = (63.75 * eb) > fast::min(71.0, fast::max(16.0, 0.75 * sb));
            bool _2797;
            if (_2783)
            {
                bool _2787 = sb < 24.0;
                bool _2796;
                if (!_2787)
                {
                    _2796 = (63.75 * eb) > (2.0 * sb);
                }
                else
                {
                    _2796 = _2787;
                }
                _2797 = _2796;
            }
            else
            {
                _2797 = _2783;
            }
            hold = _2797;
            if (hold && true)
            {
                bool _2805;
                if (visA && visB)
                {
                    float4 param_53 = bqA;
                    float4 param_54 = bqB;
                    _2805 = darker(param_53, param_54);
                }
                else
                {
                    float4 param_55 = bL;
                    float4 param_56 = bA;
                    bool _2818 = darker(param_55, param_56);
                    bool _2826;
                    if (_2818)
                    {
                        float4 param_57 = bL;
                        float4 param_58 = bB;
                        _2826 = darker(param_57, param_58);
                    }
                    else
                    {
                        _2826 = _2818;
                    }
                    _2805 = _2826;
                }
                hold = _2805;
            }
            bool _2834 = ((!hold) && contact) && (sb < 24.0);
            bool _2842;
            if (_2834)
            {
                float4 param_59 = bA;
                float4 param_60 = bB;
                _2842 = dim_still(param_59, param_60);
            }
            else
            {
                _2842 = _2834;
            }
            if (_2842)
            {
                bool _2848;
                if (visA && visB)
                {
                    float4 param_61 = bqA;
                    float4 param_62 = bqB;
                    float param_63 = 0.25;
                    _2848 = dim_darker(param_61, param_62, param_63);
                }
                else
                {
                    bool _2859;
                    if (visA)
                    {
                        float4 param_64 = bL;
                        float4 param_65 = bA;
                        float param_66 = 0.25;
                        bool _2867 = dim_darker(param_64, param_65, param_66);
                        bool _2876;
                        if (_2867)
                        {
                            float4 param_67 = bL;
                            float4 param_68 = bB;
                            float param_69 = 0.25;
                            _2876 = dim_darker(param_67, param_68, param_69);
                        }
                        else
                        {
                            _2876 = _2867;
                        }
                        _2859 = _2876;
                    }
                    else
                    {
                        float4 param_70 = bA;
                        float4 param_71 = bL;
                        float param_72 = 0.25;
                        bool _2883 = dim_darker(param_70, param_71, param_72);
                        bool _2892;
                        if (_2883)
                        {
                            float4 param_73 = bB;
                            float4 param_74 = bL;
                            float param_75 = 0.25;
                            _2892 = dim_darker(param_73, param_74, param_75);
                        }
                        else
                        {
                            _2892 = _2883;
                        }
                        _2859 = _2892;
                    }
                    _2848 = _2859;
                }
                if (_2848)
                {
                    float2 param_76 = qA;
                    float2 param_77 = m;
                    int2 param_78 = r;
                    float param_79 = s;
                    float2 param_80 = size;
                    float param_81 = car_depth;
                    hold = under_car(param_76, param_77, param_78, param_79, param_80, param_81, ng, snap);
                }
                else
                {
                    bool _2912 = !visA;
                    bool _2921;
                    if (_2912)
                    {
                        float4 param_82 = bA;
                        float4 param_83 = bL;
                        float param_84 = 0.125;
                        _2921 = dim_darker(param_82, param_83, param_84);
                    }
                    else
                    {
                        _2921 = _2912;
                    }
                    bool _2930;
                    if (_2921)
                    {
                        float4 param_85 = bB;
                        float4 param_86 = bL;
                        float param_87 = 0.125;
                        _2930 = dim_darker(param_85, param_86, param_87);
                    }
                    else
                    {
                        _2930 = _2921;
                    }
                    if (_2930)
                    {
                        float2 param_88 = qA;
                        float2 param_89 = m;
                        int2 param_90 = r;
                        float param_91 = s;
                        float param_92 = car_depth;
                        hold = car_at(param_88, param_89, param_90, param_91, param_92, ng, snap);
                    }
                }
            }
        }
    }
    if ((!hold) && half5)
    {
        float4 param_93 = bA;
        float4 param_94 = bB;
        float3 param_95 = ad3(param_93, param_94);
        float s6 = 63.75 * mx3(param_95);
        if (s6 < 24.0)
        {
            bool again = (sampled && all(hA == qA)) && all(hB == qB);
            float4 _2977;
            if (again)
            {
                _2977 = sqA;
            }
            else
            {
                float2 param_96 = hA;
                float2 param_97 = size;
                _2977 = mean4(older, olderSmplr, param_96, param_97);
            }
            float4 bqA_1 = _2977;
            float4 _2990;
            if (again)
            {
                _2990 = sqB;
            }
            else
            {
                float2 param_98 = hB;
                float2 param_99 = size;
                _2990 = mean4(newer, newerSmplr, param_98, param_99);
            }
            float4 bqB_1 = _2990;
            float4 param_100 = bqA_1;
            float4 param_101 = bqB_1;
            float3 param_102 = ad3(param_100, param_101);
            float4 param_103 = bqA_1;
            float4 param_104 = bA;
            float3 param_105 = ad3(param_103, param_104);
            float4 param_106 = bqB_1;
            float4 param_107 = bB;
            float3 param_108 = ad3(param_106, param_107);
            float e6 = 63.75 * fast::max(mx3(param_102), fast::min(mx3(param_105), mx3(param_108)));
            hold = e6 > fast::min(71.0, fast::max(16.0, 0.75 * s6));
            if (hold && true)
            {
                float4 param_109 = bqA_1;
                float4 param_110 = bqB_1;
                bool _3040 = darker(param_109, param_110);
                bool _3057;
                if (!_3040)
                {
                    float4 param_111 = bqA_1;
                    float4 param_112 = bA;
                    bool _3048 = darker(param_111, param_112);
                    bool _3056;
                    if (_3048)
                    {
                        float4 param_113 = bqB_1;
                        float4 param_114 = bB;
                        _3056 = darker(param_113, param_114);
                    }
                    else
                    {
                        _3056 = _3048;
                    }
                    _3057 = _3056;
                }
                else
                {
                    _3057 = _3040;
                }
                hold = _3057;
            }
            bool _3061 = (!hold) && contact;
            bool _3069;
            if (_3061)
            {
                float4 param_115 = bA;
                float4 param_116 = bB;
                _3069 = dim_still(param_115, param_116);
            }
            else
            {
                _3069 = _3061;
            }
            if (_3069)
            {
                float4 param_117 = bqA_1;
                float4 param_118 = bqB_1;
                float param_119 = 0.25;
                bool _3078 = dim_darker(param_117, param_118, param_119);
                bool _3097;
                if (!_3078)
                {
                    float4 param_120 = bqA_1;
                    float4 param_121 = bA;
                    float param_122 = 0.25;
                    bool _3087 = dim_darker(param_120, param_121, param_122);
                    bool _3096;
                    if (_3087)
                    {
                        float4 param_123 = bB;
                        float4 param_124 = bqB_1;
                        float param_125 = 0.25;
                        _3096 = dim_darker(param_123, param_124, param_125);
                    }
                    else
                    {
                        _3096 = _3087;
                    }
                    _3097 = _3096;
                }
                else
                {
                    _3097 = _3078;
                }
                bool nearer = _3097;
                float2 param_126 = hA;
                float2 param_127 = m5;
                int2 param_128 = r;
                float param_129 = s;
                float param_130 = car_depth;
                if (car_at(param_126, param_127, param_128, param_129, param_130, ng, snap))
                {
                    bool _3130;
                    if (!nearer)
                    {
                        float4 param_131 = bA;
                        float4 param_132 = bqB_1;
                        float param_133 = 0.125;
                        bool _3120 = dim_darker(param_131, param_132, param_133);
                        bool _3129;
                        if (_3120)
                        {
                            float4 param_134 = bB;
                            float4 param_135 = bqB_1;
                            float param_136 = 0.125;
                            _3129 = dim_darker(param_134, param_135, param_136);
                        }
                        else
                        {
                            _3129 = _3120;
                        }
                        _3130 = _3129;
                    }
                    else
                    {
                        _3130 = nearer;
                    }
                    hold = _3130;
                }
                else
                {
                    if (nearer)
                    {
                        float2 param_137 = hA;
                        float2 param_138 = m5;
                        int2 param_139 = r;
                        float param_140 = s;
                        float2 param_141 = size;
                        float param_142 = car_depth;
                        hold = under_car(param_137, param_138, param_139, param_140, param_141, param_142, ng, snap);
                    }
                }
            }
        }
    }
    return hold;
}

static inline __attribute__((always_inline))
bool hud_same_rules(thread const bool& everywhere, thread const bool& open, thread const uint& flags, thread const bool& ten)
{
    bool _2053 = (flags & 2u) != 0u;
    bool _2065;
    if (!_2053)
    {
        bool _2058 = !ten;
        bool _2064;
        if (_2058)
        {
            _2064 = (flags & 16u) != 0u;
        }
        else
        {
            _2064 = _2058;
        }
        _2065 = _2064;
    }
    else
    {
        _2065 = _2053;
    }
    bool known = _2065;
    bool _2074;
    if (!everywhere)
    {
        _2074 = open && (!known);
    }
    else
    {
        _2074 = everywhere;
    }
    return _2074;
}

static inline __attribute__((always_inline))
bool ui_edge_px(thread const int2& q, thread const float4& bq, constant NgMotion& ng, texture2d<float> older, sampler olderSmplr, texture2d<float> newer, sampler newerSmplr)
{
    float3 b0 = bq.xyz;
    bool found = false;
    for (int k = 0; k < 16; k++)
    {
        int2 at = q + (_561[k & 3] * int2(4 + (6 * (k >> 2))));
        int2 param = at;
        float4 a = px(older, olderSmplr, param, ng);
        int2 param_1 = at;
        float4 b = px(newer, newerSmplr, param_1, ng);
        bool _624;
        if (!found)
        {
            bool _593 = a.w >= 215.0;
            bool _599;
            if (_593)
            {
                _599 = b.w >= 215.0;
            }
            else
            {
                _599 = _593;
            }
            bool _611;
            if (_599)
            {
                float4 param_2 = a;
                float4 param_3 = b;
                float3 param_4 = ad3(param_2, param_3);
                _611 = mx3(param_4) < 24.0;
            }
            else
            {
                _611 = _599;
            }
            bool _623;
            if (_611)
            {
                float3 param_5 = abs(b.xyz - b0);
                _623 = mx3(param_5) > 40.0;
            }
            else
            {
                _623 = _611;
            }
            _624 = _623;
        }
        else
        {
            _624 = found;
        }
        found = _624;
    }
    return found;
}

static inline __attribute__((always_inline))
uint tile_of(thread const int2& q)
{
    bool _3260 = q.x < 0;
    bool _3267;
    if (!_3260)
    {
        _3267 = q.y < 0;
    }
    else
    {
        _3267 = _3260;
    }
    bool _3275;
    if (!_3267)
    {
        _3275 = q.x >= 3840;
    }
    else
    {
        _3275 = _3267;
    }
    bool _3283;
    if (!_3275)
    {
        _3283 = q.y >= 2160;
    }
    else
    {
        _3283 = _3275;
    }
    uint _3284;
    if (_3283)
    {
        _3284 = 4294967295u;
    }
    else
    {
        _3284 = (uint(q.y >> 5) * 120u) + uint(q.x >> 5);
    }
    return _3284;
}

static inline __attribute__((always_inline))
uint ui_tile_state(thread const uint& T, const device NgUiBuf& uibuf)
{
    return uibuf.w[(1567488u + (2u * T)) + 1u];
}

static inline __attribute__((always_inline))
bool ui_moved(thread const float2& c, thread const float& t, thread const float2& size, thread const bool& ui_near, thread float4& col, thread bool& gone, constant NgMotion& ng, texture2d<float> older, sampler olderSmplr, texture2d<float> newer, sampler newerSmplr, const device NgUiBuf& uibuf)
{
    float2 k = ui_scale(ng);
    float2 c4 = c * k;
    int2 p4 = int2(floor(c4));
    int2 param = p4;
    uint D = tile_of(param);
    bool drawn = false;
    col = float4(0.0);
    gone = false;
    if (D == 4294967295u)
    {
        return false;
    }
    bool listed = uibuf.w[1583808u + ((0u + D) * 8u)] != 4294967295u;
    bool _3415;
    bool _3438;
    float4 _3457;
    for (uint round_ = 0u; ((round_ < 2u) && (!drawn)) && listed; round_++)
    {
        for (uint j = 0u; (j < 8u) && (!drawn); j++)
        {
            uint T = uibuf.w[(1583808u + ((0u + D) * 8u)) + j];
            if (T == 4294967295u)
            {
                break;
            }
            float2 d = float2(as_type<half2>(uibuf.w[1567488u + (2u * T)]));
            float2 pB = c4 + (d * (1.0 - t));
            float2 pA = pB - d;
            int2 iB = int2(floor(pB));
            int2 param_1 = iB;
            uint tB = tile_of(param_1);
            if (round_ == 0u)
            {
                _3415 = tB != T;
            }
            else
            {
                bool _3423 = tB == 4294967295u;
                bool _3431;
                if (!_3423)
                {
                    uint param_2 = tB;
                    _3431 = ui_tile_state(param_2, uibuf) != 2u;
                }
                else
                {
                    _3431 = _3423;
                }
                _3415 = _3431;
            }
            if (_3415)
            {
                continue;
            }
            if (t < 0.5)
            {
                uint param_3 = 0u;
                int2 param_4 = int2(floor(pA));
                bool _3446 = uim(param_3, param_4, uibuf);
                _3438 = _3446;
            }
            else
            {
                uint param_5 = 0u;
                int2 param_6 = iB;
                bool _3451 = uim(param_5, param_6, uibuf);
                _3438 = _3451;
            }
            if (_3438)
            {
                drawn = true;
                if (t < 0.5)
                {
                    _3457 = older.sample(olderSmplr, ((pA / k) / size), level(0.0));
                }
                else
                {
                    _3457 = newer.sample(newerSmplr, ((pB / k) / size), level(0.0));
                }
                col = _3457 * 255.0;
            }
        }
    }
    if ((!drawn) && (t >= 0.5))
    {
        bool _3495;
        if (ui_near)
        {
            uint param_7 = D;
            _3495 = ui_tile_state(param_7, uibuf) == 2u;
        }
        else
        {
            _3495 = ui_near;
        }
        gone = _3495;
    }
    else
    {
        if ((!drawn) && ui_near)
        {
            uint j_1 = 0u;
            for (;;)
            {
                bool _3510 = j_1 < 8u;
                bool _3515;
                if (_3510)
                {
                    _3515 = !gone;
                }
                else
                {
                    _3515 = _3510;
                }
                if (_3515)
                {
                    uint T_1 = uibuf.w[(1583808u + ((16320u + D) * 8u)) + j_1];
                    if (T_1 == 4294967295u)
                    {
                        break;
                    }
                    int2 param_8 = int2(floor(c4 + float2(as_type<half2>(uibuf.w[1567488u + (2u * T_1)]))));
                    uint tB_1 = tile_of(param_8);
                    bool _3545 = tB_1 != 4294967295u;
                    bool _3552;
                    if (_3545)
                    {
                        uint param_9 = tB_1;
                        _3552 = ui_tile_state(param_9, uibuf) == 2u;
                    }
                    else
                    {
                        _3552 = _3545;
                    }
                    gone = _3552;
                    j_1++;
                    continue;
                }
                else
                {
                    break;
                }
            }
        }
    }
    return drawn;
}

static inline __attribute__((always_inline))
float4 seam_feather(thread float4& o, thread const Point& pt, thread const float2& qB, thread const float& s, thread const float2& size, constant NgMotion& ng, texture2d<float> older, sampler olderSmplr, texture2d<float> newer, sampler newerSmplr, const device NgSnap& snap)
{
    if (dot(pt.seamM, pt.seamM) > 64.0)
    {
        float2 u = fast::normalize(pt.seamM);
        float2 tn = float2(-u.y, u.x);
        float lm = length(pt.seamM);
        float la0 = length(pt.seamA0);
        float3 acc = float3(0.0);
        float n = 0.0;
        for (int i = 0; i < 10; i++)
        {
            float2 d = (tn * ((6.0 * float(spvSMod(i, 5))) - 12.0)) + (u * (8.0 * float(i / 5)));
            float2 pb = fast::clamp(pt.seamB + d, float2(0.5), size - float2(0.5));
            float2 pa = fast::clamp(pt.seamA + d, float2(0.5), size - float2(0.5));
            uint param = ng.cur;
            float2 param_1 = pb;
            float param_2 = s;
            bool _1802 = length(own_at(param, param_1, param_2, ng, snap) - pt.seamM) <= ((0.25 * lm) + 6.0);
            bool _1821;
            if (_1802)
            {
                uint param_3 = ng.prev;
                float2 param_4 = pa;
                float param_5 = s;
                _1821 = length(own_at(param_3, param_4, param_5, ng, snap) - pt.seamA0) <= ((0.3499999940395355224609375 * la0) + 8.0);
            }
            else
            {
                _1821 = _1802;
            }
            bool same = _1821;
            if (same)
            {
                int2 param_6 = int2(pb);
                int2 param_7 = int2(pa);
                acc += (px(newer, newerSmplr, param_6, ng).xyz - px(older, olderSmplr, param_7, ng).xyz);
                n += 1.0;
            }
        }
        if (n >= 4.0)
        {
            float4 _1847 = o;
            float3 _1858 = fast::max(_1847.xyz + fast::clamp(acc / float3(n), float3(-12.0), float3(12.0)), float3(0.0));
            o.x = _1858.x;
            o.y = _1858.y;
            o.z = _1858.z;
        }
    }
    float2 off = fast::max(-qB, qB - (size - float2(1.0)));
    float w = 0.5 * fast::clamp(1.0 - (fast::max(fast::max(off.x, off.y), 0.0) / 12.0), 0.0, 1.0);
    if (w > 0.0)
    {
        o = mix(o, newer.sample(newerSmplr, (fast::clamp(qB, float2(0.5), size - float2(0.5)) / size), level(0.0)) * 255.0, float4(w));
    }
    return o;
}

kernel void main0(constant NgMotion& ng [[buffer(0)]], const device NgSnap& snap [[buffer(3)]], const device NgField& field [[buffer(5)]], const device NgUiBuf& uibuf [[buffer(7)]], const device NgUiState& uist [[buffer(9)]], const device NgDil& dil [[buffer(11)]], texture2d<float> older [[texture(1)]], texture2d<float> newer [[texture(2)]], texture2d<float, access::write> dst [[texture(6)]], sampler olderSmplr [[sampler(1)]], sampler newerSmplr [[sampler(2)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (any(p >= ng.display_size))
    {
        return;
    }
    float t = ng.t;
    int2 param = p;
    float param_1 = t;
    bool _3635 = scene_frame(param, param_1, older, olderSmplr, newer, newerSmplr, dst);
    if (_3635)
    {
        return;
    }
    bool _3646;
    if (false)
    {
        _3646 = all(p >= int2(64));
    }
    else
    {
        _3646 = false;
    }
    bool _3655;
    if (_3646)
    {
        _3655 = all(p < int2(406, 106));
    }
    else
    {
        _3655 = _3646;
    }
    if (_3655)
    {
        dst.write(mix(older.read(uint2(p), 0), newer.read(uint2(p), 0), float4(t)), uint2(p));
        return;
    }
    float2 size = float2(ng.display_size);
    float s = size.x / float(ng.render_size.x);
    float2 c = float2(p) + float2(0.5);
    int2 r = clamp(int2(float2(p) / float2(s)), int2(0), ng.render_size - int2(1));
    uint cell = uint((r.y * ng.render_size.x) + r.x);
    int2 param_2 = p;
    float4 a0 = px(older, olderSmplr, param_2, ng);
    int2 param_3 = p;
    float4 b0 = px(newer, newerSmplr, param_3, ng);
    uint fm = field.f[cell * 2u];
    uint fw = field.f[(cell * 2u) + 1u];
    uint param_4 = fw;
    bool isHole = cell_state(param_4) != 2u;
    uint param_5 = fw;
    if (cell_state(param_5) == 3u)
    {
        fm = dil.d[cell * 2u];
        fw = dil.d[(cell * 2u) + 1u];
    }
    uint param_6 = fw;
    Point pt = Point{ float2(as_type<half2>(fm)), cell_depth(param_6), short(isHole), short(false), short(false), short(false), short(false), float2(0.0), float2(0.0), float2(0.0), float2(0.0), float2(0.0) };
    if (true)
    {
        Point param_7 = pt;
        int2 param_8 = p;
        int2 param_9 = r;
        float param_10 = t;
        float param_11 = s;
        float2 param_12 = size;
        float4 param_13 = a0;
        float4 param_14 = b0;
        fill_fix(param_7, param_8, param_9, param_10, param_11, param_12, param_13, param_14, ng, snap, field);
        pt = param_7;
    }
    bool hole = bool(pt.hole);
    float depth = pt.depth;
    float2 mr = pt.m;
    float2 m = mr * s;
    float2 qA = c + (m * t);
    float2 qB = c - (m * (1.0 - t));
    float2 param_15 = qA;
    float2 rqA = sharp(param_15);
    float2 param_16 = qB;
    float2 rqB = sharp(param_16);
    float4 cA = older.sample(olderSmplr, (rqA / size), level(0.0)) * 255.0;
    float4 cB = newer.sample(newerSmplr, (rqB / size), level(0.0)) * 255.0;
    float4 nr = select(b0, a0, bool4(t < 0.5));
    bool moving = dot(m, m) > 4.0;
    bool _3844 = all(qA >= float2(0.0));
    bool _3851;
    if (_3844)
    {
        _3851 = all(qA < size);
    }
    else
    {
        _3851 = _3844;
    }
    bool inA = _3851;
    float2 tolB = float2(hole ? 0.0 : 4.0);
    bool _3861 = all(qB >= (-tolB));
    bool _3870;
    if (_3861)
    {
        _3870 = all(qB < (size + tolB));
    }
    else
    {
        _3870 = _3861;
    }
    bool inB = _3870;
    bool mapLarge = ui_map_large(uist);
    bool _3881 = float(p.y) < (size.y * 0.138888895511627197265625);
    bool _3924;
    if (!_3881)
    {
        float _3889;
        if (mapLarge)
        {
            _3889 = size.x * 0.28125;
        }
        else
        {
            _3889 = size.x * 0.22135417163372039794921875;
        }
        bool _3902 = float(p.x) < _3889;
        bool _3923;
        if (_3902)
        {
            float _3909;
            if (mapLarge)
            {
                _3909 = size.y * 0.68148148059844970703125;
            }
            else
            {
                _3909 = size.y * 0.740740716457366943359375;
            }
            _3923 = float(p.y) > _3909;
        }
        else
        {
            _3923 = _3902;
        }
        _3924 = _3923;
    }
    else
    {
        _3924 = _3881;
    }
    bool nearhudBox = _3924;
    bool nearhud = nearhudBox && true;
    bool visA = inA;
    int whyA = inA ? 0 : 1;
    bool thrownA = false;
    bool thrownB = false;
    int2 ra = int2(qA / float2(s));
    if (visA && true)
    {
        uint param_17 = ng.prev;
        int2 param_18 = ra;
        float dA = depth_of(param_17, param_18, ng, snap);
        float param_19 = dA;
        float zA = metres(param_19);
        float param_20 = depth;
        float zP = metres(param_20);
        bool _3965 = zA > ((zP * 0.9700000286102294921875) - 0.0500000007450580596923828125);
        bool _3973;
        if (_3965)
        {
            _3973 = zA < ((zP * 1.2999999523162841796875) + 1.0);
        }
        else
        {
            _3973 = _3965;
        }
        visA = _3973;
        int _3975;
        if (visA)
        {
            _3975 = 0;
        }
        else
        {
            _3975 = (zA < zP) ? 2 : 3;
        }
        whyA = _3975;
        if (visA)
        {
            float dn = dA;
            int _4001;
            int _4011;
            for (int k = 0; k < 4; k++)
            {
                if (k == 0)
                {
                    _4001 = 1;
                }
                else
                {
                    _4001 = (k == 1) ? (-1) : 0;
                }
                if (k == 2)
                {
                    _4011 = 1;
                }
                else
                {
                    _4011 = (k == 3) ? (-1) : 0;
                }
                uint param_21 = ng.prev;
                int2 param_22 = ra + int2(_4001, _4011);
                dn = fast::max(dn, depth_of(param_21, param_22, ng, snap));
            }
            float param_23 = dn;
            visA = metres(param_23) > ((zP * 0.89999997615814208984375) - 0.0500000007450580596923828125);
            whyA = visA ? 0 : 4;
        }
        uint param_24 = ng.prev;
        int2 param_25 = ra;
        float2 mA = motion_of(param_24, param_25, ng, snap);
        float2 _4049;
        if (bool(pt.carried))
        {
            _4049 = pt.mA;
        }
        else
        {
            _4049 = m;
        }
        float2 mref = _4049;
        if (visA && (!nearhud))
        {
            visA = distance(mA, mref / float2(s)) <= fast::max(4.0, 0.449999988079071044921875 * length(mref / float2(s)));
            whyA = visA ? 0 : 5;
        }
        if (dot(m, m) > 16.0)
        {
            float lim = (0.3499999940395355224609375 * length(mref)) + 8.0;
            bool _4098;
            if (visA)
            {
                _4098 = !bool(pt.own);
            }
            else
            {
                _4098 = visA;
            }
            bool _4102;
            if (_4098 || bool(pt.band))
            {
                _4102 = length((mA * s) - mref) > lim;
            }
            else
            {
                _4102 = false;
            }
            bool other = _4102;
            int _4132;
            int _4143;
            for (int k_1 = 0; ((k_1 < 4) && bool(pt.band)) && (!other); k_1++)
            {
                if (k_1 == 0)
                {
                    _4132 = 2;
                }
                else
                {
                    _4132 = (k_1 == 1) ? (-2) : 0;
                }
                if (k_1 == 2)
                {
                    _4143 = 2;
                }
                else
                {
                    _4143 = (k_1 == 3) ? (-2) : 0;
                }
                uint param_26 = ng.prev;
                int2 param_27 = ra + int2(_4132, _4143);
                other = length((motion_of(param_26, param_27, ng, snap) * s) - mref) > lim;
            }
            if (other)
            {
                visA = false;
                thrownA = true;
                whyA = 6;
            }
        }
    }
    bool visB = (!hole) && inB;
    bool _4176 = true && visB;
    bool _4183;
    if (_4176)
    {
        _4183 = dot(m, m) > 16.0;
    }
    else
    {
        _4183 = _4176;
    }
    if (_4183)
    {
        uint param_28 = ng.cur;
        int2 param_29 = int2(qB / float2(s));
        float2 mB = motion_of(param_28, param_29, ng, snap) * s;
        if (length(mB - m) > ((0.25 * length(m)) + 6.0))
        {
            visB = false;
            thrownB = true;
        }
    }
    float K = size.y / 2160.0;
    bool exactKeep = false;
    bool cmpKeep = false;
    uint param_30 = 0u;
    uint param_31 = ui_hud(uist);
    uint mapRules = hud_map_rules(param_30, param_31);
    bool map_up = (mapRules & 1u) != 0u;
    bool map_on = (mapRules & 2u) != 0u;
    bool _4238;
    if (false)
    {
        _4238 = all(c >= (float2(1320.0, 30.0) * K));
    }
    else
    {
        _4238 = false;
    }
    bool _4247;
    if (_4238)
    {
        _4247 = all(c < (float2(2520.0, 170.0) * K));
    }
    else
    {
        _4247 = _4238;
    }
    bool strip = _4247;
    bool _4260;
    if (map_on)
    {
        float2 param_32 = c;
        float param_33 = 40.0;
        float param_34 = K;
        bool param_35 = mapLarge;
        bool _4259 = on_minimap(param_32, param_33, param_34, param_35);
        _4260 = _4259;
    }
    else
    {
        _4260 = map_on;
    }
    bool mapHold = _4260;
    bool _4274;
    if (map_on)
    {
        float2 param_36 = c;
        float param_37 = 110.0;
        float param_38 = K;
        bool param_39 = mapLarge;
        bool _4273 = on_minimap(param_36, param_37, param_38, param_39);
        _4274 = _4273;
    }
    else
    {
        _4274 = map_on;
    }
    bool mapRej = _4274;
    bool _4288;
    if (map_on)
    {
        float2 param_40 = c;
        float param_41 = 34.0;
        float param_42 = K;
        bool param_43 = mapLarge;
        bool _4287 = on_minimap(param_40, param_41, param_42, param_43);
        _4288 = _4287;
    }
    else
    {
        _4288 = map_on;
    }
    bool mapIn = _4288;
    uint param_44 = 0u;
    uint param_45 = ui_hud(uist);
    float param_46 = K;
    bool cmp8 = hud_compass_px(param_44, param_45, param_46);
    bool uiA = false;
    bool uiB = false;
    bool _4300 = cmp8 && moving;
    bool _4325;
    if (_4300)
    {
        bool _4311;
        if (inA)
        {
            float2 param_47 = qA;
            float param_48 = K;
            _4311 = in_compass(param_47, param_48);
        }
        else
        {
            _4311 = inA;
        }
        bool _4324;
        if (!_4311)
        {
            bool _4323;
            if (inB)
            {
                float2 param_49 = qB;
                float param_50 = K;
                _4323 = in_compass(param_49, param_50);
            }
            else
            {
                _4323 = inB;
            }
            _4324 = _4323;
        }
        else
        {
            _4324 = _4311;
        }
        _4325 = _4324;
    }
    else
    {
        _4325 = _4300;
    }
    if (_4325)
    {
        float4 param_51 = cA;
        float4 param_52 = cB;
        float3 param_53 = ad3(param_51, param_52);
        bool differ = ((mx3(param_53) > 24.0) || (!inA)) || (!inB);
        bool _4346 = differ && inA;
        bool _4354;
        if (_4346)
        {
            float2 param_54 = qA;
            float param_55 = K;
            _4354 = in_compass(param_54, param_55);
        }
        else
        {
            _4354 = _4346;
        }
        bool _4360;
        if (_4354)
        {
            float2 param_56 = qA;
            _4360 = ui_opaque_at(older, olderSmplr, param_56, ng);
        }
        else
        {
            _4360 = _4354;
        }
        bool sA = _4360;
        bool _4364 = differ && inB;
        bool _4372;
        if (_4364)
        {
            float2 param_57 = qB;
            float param_58 = K;
            _4372 = in_compass(param_57, param_58);
        }
        else
        {
            _4372 = _4364;
        }
        bool _4378;
        if (_4372)
        {
            float2 param_59 = qB;
            _4378 = ui_opaque_at(newer, newerSmplr, param_59, ng);
        }
        else
        {
            _4378 = _4372;
        }
        bool sB = _4378;
        if ((((!sA) && (!sB)) && inA) && inB)
        {
            int2 param_60 = int2(qA);
            float4 tA = float4(cA.xyz, px(older, olderSmplr, param_60, ng).w);
            int2 param_61 = int2(qB);
            float4 tB = float4(cB.xyz, px(newer, newerSmplr, param_61, ng).w);
            bool _4425;
            if (!differ)
            {
                _4425 = abs(tA.w - tB.w) > 10.0;
            }
            else
            {
                _4425 = differ;
            }
            if (_4425)
            {
                float4 param_62 = tA;
                int2 param_63 = int2(qB);
                float param_64 = 24.0;
                sA = !like_near(newer, newerSmplr, param_62, param_63, param_64, ng);
                float4 param_65 = tB;
                int2 param_66 = int2(qA);
                float param_67 = 24.0;
                sB = !like_near(older, olderSmplr, param_65, param_66, param_67, ng);
            }
        }
        float2 param_68 = c;
        float param_69 = K;
        if (!on_compass_line(param_68, param_69))
        {
            bool _4465;
            if (!sA)
            {
                bool _4464;
                if (inA)
                {
                    float2 param_70 = qA;
                    float param_71 = K;
                    _4464 = on_compass_line(param_70, param_71);
                }
                else
                {
                    _4464 = inA;
                }
                _4465 = _4464;
            }
            else
            {
                _4465 = sA;
            }
            sA = _4465;
            bool _4479;
            if (!sB)
            {
                bool _4478;
                if (inB)
                {
                    float2 param_72 = qB;
                    float param_73 = K;
                    _4478 = on_compass_line(param_72, param_73);
                }
                else
                {
                    _4478 = inB;
                }
                _4479 = _4478;
            }
            else
            {
                _4479 = sB;
            }
            sB = _4479;
        }
        visA = visA && (!sA);
        visB = visB && (!sB);
        bool _4490 = sA && sB;
        bool _4498;
        if (!_4490)
        {
            _4498 = sA && (!visB);
        }
        else
        {
            _4498 = _4490;
        }
        bool _4506;
        if (!_4498)
        {
            _4506 = sB && (!visA);
        }
        else
        {
            _4506 = _4498;
        }
        cmpKeep = _4506;
        uiA = sA;
        uiB = sB;
    }
    if (moving && false)
    {
        float4 param_74 = cA;
        float4 param_75 = cB;
        float3 param_76 = ad3(param_74, param_75);
        bool differ_1 = ((mx3(param_76) > 12.0) || (!inA)) || (!inB);
        float _4530;
        if (inB)
        {
            _4530 = cB.w;
        }
        else
        {
            _4530 = nr.w;
        }
        float refA = _4530;
        float _4541;
        if (inA)
        {
            _4541 = cA.w;
        }
        else
        {
            _4541 = nr.w;
        }
        float refB = _4541;
        bool tA_1 = false;
        bool tB_1 = false;
        bool _4559;
        if (inA)
        {
            float param_77 = cA.w;
            _4559 = off_level(param_77);
        }
        else
        {
            _4559 = inA;
        }
        bool _4567;
        if (_4559)
        {
            _4567 = (cA.w - refA) > 24.0;
        }
        else
        {
            _4567 = _4559;
        }
        if (_4567)
        {
            float2 param_78 = rqA;
            tA_1 = touched_at(older, olderSmplr, param_78, ng);
        }
        bool _4580;
        if (inB)
        {
            float param_79 = cB.w;
            _4580 = off_level(param_79);
        }
        else
        {
            _4580 = inB;
        }
        bool _4588;
        if (_4580)
        {
            _4588 = (cB.w - refB) > 24.0;
        }
        else
        {
            _4588 = _4580;
        }
        if (_4588)
        {
            float2 param_80 = rqB;
            tB_1 = touched_at(newer, newerSmplr, param_80, ng);
        }
        bool _4624;
        if (!uiA)
        {
            bool _4623;
            if (inA)
            {
                bool _4607;
                if (differ_1)
                {
                    float2 param_81 = qA;
                    _4607 = ui_at(older, olderSmplr, newer, newerSmplr, param_81, ng);
                }
                else
                {
                    _4607 = differ_1;
                }
                bool _4620;
                if (!_4607)
                {
                    bool _4613 = strip || mapRej;
                    bool _4619;
                    if (_4613)
                    {
                        _4619 = cA.w > 200.0;
                    }
                    else
                    {
                        _4619 = _4613;
                    }
                    _4620 = _4619;
                }
                else
                {
                    _4620 = _4607;
                }
                _4623 = _4620 || tA_1;
            }
            else
            {
                _4623 = inA;
            }
            _4624 = _4623;
        }
        else
        {
            _4624 = uiA;
        }
        uiA = _4624;
        bool _4655;
        if (!uiB)
        {
            bool _4654;
            if (inB)
            {
                bool _4638;
                if (differ_1)
                {
                    float2 param_82 = qB;
                    _4638 = ui_at(newer, newerSmplr, older, olderSmplr, param_82, ng);
                }
                else
                {
                    _4638 = differ_1;
                }
                bool _4651;
                if (!_4638)
                {
                    bool _4644 = strip || mapRej;
                    bool _4650;
                    if (_4644)
                    {
                        _4650 = cB.w > 200.0;
                    }
                    else
                    {
                        _4650 = _4644;
                    }
                    _4651 = _4650;
                }
                else
                {
                    _4651 = _4638;
                }
                _4654 = _4651 || tB_1;
            }
            else
            {
                _4654 = inB;
            }
            _4655 = _4654;
        }
        else
        {
            _4655 = uiB;
        }
        uiB = _4655;
        visA = visA && (!uiA);
        visB = visB && (!uiB);
    }
    bool _4687;
    if (map_up)
    {
        float2 param_83 = qA;
        float param_84 = 2.0;
        float param_85 = K;
        bool param_86 = mapLarge;
        bool _4674 = on_minimap(param_83, param_84, param_85, param_86);
        bool _4686;
        if (!_4674)
        {
            float2 param_87 = qB;
            float param_88 = 2.0;
            float param_89 = K;
            bool param_90 = mapLarge;
            bool _4685 = on_minimap(param_87, param_88, param_89, param_90);
            _4686 = _4685;
        }
        else
        {
            _4686 = _4674;
        }
        _4687 = _4686;
    }
    else
    {
        _4687 = map_up;
    }
    if (_4687)
    {
        bool _4702;
        if (inA)
        {
            float2 param_91 = qA;
            float param_92 = 2.0;
            float param_93 = K;
            bool param_94 = mapLarge;
            bool _4701 = on_minimap(param_91, param_92, param_93, param_94);
            _4702 = _4701;
        }
        else
        {
            _4702 = inA;
        }
        bool panelA = _4702;
        bool _4715;
        if (inB)
        {
            float2 param_95 = qB;
            float param_96 = 2.0;
            float param_97 = K;
            bool param_98 = mapLarge;
            bool _4714 = on_minimap(param_95, param_96, param_97, param_98);
            _4715 = _4714;
        }
        else
        {
            _4715 = inB;
        }
        bool panelB = _4715;
        visA = visA && (!panelA);
        visB = visB && (!panelB);
        uiA = uiA || panelA;
        uiB = uiB || panelB;
    }
    bool sxA = false;
    bool sxB = false;
    if (false)
    {
        float2 k4 = ui_scale(ng);
        bool _4746;
        if (inA)
        {
            uint param_99 = 0u;
            float2 param_100 = qA * k4;
            _4746 = uim_at(param_99, param_100, uibuf);
        }
        else
        {
            _4746 = inA;
        }
        bool sA_1 = _4746;
        bool _4757;
        if (inB)
        {
            uint param_101 = 0u;
            float2 param_102 = qB * k4;
            _4757 = uim_at(param_101, param_102, uibuf);
        }
        else
        {
            _4757 = inB;
        }
        bool sB_1 = _4757;
        visA = visA && (!sA_1);
        visB = visB && (!sB_1);
        bool _4768 = sA_1 && sB_1;
        bool _4776;
        if (!_4768)
        {
            _4776 = sA_1 && (!visB);
        }
        else
        {
            _4776 = _4768;
        }
        bool _4784;
        if (!_4776)
        {
            _4784 = sB_1 && (!visA);
        }
        else
        {
            _4784 = _4776;
        }
        exactKeep = _4784;
        sxA = sA_1;
        sxB = sB_1;
    }
    float _4791;
    if (visA && visB)
    {
        _4791 = float(t < 0.5);
    }
    else
    {
        float _4799;
        if (visA)
        {
            _4799 = 1.0;
        }
        else
        {
            float _4804;
            if (visB)
            {
                _4804 = 0.0;
            }
            else
            {
                float _4811;
                if (hole && inA)
                {
                    _4811 = 1.0;
                }
                else
                {
                    _4811 = 1.0 - t;
                }
                _4804 = _4811;
            }
            _4799 = _4804;
        }
        _4791 = _4799;
    }
    float wA = _4791;
    bool keep = false;
    if ((!visA) && (!visB))
    {
        if (thrownA || thrownB)
        {
            if ((!thrownA) && inA)
            {
                wA = 1.0;
            }
            else
            {
                if (((!thrownB) && inB) && (!hole))
                {
                    wA = 0.0;
                }
                else
                {
                    keep = true;
                }
            }
        }
        else
        {
            if (!(inA && inB))
            {
                keep = !nearhud;
            }
            else
            {
                if (true)
                {
                    uint param_103 = ng.prev;
                    int2 param_104 = ra;
                    uint param_105 = ng.cur;
                    int2 param_106 = int2(qB / float2(s));
                    wA = float(depth_of(param_103, param_104, ng, snap) <= depth_of(param_105, param_106, ng, snap));
                }
            }
        }
    }
    if (uiA != uiB)
    {
        if (uiA ? inB : inA)
        {
            wA = uiA ? 0.0 : 1.0;
        }
        else
        {
            keep = true;
        }
    }
    else
    {
        if (uiA && uiB)
        {
            keep = true;
        }
    }
    keep = (keep || exactKeep) || cmpKeep;
    if (false && (!keep))
    {
        bool _4916 = all(qA >= float2(62.0));
        bool _4925;
        if (_4916)
        {
            _4925 = all(qA < float2(408.0, 108.0));
        }
        else
        {
            _4925 = _4916;
        }
        bool onA = _4925;
        bool _4929 = all(qB >= float2(62.0));
        bool _4935;
        if (_4929)
        {
            _4935 = all(qB < float2(408.0, 108.0));
        }
        else
        {
            _4935 = _4929;
        }
        bool onB = _4935;
        if (onA && onB)
        {
            keep = true;
        }
        else
        {
            if (onA)
            {
                wA = 0.0;
            }
            else
            {
                if (onB)
                {
                    wA = 1.0;
                }
            }
        }
    }
    float4 _4951;
    if (keep)
    {
        _4951 = nr;
    }
    else
    {
        _4951 = mix(cB, cA, float4(wA));
    }
    float4 o = _4951;
    int rule = int(keep);
    bool _4967 = !hole;
    bool _4980;
    if (_4967)
    {
        uint param_107 = ng.cur;
        int2 param_108 = r;
        _4980 = depth > (1.25 * depth_of(param_107, param_108, ng, snap));
    }
    else
    {
        _4980 = _4967;
    }
    bool _4996;
    if (_4980)
    {
        bool _4995;
        if (!false)
        {
            uint param_109 = ng.prev;
            int2 param_110 = r;
            _4995 = depth > (1.25 * depth_of(param_109, param_110, ng, snap));
        }
        else
        {
            _4995 = false;
        }
        _4996 = _4995;
    }
    else
    {
        _4996 = _4980;
    }
    bool passing = _4996;
    bool passPan = passing && true;
    bool passHold = passPan && false;
    bool passLike = passPan && false;
    bool param_111 = true;
    uint param_112 = 0u;
    uint param_113 = uist.w[18];
    bool travel = drive_hold(param_111, param_112, param_113);
    bool tHeld = false;
    bool _5022 = ((!keep) && (!uiA)) && (!uiB);
    bool _5032;
    if (_5022)
    {
        _5032 = float(p.y) >= (300.0 * K);
    }
    else
    {
        _5032 = _5022;
    }
    bool _5044;
    if (_5032)
    {
        float2 param_114 = c;
        float param_115 = 40.0;
        float param_116 = K;
        bool param_117 = mapLarge;
        bool _5042 = on_minimap(param_114, param_115, param_116, param_117);
        _5044 = !_5042;
    }
    else
    {
        _5044 = _5032;
    }
    if (_5044 && (!passHold))
    {
        float car_depth = 0.0;
        int2 car = int2(0);
        if (travel)
        {
            car = int2(int(uist.w[1024]), int(uist.w[1025]));
            car_depth = as_type<float>(uist.w[1026]);
        }
        int2 param_118 = p;
        int2 param_119 = r;
        float2 param_120 = qA;
        float2 param_121 = qB;
        float4 param_122 = cA;
        float4 param_123 = cB;
        float4 param_124 = a0;
        float4 param_125 = b0;
        bool param_126 = visA;
        bool param_127 = visB;
        float2 param_128 = m;
        float param_129 = s;
        float2 param_130 = size;
        bool param_131 = travel;
        float param_132 = car_depth;
        bool reject = held(param_118, param_119, param_120, param_121, param_122, param_123, param_124, param_125, param_126, param_127, param_128, param_129, param_130, param_131, param_132, ng, older, olderSmplr, newer, newerSmplr, snap);
        tHeld = reject && travel;
        if (reject && (!travel))
        {
            o = nr;
            rule = 1;
        }
        if (tHeld)
        {
            uint param_133 = ng.cur;
            int2 param_134 = car;
            float2 mc = motion_of(param_133, param_134, ng, snap) * s;
            o = mix(a0, b0, float4(t));
            if (dot(mc, mc) < 4096.0)
            {
                o = mix(older.sample(olderSmplr, ((c + (mc * t)) / size), level(0.0)), newer.sample(newerSmplr, ((c - (mc * (1.0 - t))) / size), level(0.0)), float4(t)) * 255.0;
            }
            rule = 10;
        }
    }
    float4 param_135 = a0;
    float4 param_136 = b0;
    float3 param_137 = ad3(param_135, param_136);
    float du = mx3(param_137);
    bool param_138 = false;
    bool param_139 = false;
    uint param_140 = 0u;
    bool param_141 = false;
    bool same = hud_same_rules(param_138, param_139, param_140, param_141);
    if ((((du < 3.0) && moving) && (!passing)) && same)
    {
        o = (a0 + b0) * 0.5;
        rule = 2;
    }
    else
    {
        bool _5192 = (visA && visB) && (!tHeld);
        bool _5209;
        if (_5192)
        {
            bool _5208;
            if (!same)
            {
                float4 param_142 = cA;
                float4 param_143 = cB;
                float3 param_144 = ad3(param_142, param_143);
                _5208 = mx3(param_144) > 20.0;
            }
            else
            {
                _5208 = same;
            }
            _5209 = _5208;
        }
        else
        {
            _5209 = _5192;
        }
        if (_5209)
        {
            float4 param_145 = cA;
            float4 param_146 = cB;
            float3 param_147 = ad3(param_145, param_146);
            float dw = mx3(param_147);
            float lU = dot(mix(a0, b0, float4(t)).xyz, float3(0.2989999949932098388671875, 0.58700001239776611328125, 0.114000000059604644775390625));
            float eA = abs(dot(cA.xyz, float3(0.2989999949932098388671875, 0.58700001239776611328125, 0.114000000059604644775390625)) - lU);
            float eB = abs(dot(cB.xyz, float3(0.2989999949932098388671875, 0.58700001239776611328125, 0.114000000059604644775390625)) - lU);
            bool _5244 = passPan && true;
            bool _5261;
            if (_5244)
            {
                uint param_148 = ng.prev;
                int2 param_149 = ra;
                uint param_150 = ng.prev;
                int2 param_151 = r;
                _5261 = depth_of(param_148, param_149, ng, snap) > (1.25 * depth_of(param_150, param_151, ng, snap));
            }
            else
            {
                _5261 = _5244;
            }
            bool _5282;
            if (_5261)
            {
                uint param_152 = ng.cur;
                int2 param_153 = int2(qB / float2(s));
                uint param_154 = ng.cur;
                int2 param_155 = r;
                _5282 = depth_of(param_152, param_153, ng, snap) > (1.25 * depth_of(param_154, param_155, ng, snap));
            }
            else
            {
                _5282 = _5261;
            }
            bool passEdge = _5282;
            bool _5293 = (((!keep) && (!passEdge)) && (du < 24.0)) && (dw > 20.0);
            bool _5300;
            if (_5293)
            {
                _5300 = fast::max(eA, eB) > 20.0;
            }
            else
            {
                _5300 = _5293;
            }
            bool _5312;
            if (_5300)
            {
                _5312 = fast::min(eA, eB) < (0.4000000059604644775390625 * fast::max(eA, eB));
            }
            else
            {
                _5312 = _5300;
            }
            if (_5312)
            {
                o = select(cB, cA, bool4(eA < eB));
                rule = 3;
            }
            else
            {
                if ((((du < (0.25 * dw)) && (du < 24.0)) && (dw > 48.0)) && same)
                {
                    o = mix(a0, b0, float4(t));
                    rule = 4;
                }
                else
                {
                    bool _5347 = (dw > 40.0) && (!keep);
                    bool _5354;
                    if (_5347)
                    {
                        _5354 = !(travel && passLike);
                    }
                    else
                    {
                        _5354 = _5347;
                    }
                    if (_5354)
                    {
                        float4 _5359;
                        if (!travel)
                        {
                            _5359 = select(cB, cA, bool4(t < 0.5));
                        }
                        else
                        {
                            float4 param_156 = cA;
                            float4 param_157 = nr;
                            float3 param_158 = ad3(param_156, param_157);
                            float4 param_159 = cB;
                            float4 param_160 = nr;
                            float3 param_161 = ad3(param_159, param_160);
                            _5359 = select(cB, cA, bool4(mx3(param_158) <= mx3(param_161)));
                        }
                        o = _5359;
                        rule = 5;
                    }
                }
            }
        }
    }
    bool _5400;
    if (map_up)
    {
        float2 param_162 = c;
        float param_163 = 0.0;
        float param_164 = K;
        bool param_165 = mapLarge;
        bool _5399 = on_minimap(param_162, param_163, param_164, param_165);
        _5400 = _5399;
    }
    else
    {
        _5400 = map_up;
    }
    if (_5400)
    {
        o = nr;
        rule = 13;
    }
    else
    {
        if (map_up && mapIn)
        {
            float4 _5413;
            if (t < 0.5)
            {
                _5413 = newer.sample(newerSmplr, ((c - m) / size), level(0.0));
            }
            else
            {
                _5413 = older.sample(olderSmplr, ((c + m) / size), level(0.0));
            }
            float4 other_1 = _5413 * 255.0;
            float4 param_166 = nr;
            float4 param_167 = other_1;
            float3 param_168 = ad3(param_166, param_167);
            bool _5440 = mx3(param_168) > 40.0;
            bool _5452;
            if (!_5440)
            {
                float4 param_169 = cA;
                float4 param_170 = cB;
                float3 param_171 = ad3(param_169, param_170);
                _5452 = mx3(param_171) > 40.0;
            }
            else
            {
                _5452 = _5440;
            }
            if (_5452)
            {
                o = nr;
                rule = 14;
            }
        }
        else
        {
            if (cmp8 && strip)
            {
                bool held_1 = false;
                if (moving)
                {
                    float2 param_172 = c;
                    float param_173 = K;
                    bool _5471 = on_compass_line(param_172, param_173);
                    bool _5483;
                    if (_5471)
                    {
                        _5483 = (abs(m.y) * fast::max(t, 1.0 - t)) > 0.75;
                    }
                    else
                    {
                        _5483 = _5471;
                    }
                    if (_5483)
                    {
                        held_1 = true;
                    }
                    else
                    {
                        float2 _5490;
                        if (t < 0.5)
                        {
                            _5490 = c - m;
                        }
                        else
                        {
                            _5490 = c + m;
                        }
                        float2 qo = _5490;
                        int2 iqo = int2(qo);
                        float4 _5507;
                        if (t < 0.5)
                        {
                            int2 param_174 = iqo;
                            _5507 = float4(newer.sample(newerSmplr, (qo / size), level(0.0)).xyz * 255.0, px(newer, newerSmplr, param_174, ng).w);
                        }
                        else
                        {
                            int2 param_175 = iqo;
                            _5507 = float4(older.sample(olderSmplr, (qo / size), level(0.0)).xyz * 255.0, px(older, olderSmplr, param_175, ng).w);
                        }
                        float4 other_2 = _5507;
                        float4 param_176 = nr;
                        float4 param_177 = other_2;
                        float3 param_178 = ad3(param_176, param_177);
                        bool otherColour = mx3(param_178) > 24.0;
                        if (nr.w >= 200.0)
                        {
                            held_1 = otherColour;
                        }
                        else
                        {
                            bool _5569;
                            if (!otherColour)
                            {
                                _5569 = abs(nr.w - other_2.w) > 10.0;
                            }
                            else
                            {
                                _5569 = otherColour;
                            }
                            if (_5569)
                            {
                                bool _5574;
                                if (t < 0.5)
                                {
                                    float4 param_179 = nr;
                                    int2 param_180 = iqo;
                                    float param_181 = 24.0;
                                    _5574 = !like_near(newer, newerSmplr, param_179, param_180, param_181, ng);
                                }
                                else
                                {
                                    float4 param_182 = nr;
                                    int2 param_183 = iqo;
                                    float param_184 = 24.0;
                                    _5574 = !like_near(older, olderSmplr, param_182, param_183, param_184, ng);
                                }
                                held_1 = _5574;
                            }
                        }
                    }
                }
                if (held_1)
                {
                    o = nr;
                    rule = 16;
                }
            }
        }
    }
    bool passUI = ((((passPan && false) && inA) && inB) && (!uiA)) && (!uiB);
    bool want67 = false;
    float4 ow = float4(0.0);
    bool _5616 = (false && moving) && (!tHeld);
    bool _5623;
    if (_5616)
    {
        float param_185 = nr.w;
        _5623 = tch(param_185);
    }
    else
    {
        _5623 = _5616;
    }
    if ((_5623 && (!strip)) && (!mapHold))
    {
        float2 _5635;
        if (t < 0.5)
        {
            _5635 = c - m;
        }
        else
        {
            _5635 = c + m;
        }
        float2 qo_1 = _5635;
        bool _5648 = all(qo_1 >= float2(0.0));
        bool _5655;
        if (_5648)
        {
            _5655 = all(qo_1 < size);
        }
        else
        {
            _5655 = _5648;
        }
        if (_5655)
        {
            float4 _5660;
            if (t < 0.5)
            {
                _5660 = newer.sample(newerSmplr, (qo_1 / size), level(0.0));
            }
            else
            {
                _5660 = older.sample(olderSmplr, (qo_1 / size), level(0.0));
            }
            ow = _5660 * 255.0;
            float param_186 = ow.w;
            bool _5680 = !off_level(param_186);
            bool _5689;
            if (_5680)
            {
                _5689 = (nr.w - ow.w) > 40.0;
            }
            else
            {
                _5689 = _5680;
            }
            want67 = _5689;
        }
    }
    bool _5693 = strip || mapHold;
    bool _5699;
    if (_5693)
    {
        _5699 = nr.w >= 215.0;
    }
    else
    {
        _5699 = _5693;
    }
    bool stripHold = _5699;
    bool _5702 = false && moving;
    bool _5708;
    if (_5702)
    {
        _5708 = a0.w >= 215.0;
    }
    else
    {
        _5708 = _5702;
    }
    bool _5714;
    if (_5708)
    {
        _5714 = b0.w >= 215.0;
    }
    else
    {
        _5714 = _5708;
    }
    bool both8 = (_5714 && (du < 64.0)) && (!mapIn);
    bool _5723 = false && moving;
    bool _5730;
    if (_5723)
    {
        float param_187 = a0.w;
        _5730 = tch(param_187);
    }
    else
    {
        _5730 = _5723;
    }
    bool _5737;
    if (_5730)
    {
        float param_188 = b0.w;
        _5737 = tch(param_188);
    }
    else
    {
        _5737 = _5730;
    }
    bool both9 = _5737 && (!mapIn);
    bool _5750 = ((inA && inB) && (!uiA)) && (!uiB);
    bool _5759;
    if (_5750)
    {
        _5759 = fast::max(cA.w, cB.w) < 200.0;
    }
    else
    {
        _5759 = _5750;
    }
    bool world_crosses = _5759;
    bool _5762;
    if (passUI)
    {
        bool _5777;
        if (!want67)
        {
            bool _5770 = !stripHold;
            bool _5776;
            if (_5770)
            {
                _5776 = both8 || both9;
            }
            else
            {
                _5776 = _5770;
            }
            _5777 = _5776;
        }
        else
        {
            _5777 = want67;
        }
        _5762 = _5777;
    }
    else
    {
        bool _5783 = (!want67) && (!stripHold);
        bool _5800;
        if (_5783)
        {
            bool _5787;
            if (both8)
            {
                _5787 = world_crosses;
            }
            else
            {
                bool _5798;
                if (both9)
                {
                    _5798 = nr.w >= 215.0;
                }
                else
                {
                    _5798 = both9;
                }
                _5787 = _5798;
            }
            _5800 = _5787;
        }
        else
        {
            _5800 = _5783;
        }
        _5762 = _5800;
    }
    bool askEdge = _5762;
    bool _5811;
    if (askEdge)
    {
        int2 param_189 = p;
        float4 param_190 = b0;
        _5811 = ui_edge_px(param_189, param_190, ng, older, olderSmplr, newer, newerSmplr);
    }
    else
    {
        _5811 = askEdge;
    }
    bool edge = _5811;
    bool ui_done = false;
    bool _5820;
    if (want67)
    {
        _5820 = (!passUI) || edge;
    }
    else
    {
        _5820 = want67;
    }
    if (_5820)
    {
        float al = fast::clamp((nr.w - ow.w) / (255.0 - ow.w), 0.0, 1.0);
        bool _5838 = inA && (!uiA);
        bool _5846;
        if (_5838)
        {
            float param_191 = cA.w;
            _5846 = !off_level(param_191);
        }
        else
        {
            _5846 = _5838;
        }
        bool cleanA = _5846;
        bool _5851 = inB && (!uiB);
        bool _5859;
        if (_5851)
        {
            float param_192 = cB.w;
            _5859 = !off_level(param_192);
        }
        else
        {
            _5859 = _5851;
        }
        bool cleanB = _5859;
        bool _5861 = al > 0.9700000286102294921875;
        bool _5869;
        if (!_5861)
        {
            _5869 = !(cleanA || cleanB);
        }
        else
        {
            _5869 = _5861;
        }
        if (_5869)
        {
            o = nr;
            rule = 6;
        }
        else
        {
            float4 _5878;
            if (cleanA && cleanB)
            {
                _5878 = mix(cB, cA, float4(wA));
            }
            else
            {
                _5878 = select(cB, cA, bool4(cleanA));
            }
            float4 gen = _5878;
            o = float4(fast::clamp(nr.xyz + ((gen.xyz - ow.xyz) * (1.0 - al)), float3(0.0), float3(255.0)), nr.w);
            rule = 7;
        }
        ui_done = true;
    }
    if (ui_done)
    {
    }
    else
    {
        if (stripHold)
        {
            o = nr;
            rule = 8;
        }
        else
        {
            if (both8)
            {
                if (((!world_crosses) && (!passUI)) || edge)
                {
                    o = nr;
                    rule = 8;
                }
            }
            else
            {
                if (both9)
                {
                    if (((nr.w < 215.0) && (!passUI)) || edge)
                    {
                        o = nr;
                        rule = 9;
                    }
                }
            }
        }
    }
    int2 p4 = int2(floor(c * ui_scale(ng)));
    uint nearMask = (t < 0.5) ? 0u : 0u;
    bool _5967;
    if (false)
    {
        uint param_193 = nearMask;
        int2 param_194 = p4;
        bool _5966 = uim(param_193, param_194, uibuf);
        _5967 = _5966;
    }
    else
    {
        _5967 = false;
    }
    bool nearUI = _5967;
    bool drawn = false;
    bool gone = false;
    float4 drawn_c = float4(0.0);
    if (false)
    {
        float2 param_195 = c;
        float param_196 = t;
        float2 param_197 = size;
        bool param_198 = nearUI;
        float4 param_199;
        bool param_200;
        bool _5983 = ui_moved(param_195, param_196, param_197, param_198, param_199, param_200, ng, older, olderSmplr, newer, newerSmplr, uibuf);
        drawn_c = param_199;
        gone = param_200;
        drawn = _5983;
    }
    if ((false && (!gone)) && nearUI)
    {
        o = nr;
        rule = 11;
    }
    if (drawn)
    {
        o = drawn_c;
        rule = 12;
    }
    if (false && drawn)
    {
        float4 _6003 = o;
        float3 _6008 = mix(_6003.xyz, float3(0.0, 255.0, 255.0), float3(0.60000002384185791015625));
        o.x = _6008.x;
        o.y = _6008.y;
        o.z = _6008.z;
    }
    else
    {
        if ((false && (!gone)) && nearUI)
        {
            float4 _6023 = o;
            float3 _6027 = mix(_6023.xyz, float3(255.0, 0.0, 255.0), float3(0.60000002384185791015625));
            o.x = _6027.x;
            o.y = _6027.y;
            o.z = _6027.z;
        }
    }
    if (((((rule == 0) && (!nearhud)) && inA) && bool(pt.carried)) && hole)
    {
        float4 param_201 = o;
        Point param_202 = pt;
        float2 param_203 = qB;
        float param_204 = s;
        float2 param_205 = size;
        float4 _6058 = seam_feather(param_201, param_202, param_203, param_204, param_205, ng, older, olderSmplr, newer, newerSmplr, snap);
        o = _6058;
    }
    o /= float4(255.0);
    dst.write(o, uint2(p));
}

