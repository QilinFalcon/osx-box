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

struct NgKeys
{
    uint k[1];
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

constant spvUnsafeArray<int2, 4> _556 = spvUnsafeArray<int2, 4>({ int2(1, 0), int2(-1, 0), int2(0, 1), int2(0, -1) });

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
        float4 _3229;
        if (t < 0.5)
        {
            _3229 = older.read(uint2(p), 0);
        }
        else
        {
            _3229 = newer.read(uint2(p), 0);
        }
        dst.write(_3229, uint2(p));
    }
    return true;
}

static inline __attribute__((always_inline))
float4 px(texture2d<float> s, sampler sSmplr, thread const int2& q, constant NgMotion& ng)
{
    return s.read(uint2(clamp(q, int2(0), ng.display_size - int2(1))), 0) * 255.0;
}

static inline __attribute__((always_inline))
float cell_depth(thread const uint& w)
{
    return as_type<float>(w & 4294967292u);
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
    uint _873 = texel(param, ng);
    return float2(as_type<half2>(snap.data[slot + _873]));
}

static inline __attribute__((always_inline))
bool no_motion(thread const float2& v)
{
    return dot(v, v) >= 2560000.0;
}

static inline __attribute__((always_inline))
bool on_screen(thread const float2& q, thread const float2& size)
{
    bool _897 = all(q >= float2(0.0));
    bool _904;
    if (_897)
    {
        _904 = all(q < size);
    }
    else
    {
        _904 = _897;
    }
    return _904;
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
    uint _861 = texel(param, ng);
    return as_type<float>(snap.data[(slot + _861) + 1u]);
}

static inline __attribute__((always_inline))
float metres(thread const float& d)
{
    float _308;
    if (d > 0.0)
    {
        _308 = 0.0500000007450580596923828125 / d;
    }
    else
    {
        _308 = 100000.0;
    }
    return _308;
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
void fill_fix(thread Point& pt, thread const int2& p, thread const int2& r, thread const float& t, thread const float& s, thread const float2& size, thread const float4& pa, thread const float4& pb, constant NgMotion& ng, const device NgSnap& snap, const device NgKeys& keys, const device NgField& field)
{
    float2 c = float2(p) + float2(0.5);
    uint param = ng.prev;
    int2 param_1 = r;
    float2 mA0 = motion_of(param, param_1, ng, snap) * s;
    uint param_2 = ng.cur;
    int2 param_3 = r;
    float2 mB0 = motion_of(param_2, param_3, ng, snap) * s;
    bool _945;
    if (bool(pt.hole))
    {
        _945 = dot(mB0, mB0) > 64.0;
    }
    else
    {
        _945 = bool(pt.hole);
    }
    bool _956;
    if (_945)
    {
        bool _954;
        if (true)
        {
            float2 param_4 = mB0;
            _954 = no_motion(param_4);
        }
        else
        {
            _954 = true;
        }
        _956 = !_954;
    }
    else
    {
        _956 = _945;
    }
    if (_956)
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
            if (keys.k[cell] == 0u)
            {
                continue;
            }
            float2 me = float2(as_type<half2>(field.f[cell * 2u])) * s;
            float2 qf = c + (me * t);
            float2 qBe = c - (me * (1.0 - t));
            bool _1069;
            if (!offB)
            {
                float2 param_9 = qBe;
                float2 param_10 = size;
                _1069 = !on_screen(param_9, param_10);
            }
            else
            {
                _1069 = offB;
            }
            bool _1077;
            if (_1069)
            {
                float2 param_11 = qf;
                float2 param_12 = size;
                _1077 = on_screen(param_11, param_12);
            }
            else
            {
                _1077 = _1069;
            }
            bool _1084;
            if (_1077)
            {
                _1084 = dot(me, me) < 2560000.0;
            }
            else
            {
                _1084 = _1077;
            }
            if (_1084)
            {
                pt.m = me / float2(s);
                uint param_13 = field.f[(cell * 2u) + 1u];
                pt.depth = cell_depth(param_13);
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
                    bool _1219;
                    if (true)
                    {
                        uint param_14 = ng.cur;
                        float2 param_15 = be;
                        float param_16 = s;
                        float2 param_17 = own_at(param_14, param_15, param_16, ng, snap);
                        bool _1176 = no_motion(param_17);
                        bool _1190;
                        if (!_1176)
                        {
                            uint param_18 = ng.cur;
                            float2 param_19 = bi;
                            float param_20 = s;
                            float2 param_21 = own_at(param_18, param_19, param_20, ng, snap);
                            _1190 = no_motion(param_21);
                        }
                        else
                        {
                            _1190 = _1176;
                        }
                        bool _1204;
                        if (!_1190)
                        {
                            uint param_22 = ng.prev;
                            float2 param_23 = sa;
                            float param_24 = s;
                            float2 param_25 = own_at(param_22, param_23, param_24, ng, snap);
                            _1204 = no_motion(param_25);
                        }
                        else
                        {
                            _1204 = _1190;
                        }
                        bool _1218;
                        if (!_1204)
                        {
                            uint param_26 = ng.prev;
                            float2 param_27 = ai;
                            float param_28 = s;
                            float2 param_29 = own_at(param_26, param_27, param_28, ng, snap);
                            _1218 = no_motion(param_29);
                        }
                        else
                        {
                            _1218 = _1204;
                        }
                        _1219 = _1218;
                    }
                    else
                    {
                        _1219 = true;
                    }
                    bool sky = _1219;
                    if (((lb > 24.0) && (la > 24.0)) && (!sky))
                    {
                        uint param_30 = ng.cur;
                        float2 param_31 = be;
                        float param_32 = s;
                        uint param_33 = ng.cur;
                        float2 param_34 = bi;
                        float param_35 = s;
                        float2 k = (own_at(param_30, param_31, param_32, ng, snap) - own_at(param_33, param_34, param_35, ng, snap)) / float2(lb);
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
                            float2 param_36 = qx;
                            float2 param_37 = size;
                            if (on_screen(param_36, param_37))
                            {
                                uint param_38 = ng.prev;
                                float2 param_39 = sa;
                                float param_40 = s;
                                float2 a0 = own_at(param_38, param_39, param_40, ng, snap);
                                uint param_41 = ng.prev;
                                float2 param_42 = ai;
                                float param_43 = s;
                                pt.mA = a0 + (((a0 - own_at(param_41, param_42, param_43, ng, snap)) / float2(la)) * fast::clamp(dot(sa - qx, u), 0.0, 1.5 * lm));
                                pt.m = mx / float2(s);
                                uint param_44 = ng.prev;
                                int2 param_45 = int2(qx / float2(s));
                                pt.depth = depth_of(param_44, param_45, ng, snap);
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
    bool _1382;
    if (bool(pt.hole))
    {
        _1382 = !bool(pt.band);
    }
    else
    {
        _1382 = bool(pt.hole);
    }
    if (_1382)
    {
        float2 mm = mA0;
        bool inside = true;
        for (int i_1 = 0; (i_1 < 3) && inside; i_1++)
        {
            float2 q_1 = c + (mm * t);
            float2 param_46 = q_1;
            float2 param_47 = size;
            inside = on_screen(param_46, param_47);
            if (inside)
            {
                uint param_48 = ng.prev;
                float2 param_49 = q_1;
                float param_50 = s;
                mm = own_at(param_48, param_49, param_50, ng, snap);
            }
        }
        float2 qf_1 = c + (mm * t);
        bool _1436;
        if (inside)
        {
            float2 param_51 = qf_1;
            float2 param_52 = size;
            _1436 = on_screen(param_51, param_52);
        }
        else
        {
            _1436 = inside;
        }
        bool _1443;
        if (_1436)
        {
            _1443 = dot(mm, mm) < 2560000.0;
        }
        else
        {
            _1443 = _1436;
        }
        if (_1443)
        {
            pt.m = mm / float2(s);
            uint param_53 = ng.prev;
            int2 param_54 = int2(qf_1 / float2(s));
            pt.depth = depth_of(param_53, param_54, ng, snap);
            pt.own = short(true);
        }
    }
    float m2 = (dot(pt.m, pt.m) * s) * s;
    bool _1474 = m2 > 64.0;
    bool _1484;
    if (_1474)
    {
        _1484 = dot(mA0, mA0) < (0.0199999995529651641845703125 * m2);
    }
    else
    {
        _1484 = _1474;
    }
    bool _1493;
    if (_1484)
    {
        _1493 = dot(mB0, mB0) < (0.0199999995529651641845703125 * m2);
    }
    else
    {
        _1493 = _1484;
    }
    if (_1493)
    {
        uint param_55 = ng.prev;
        int2 param_56 = r;
        float dA0 = depth_of(param_55, param_56, ng, snap);
        uint param_57 = ng.cur;
        int2 param_58 = r;
        float dB0 = depth_of(param_57, param_58, ng, snap);
        float param_59 = dA0;
        float zA0 = metres(param_59);
        float param_60 = dB0;
        float zB0 = metres(param_60);
        float4 param_61 = pa;
        float4 param_62 = pb;
        float3 param_63 = ad3(param_61, param_62);
        bool _1525 = mx3(param_63) < 10.0;
        bool _1540;
        if (_1525)
        {
            _1540 = abs(zA0 - zB0) < ((0.07999999821186065673828125 * fast::min(zA0, zB0)) + 0.100000001490116119384765625);
        }
        else
        {
            _1540 = _1525;
        }
        if (_1540)
        {
            pt.m = mix(mA0, mB0, float2(t)) / float2(s);
            pt.depth = fast::max(dA0, dB0);
            pt.hole = short(false);
            pt.band = short(false);
            pt.carried = short(false);
            pt.own = short(true);
        }
    }
    bool _1565;
    if (false)
    {
        _1565 = !bool(pt.hole);
    }
    else
    {
        _1565 = false;
    }
    bool _1571;
    if (_1565)
    {
        _1571 = !bool(pt.own);
    }
    else
    {
        _1571 = _1565;
    }
    if (_1571)
    {
        float2 m = pt.m * s;
        float param_64 = pt.depth;
        float far = (metres(param_64) * 1.2999999523162841796875) + 1.0;
        float2 qA = c + (m * t);
        float2 qB = c - (m * (1.0 - t));
        float2 param_65 = qA;
        float2 param_66 = size;
        bool _1604 = on_screen(param_65, param_66);
        bool _1612;
        if (_1604)
        {
            float2 param_67 = qB;
            float2 param_68 = size;
            _1612 = on_screen(param_67, param_68);
        }
        else
        {
            _1612 = _1604;
        }
        bool _1619;
        if (_1612)
        {
            _1619 = dot(mB0, mB0) < 2560000.0;
        }
        else
        {
            _1619 = _1612;
        }
        bool _1636;
        if (_1619)
        {
            uint param_69 = ng.prev;
            int2 param_70 = int2(qA / float2(s));
            float param_71 = depth_of(param_69, param_70, ng, snap);
            _1636 = metres(param_71) >= far;
        }
        else
        {
            _1636 = _1619;
        }
        if (_1636)
        {
            uint param_72 = ng.cur;
            int2 param_73 = int2(qB / float2(s));
            float param_74 = depth_of(param_72, param_73, ng, snap);
            bool _1653 = metres(param_74) >= far;
            bool _1683;
            if (!_1653)
            {
                bool _1661 = dot(m, m) > 16.0;
                bool _1682;
                if (_1661)
                {
                    uint param_75 = ng.cur;
                    float2 param_76 = qB;
                    float param_77 = s;
                    _1682 = length(own_at(param_75, param_76, param_77, ng, snap) - m) > ((0.25 * length(m)) + 6.0);
                }
                else
                {
                    _1682 = _1661;
                }
                _1683 = _1682;
            }
            else
            {
                _1683 = _1653;
            }
            bool otherB = _1683;
            uint param_78 = ng.cur;
            int2 param_79 = r;
            float dB0_1 = depth_of(param_78, param_79, ng, snap);
            bool _1699;
            if (otherB)
            {
                float param_80 = dB0_1;
                _1699 = metres(param_80) >= far;
            }
            else
            {
                _1699 = otherB;
            }
            if (_1699)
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
    bool _2077 = hud_fresh(param, param_1);
    bool _2083;
    if (_2077)
    {
        _2083 = (word & 4u) != 0u;
    }
    else
    {
        _2083 = _2077;
    }
    return _2083;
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
    uint _1917;
    if (((frame - (word >> 5u)) & 134217727u) <= 1u)
    {
        _1917 = word & 3u;
    }
    else
    {
        _1917 = 0u;
    }
    return _1917;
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
    bool _1984 = (flags & 16u) != 0u;
    bool _1990;
    if (_1984)
    {
        _1990 = (flags & 2u) == 0u;
    }
    else
    {
        _1990 = _1984;
    }
    bool rules = _1990;
    bool _1998;
    if (rules)
    {
        _1998 = (answer & 1u) != 0u;
    }
    else
    {
        _1998 = rules;
    }
    bool up = _1998;
    bool _2009;
    if (rules)
    {
        _2009 = ((flags & 128u) != 0u) || up;
    }
    else
    {
        _2009 = rules;
    }
    bool on = _2009;
    return uint(up) | (on ? 2u : 0u);
}

static inline __attribute__((always_inline))
float hud_map_side(thread const uint& side, thread const bool& large)
{
    if (large)
    {
        float _1939;
        if (side == 0u)
        {
            _1939 = 94.0;
        }
        else
        {
            float _1946;
            if (side == 1u)
            {
                _1946 = 1669.0;
            }
            else
            {
                _1946 = (side == 2u) ? 868.0 : 2075.0;
            }
            _1939 = _1946;
        }
        return _1939;
    }
    float _1961;
    if (side == 0u)
    {
        _1961 = 94.0;
    }
    else
    {
        float _1967;
        if (side == 1u)
        {
            _1967 = 1797.0;
        }
        else
        {
            _1967 = (side == 2u) ? 638.0 : 2075.0;
        }
        _1961 = _1967;
    }
    return _1961;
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
    bool _2020 = (flags & 16u) != 0u;
    bool _2026;
    if (_2020)
    {
        _2026 = (flags & 2u) == 0u;
    }
    else
    {
        _2026 = _2020;
    }
    bool _2033;
    if (_2026)
    {
        _2033 = (flags & 256u) == 0u;
    }
    else
    {
        _2033 = _2026;
    }
    bool rules = _2033;
    bool _2037 = rules && (k == 1.0);
    bool _2043;
    if (_2037)
    {
        _2043 = (answer & 2u) != 0u;
    }
    else
    {
        _2043 = _2037;
    }
    return _2043;
}

static inline __attribute__((always_inline))
bool in_compass(thread const float2& q, thread const float& k)
{
    float2 i = floor(q);
    bool _634 = i.x >= (1320.0 * k);
    bool _643;
    if (_634)
    {
        _643 = i.x < (2520.0 * k);
    }
    else
    {
        _643 = _634;
    }
    bool _652;
    if (_643)
    {
        _652 = i.y >= (30.0 * k);
    }
    else
    {
        _652 = _643;
    }
    bool _660;
    if (_652)
    {
        _660 = i.y < (170.0 * k);
    }
    else
    {
        _660 = _652;
    }
    return _660;
}

static inline __attribute__((always_inline))
bool ui_opaque_at(texture2d<float> s, sampler sSmplr, thread const float2& q, constant NgMotion& ng)
{
    int2 i = int2(floor(q - float2(0.5)));
    int2 param = i;
    bool _711 = px(s, sSmplr, param, ng).w >= 200.0;
    bool _721;
    if (!_711)
    {
        int2 param_1 = i + int2(1, 0);
        _721 = px(s, sSmplr, param_1, ng).w >= 200.0;
    }
    else
    {
        _721 = _711;
    }
    bool _731;
    if (!_721)
    {
        int2 param_2 = i + int2(0, 1);
        _731 = px(s, sSmplr, param_2, ng).w >= 200.0;
    }
    else
    {
        _731 = _721;
    }
    bool _741;
    if (!_731)
    {
        int2 param_3 = i + int2(1);
        _741 = px(s, sSmplr, param_3, ng).w >= 200.0;
    }
    else
    {
        _741 = _731;
    }
    return _741;
}

static inline __attribute__((always_inline))
bool like_near(texture2d<float> s, sampler sSmplr, thread const float4& v, thread const int2& q, thread const float& thr, constant NgMotion& ng)
{
    bool found = false;
    int _790;
    int _797;
    int _807;
    int _814;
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
                    _790 = r;
                }
                else
                {
                    if (j == 1)
                    {
                        _797 = -r;
                    }
                    else
                    {
                        _797 = 0;
                    }
                    _790 = _797;
                }
                if (j == 2)
                {
                    _807 = r;
                }
                else
                {
                    if (j == 3)
                    {
                        _814 = -r;
                    }
                    else
                    {
                        _814 = 0;
                    }
                    _807 = _814;
                }
                d = int2(_790, _807);
            }
        }
        int2 param = q + d;
        float4 w = px(s, sSmplr, param, ng);
        float4 param_1 = w;
        float4 param_2 = v;
        float3 param_3 = ad3(param_1, param_2);
        bool _837 = mx3(param_3) <= thr;
        bool _848;
        if (_837)
        {
            _848 = abs(w.w - v.w) <= 10.0;
        }
        else
        {
            _848 = _837;
        }
        found = _848;
    }
    return found;
}

static inline __attribute__((always_inline))
bool on_compass_line(thread const float2& q, thread const float& k)
{
    float2 i = floor(q);
    bool _670 = i.y >= (64.0 * k);
    bool _679;
    if (_670)
    {
        _679 = i.y < (78.0 * k);
    }
    else
    {
        _679 = _670;
    }
    bool _688;
    if (_679)
    {
        _688 = i.x >= (1340.0 * k);
    }
    else
    {
        _688 = _679;
    }
    bool _697;
    if (_688)
    {
        _697 = i.x < (2500.0 * k);
    }
    else
    {
        _697 = _688;
    }
    return _697;
}

static inline __attribute__((always_inline))
bool off_level(thread const float& a)
{
    bool _409 = a > 2.0;
    bool _416;
    if (_409)
    {
        _416 = abs(a - 85.0) > 2.0;
    }
    else
    {
        _416 = _409;
    }
    bool _423;
    if (_416)
    {
        _423 = abs(a - 170.0) > 2.0;
    }
    else
    {
        _423 = _416;
    }
    return _423;
}

static inline __attribute__((always_inline))
bool tch(thread const float& a)
{
    bool _388 = a > 0.5;
    bool _396;
    if (_388)
    {
        _396 = abs(a - 85.0) > 0.5;
    }
    else
    {
        _396 = _388;
    }
    bool _404;
    if (_396)
    {
        _404 = abs(a - 170.0) > 0.5;
    }
    else
    {
        _404 = _396;
    }
    return _404;
}

static inline __attribute__((always_inline))
bool touched_at(texture2d<float> s, sampler sSmplr, thread const float2& q, constant NgMotion& ng)
{
    int2 i = int2(floor(q - float2(0.5)));
    bool t = false;
    for (int k = 0; k < 4; k++)
    {
        bool _460;
        if (!t)
        {
            int2 param = i + int2(k & 1, k >> 1);
            float param_1 = px(s, sSmplr, param, ng).w;
            _460 = tch(param_1);
        }
        else
        {
            _460 = t;
        }
        t = _460;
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
    bool _483 = b.w >= 215.0;
    bool _495;
    if (_483)
    {
        float4 param_2 = a;
        float4 param_3 = b;
        float3 param_4 = ad3(param_2, param_3);
        _495 = mx3(param_4) < 64.0;
    }
    else
    {
        _495 = _483;
    }
    return _495;
}

static inline __attribute__((always_inline))
bool ui_at(texture2d<float> own, sampler ownSmplr, texture2d<float> other, sampler otherSmplr, thread const float2& q, constant NgMotion& ng)
{
    int2 i = int2(floor(q - float2(0.5)));
    int2 param = i;
    bool _506 = ui_px(own, ownSmplr, other, otherSmplr, param, ng);
    bool _515;
    if (!_506)
    {
        int2 param_1 = i + int2(1, 0);
        _515 = ui_px(own, ownSmplr, other, otherSmplr, param_1, ng);
    }
    else
    {
        _515 = _506;
    }
    bool _524;
    if (!_515)
    {
        int2 param_2 = i + int2(0, 1);
        _524 = ui_px(own, ownSmplr, other, otherSmplr, param_2, ng);
    }
    else
    {
        _524 = _515;
    }
    bool _533;
    if (!_524)
    {
        int2 param_3 = i + int2(1);
        _533 = ui_px(own, ownSmplr, other, otherSmplr, param_3, ng);
    }
    else
    {
        _533 = _524;
    }
    return _533;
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
    bool _3287 = uim(param, param_1, uibuf);
    uint param_2 = base;
    int2 param_3 = i + int2(1, 0);
    bool _3293 = uim(param_2, param_3, uibuf);
    uint param_4 = base;
    int2 param_5 = i + int2(0, 1);
    bool _3299 = uim(param_4, param_5, uibuf);
    uint param_6 = base;
    int2 param_7 = i + int2(1);
    bool _3305 = uim(param_6, param_7, uibuf);
    return any(bool4(_3287, _3293, _3299, _3305));
}

static inline __attribute__((always_inline))
bool drive_hold(thread const bool& always, thread const uint& frame, thread const uint& word)
{
    bool _2096;
    if (!always)
    {
        _2096 = (word >> uint(8)) != (frame & 16777215u);
    }
    else
    {
        _2096 = always;
    }
    bool _2104;
    if (!_2096)
    {
        _2104 = (word & 63u) != 0u;
    }
    else
    {
        _2104 = _2096;
    }
    return _2104;
}

static inline __attribute__((always_inline))
int2 car_texel(thread float& depth, constant NgMotion& ng, const device NgSnap& snap)
{
    int y = int(float(ng.render_size.y) * 0.62000000476837158203125);
    int2 at = int2(int(float(ng.render_size.x) * 0.439999997615814208984375), y);
    depth = -1.0;
    for (int j = 0; j < 5; j++)
    {
        int2 q = int2(int(float(ng.render_size.x) * (0.439999997615814208984375 + (0.02999999932944774627685546875 * float(j)))), y);
        uint param = ng.cur;
        int2 param_1 = q;
        float d = depth_of(param, param_1, ng, snap);
        if (d > depth)
        {
            depth = d;
            at = q;
        }
    }
    return at;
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
    bool _2286 = g.x > share;
    bool _2292;
    if (_2286)
    {
        _2292 = g.y < 64.0;
    }
    else
    {
        _2292 = _2286;
    }
    return _2292;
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
    bool _2341 = (16.0 * dot(mq, mq)) < dot(m, m);
    bool _2348;
    if (_2341)
    {
        _2348 = d >= (0.5 * car_depth);
    }
    else
    {
        _2348 = _2341;
    }
    bool _2360;
    if (_2348)
    {
        uint param_4 = ng.cur;
        int2 param_5 = r;
        _2360 = (1.5 * d) >= depth_of(param_4, param_5, ng, snap);
    }
    else
    {
        _2360 = _2348;
    }
    return _2360;
}

static inline __attribute__((always_inline))
bool under_car(thread const float2& q, thread const float2& m, thread const int2& r, thread const float& s, thread const float2& size, thread const float& car_depth, constant NgMotion& ng, const device NgSnap& snap)
{
    float2 param = q;
    float2 param_1 = m;
    int2 param_2 = r;
    float param_3 = s;
    float param_4 = car_depth;
    bool _2373 = car_at(param, param_1, param_2, param_3, param_4, ng, snap);
    bool _2397;
    if (!_2373)
    {
        float2 param_5 = q + (fast::normalize(m) * ((200.0 * size.y) / 2160.0));
        float2 param_6 = m;
        int2 param_7 = r;
        float param_8 = s;
        float param_9 = car_depth;
        _2397 = car_at(param_5, param_6, param_7, param_8, param_9, ng, snap);
    }
    else
    {
        _2397 = _2373;
    }
    return _2397;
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
    bool _2415 = false && travel;
    bool _2427;
    if (_2415)
    {
        uint param = ng.cur;
        int2 param_1 = r;
        _2427 = depth_of(param, param_1, ng, snap) >= (0.5 * car_depth);
    }
    else
    {
        _2427 = _2415;
    }
    bool contact = _2427;
    bool _2431 = dot(m, m) > 4.0;
    bool _2448;
    if (_2431)
    {
        bool _2436 = visA && visB;
        bool _2447;
        if (!_2436)
        {
            bool _2446;
            if (travel)
            {
                _2446 = visA || visB;
            }
            else
            {
                _2446 = travel;
            }
            _2447 = _2446;
        }
        else
        {
            _2447 = _2436;
        }
        _2448 = _2447;
    }
    else
    {
        _2448 = _2431;
    }
    if (_2448)
    {
        float4 lone = select(cB, cA, bool4(visA));
        float _2462;
        if (visA && visB)
        {
            float4 param_2 = cA;
            float4 param_3 = cB;
            float3 param_4 = ad3(param_2, param_3);
            _2462 = mx3(param_4);
        }
        else
        {
            float4 param_5 = lone;
            float4 param_6 = pa;
            float3 param_7 = ad3(param_5, param_6);
            float4 param_8 = lone;
            float4 param_9 = pb;
            float3 param_10 = ad3(param_8, param_9);
            _2462 = fast::min(mx3(param_7), mx3(param_10));
        }
        float err = _2462;
        float4 param_11 = pa;
        float4 param_12 = pb;
        float3 param_13 = ad3(param_11, param_12);
        float still = mx3(param_13);
        float relax = fast::min(30.0, fast::max(0.0, (0.5 * length(m)) - 6.0));
        float base = fast::min(71.0, fast::max(25.0, 0.75 * still));
        float _2516;
        if (visA && visB)
        {
            _2516 = fast::min(71.0, fast::max(25.0, 0.75 * still) + relax);
        }
        else
        {
            _2516 = base;
        }
        float tol = _2516;
        bool _2530 = still < 24.0;
        bool _2548;
        if (!_2530)
        {
            bool _2540;
            if (true)
            {
                _2540 = !(visA && visB);
            }
            else
            {
                _2540 = true;
            }
            bool _2547;
            if (_2540)
            {
                _2547 = err > (2.0 * still);
            }
            else
            {
                _2547 = _2540;
            }
            _2548 = _2547;
        }
        else
        {
            _2548 = _2530;
        }
        bool put = _2548;
        hold = ((err > tol) && (err > still)) && put;
        if (hold && true)
        {
            bool _2565;
            if (visA && visB)
            {
                float4 param_14 = cA;
                float4 param_15 = cB;
                _2565 = darker(param_14, param_15);
            }
            else
            {
                float4 param_16 = lone;
                float4 param_17 = pa;
                bool _2578 = darker(param_16, param_17);
                bool _2586;
                if (_2578)
                {
                    float4 param_18 = lone;
                    float4 param_19 = pb;
                    _2586 = darker(param_18, param_19);
                }
                else
                {
                    _2586 = _2578;
                }
                _2565 = _2586;
            }
            hold = _2565;
        }
        if ((((((!hold) && travel) && visA) && visB) && true) && (!contact))
        {
            float2 param_20 = qA;
            float2 param_21 = size;
            sqA = mean4(older, olderSmplr, param_20, param_21);
            float2 param_22 = qB;
            float2 param_23 = size;
            sqB = mean4(newer, newerSmplr, param_22, param_23);
            sampled = true;
            float4 param_24 = sqA;
            float4 param_25 = sqB;
            float3 param_26 = ad3(param_24, param_25);
            bool _2620 = (63.75 * mx3(param_26)) > 16.0;
            bool _2628;
            if (_2620)
            {
                float4 param_27 = sqA;
                float4 param_28 = sqB;
                _2628 = darker(param_27, param_28);
            }
            else
            {
                _2628 = _2620;
            }
            may = _2628;
        }
        if (((!hold) && travel) && may)
        {
            float2 param_29 = c;
            float2 param_30 = size;
            bA = mean4(older, olderSmplr, param_29, param_30);
            float2 param_31 = c;
            float2 param_32 = size;
            bB = mean4(newer, newerSmplr, param_31, param_32);
            means = true;
            float4 param_33 = bA;
            float4 param_34 = bB;
            float3 param_35 = ad3(param_33, param_34);
            float sb = 63.75 * mx3(param_35);
            bool _2663;
            if (true)
            {
                _2663 = !(visA && visB);
            }
            else
            {
                _2663 = true;
            }
            bool loneMeans = _2663;
            if ((sb < 24.0) || loneMeans)
            {
                float4 _2672;
                if (sampled)
                {
                    _2672 = sqA;
                }
                else
                {
                    float4 _2678;
                    if (visA)
                    {
                        float2 param_36 = qA;
                        float2 param_37 = size;
                        _2678 = mean4(older, olderSmplr, param_36, param_37);
                    }
                    else
                    {
                        _2678 = float4(0.0);
                    }
                    _2672 = _2678;
                }
                float4 bqA = _2672;
                float4 _2691;
                if (sampled)
                {
                    _2691 = sqB;
                }
                else
                {
                    float4 _2697;
                    if (visB)
                    {
                        float2 param_38 = qB;
                        float2 param_39 = size;
                        _2697 = mean4(newer, newerSmplr, param_38, param_39);
                    }
                    else
                    {
                        _2697 = float4(0.0);
                    }
                    _2691 = _2697;
                }
                float4 bqB = _2691;
                float4 bL = select(bqB, bqA, bool4(visA));
                float _2718;
                if (visA && visB)
                {
                    float4 param_40 = bqA;
                    float4 param_41 = bqB;
                    float3 param_42 = ad3(param_40, param_41);
                    _2718 = mx3(param_42);
                }
                else
                {
                    float4 param_43 = bL;
                    float4 param_44 = bA;
                    float3 param_45 = ad3(param_43, param_44);
                    float4 param_46 = bL;
                    float4 param_47 = bB;
                    float3 param_48 = ad3(param_46, param_47);
                    _2718 = fast::min(mx3(param_45), mx3(param_48));
                }
                float eb = _2718;
                bool _2751 = (63.75 * eb) > fast::min(71.0, fast::max(16.0, 0.75 * sb));
                bool _2765;
                if (_2751)
                {
                    bool _2755 = sb < 24.0;
                    bool _2764;
                    if (!_2755)
                    {
                        _2764 = (63.75 * eb) > (2.0 * sb);
                    }
                    else
                    {
                        _2764 = _2755;
                    }
                    _2765 = _2764;
                }
                else
                {
                    _2765 = _2751;
                }
                hold = _2765;
                if (hold && true)
                {
                    bool _2773;
                    if (visA && visB)
                    {
                        float4 param_49 = bqA;
                        float4 param_50 = bqB;
                        _2773 = darker(param_49, param_50);
                    }
                    else
                    {
                        float4 param_51 = bL;
                        float4 param_52 = bA;
                        bool _2786 = darker(param_51, param_52);
                        bool _2794;
                        if (_2786)
                        {
                            float4 param_53 = bL;
                            float4 param_54 = bB;
                            _2794 = darker(param_53, param_54);
                        }
                        else
                        {
                            _2794 = _2786;
                        }
                        _2773 = _2794;
                    }
                    hold = _2773;
                }
                bool _2802 = ((!hold) && contact) && (sb < 24.0);
                bool _2810;
                if (_2802)
                {
                    float4 param_55 = bA;
                    float4 param_56 = bB;
                    _2810 = dim_still(param_55, param_56);
                }
                else
                {
                    _2810 = _2802;
                }
                if (_2810)
                {
                    bool _2816;
                    if (visA && visB)
                    {
                        float4 param_57 = bqA;
                        float4 param_58 = bqB;
                        float param_59 = 0.25;
                        _2816 = dim_darker(param_57, param_58, param_59);
                    }
                    else
                    {
                        bool _2827;
                        if (visA)
                        {
                            float4 param_60 = bL;
                            float4 param_61 = bA;
                            float param_62 = 0.25;
                            bool _2835 = dim_darker(param_60, param_61, param_62);
                            bool _2844;
                            if (_2835)
                            {
                                float4 param_63 = bL;
                                float4 param_64 = bB;
                                float param_65 = 0.25;
                                _2844 = dim_darker(param_63, param_64, param_65);
                            }
                            else
                            {
                                _2844 = _2835;
                            }
                            _2827 = _2844;
                        }
                        else
                        {
                            float4 param_66 = bA;
                            float4 param_67 = bL;
                            float param_68 = 0.25;
                            bool _2851 = dim_darker(param_66, param_67, param_68);
                            bool _2860;
                            if (_2851)
                            {
                                float4 param_69 = bB;
                                float4 param_70 = bL;
                                float param_71 = 0.25;
                                _2860 = dim_darker(param_69, param_70, param_71);
                            }
                            else
                            {
                                _2860 = _2851;
                            }
                            _2827 = _2860;
                        }
                        _2816 = _2827;
                    }
                    if (_2816)
                    {
                        float2 param_72 = qA;
                        float2 param_73 = m;
                        int2 param_74 = r;
                        float param_75 = s;
                        float2 param_76 = size;
                        float param_77 = car_depth;
                        hold = under_car(param_72, param_73, param_74, param_75, param_76, param_77, ng, snap);
                    }
                    else
                    {
                        bool _2880 = !visA;
                        bool _2889;
                        if (_2880)
                        {
                            float4 param_78 = bA;
                            float4 param_79 = bL;
                            float param_80 = 0.125;
                            _2889 = dim_darker(param_78, param_79, param_80);
                        }
                        else
                        {
                            _2889 = _2880;
                        }
                        bool _2898;
                        if (_2889)
                        {
                            float4 param_81 = bB;
                            float4 param_82 = bL;
                            float param_83 = 0.125;
                            _2898 = dim_darker(param_81, param_82, param_83);
                        }
                        else
                        {
                            _2898 = _2889;
                        }
                        if (_2898)
                        {
                            float2 param_84 = qA;
                            float2 param_85 = m;
                            int2 param_86 = r;
                            float param_87 = s;
                            float param_88 = car_depth;
                            hold = car_at(param_84, param_85, param_86, param_87, param_88, ng, snap);
                        }
                    }
                }
            }
        }
    }
    if ((!hold) && travel)
    {
        uint param_89 = ng.cur;
        int2 param_90 = r;
        float2 m5 = motion_of(param_89, param_90, ng, snap) * s;
        float2 hA = c + (m5 * 0.5);
        float2 hB = c - (m5 * 0.5);
        bool _2959;
        if (!false)
        {
            bool _2947 = all(fast::min(hA, hB) >= float2(9.0));
            bool _2958;
            if (_2947)
            {
                _2958 = all(fast::max(hA, hB) <= (size - float2(9.0)));
            }
            else
            {
                _2958 = _2947;
            }
            _2959 = _2958;
        }
        else
        {
            _2959 = false;
        }
        bool inside = _2959;
        uint param_91 = ng.cur;
        int2 param_92 = r;
        bool _2968 = depth_of(param_91, param_92, ng, snap) >= (0.5 * car_depth);
        bool _2975;
        if (_2968)
        {
            _2975 = dot(m5, m5) > 4.0;
        }
        else
        {
            _2975 = _2968;
        }
        bool _2983;
        if (_2975)
        {
            _2983 = dot(m5, m5) < 1000000.0;
        }
        else
        {
            _2983 = _2975;
        }
        if (_2983 && inside)
        {
            if (!means)
            {
                float2 param_93 = c;
                float2 param_94 = size;
                bA = mean4(older, olderSmplr, param_93, param_94);
                float2 param_95 = c;
                float2 param_96 = size;
                bB = mean4(newer, newerSmplr, param_95, param_96);
            }
            float4 param_97 = bA;
            float4 param_98 = bB;
            float3 param_99 = ad3(param_97, param_98);
            float s6 = 63.75 * mx3(param_99);
            if (s6 < 24.0)
            {
                bool again = (sampled && all(hA == qA)) && all(hB == qB);
                float4 _3029;
                if (again)
                {
                    _3029 = sqA;
                }
                else
                {
                    float2 param_100 = hA;
                    float2 param_101 = size;
                    _3029 = mean4(older, olderSmplr, param_100, param_101);
                }
                float4 bqA_1 = _3029;
                float4 _3042;
                if (again)
                {
                    _3042 = sqB;
                }
                else
                {
                    float2 param_102 = hB;
                    float2 param_103 = size;
                    _3042 = mean4(newer, newerSmplr, param_102, param_103);
                }
                float4 bqB_1 = _3042;
                float4 param_104 = bqA_1;
                float4 param_105 = bqB_1;
                float3 param_106 = ad3(param_104, param_105);
                float4 param_107 = bqA_1;
                float4 param_108 = bA;
                float3 param_109 = ad3(param_107, param_108);
                float4 param_110 = bqB_1;
                float4 param_111 = bB;
                float3 param_112 = ad3(param_110, param_111);
                float e6 = 63.75 * fast::max(mx3(param_106), fast::min(mx3(param_109), mx3(param_112)));
                hold = e6 > fast::min(71.0, fast::max(16.0, 0.75 * s6));
                if (hold && true)
                {
                    float4 param_113 = bqA_1;
                    float4 param_114 = bqB_1;
                    bool _3092 = darker(param_113, param_114);
                    bool _3109;
                    if (!_3092)
                    {
                        float4 param_115 = bqA_1;
                        float4 param_116 = bA;
                        bool _3100 = darker(param_115, param_116);
                        bool _3108;
                        if (_3100)
                        {
                            float4 param_117 = bqB_1;
                            float4 param_118 = bB;
                            _3108 = darker(param_117, param_118);
                        }
                        else
                        {
                            _3108 = _3100;
                        }
                        _3109 = _3108;
                    }
                    else
                    {
                        _3109 = _3092;
                    }
                    hold = _3109;
                }
                bool _3113 = (!hold) && contact;
                bool _3121;
                if (_3113)
                {
                    float4 param_119 = bA;
                    float4 param_120 = bB;
                    _3121 = dim_still(param_119, param_120);
                }
                else
                {
                    _3121 = _3113;
                }
                if (_3121)
                {
                    float4 param_121 = bqA_1;
                    float4 param_122 = bqB_1;
                    float param_123 = 0.25;
                    bool _3130 = dim_darker(param_121, param_122, param_123);
                    bool _3149;
                    if (!_3130)
                    {
                        float4 param_124 = bqA_1;
                        float4 param_125 = bA;
                        float param_126 = 0.25;
                        bool _3139 = dim_darker(param_124, param_125, param_126);
                        bool _3148;
                        if (_3139)
                        {
                            float4 param_127 = bB;
                            float4 param_128 = bqB_1;
                            float param_129 = 0.25;
                            _3148 = dim_darker(param_127, param_128, param_129);
                        }
                        else
                        {
                            _3148 = _3139;
                        }
                        _3149 = _3148;
                    }
                    else
                    {
                        _3149 = _3130;
                    }
                    bool nearer = _3149;
                    float2 param_130 = hA;
                    float2 param_131 = m5;
                    int2 param_132 = r;
                    float param_133 = s;
                    float param_134 = car_depth;
                    if (car_at(param_130, param_131, param_132, param_133, param_134, ng, snap))
                    {
                        bool _3182;
                        if (!nearer)
                        {
                            float4 param_135 = bA;
                            float4 param_136 = bqB_1;
                            float param_137 = 0.125;
                            bool _3172 = dim_darker(param_135, param_136, param_137);
                            bool _3181;
                            if (_3172)
                            {
                                float4 param_138 = bB;
                                float4 param_139 = bqB_1;
                                float param_140 = 0.125;
                                _3181 = dim_darker(param_138, param_139, param_140);
                            }
                            else
                            {
                                _3181 = _3172;
                            }
                            _3182 = _3181;
                        }
                        else
                        {
                            _3182 = nearer;
                        }
                        hold = _3182;
                    }
                    else
                    {
                        if (nearer)
                        {
                            float2 param_141 = hA;
                            float2 param_142 = m5;
                            int2 param_143 = r;
                            float param_144 = s;
                            float2 param_145 = size;
                            float param_146 = car_depth;
                            hold = under_car(param_141, param_142, param_143, param_144, param_145, param_146, ng, snap);
                        }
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
    bool _2049 = (flags & 2u) != 0u;
    bool _2061;
    if (!_2049)
    {
        bool _2054 = !ten;
        bool _2060;
        if (_2054)
        {
            _2060 = (flags & 16u) != 0u;
        }
        else
        {
            _2060 = _2054;
        }
        _2061 = _2060;
    }
    else
    {
        _2061 = _2049;
    }
    bool known = _2061;
    bool _2070;
    if (!everywhere)
    {
        _2070 = open && (!known);
    }
    else
    {
        _2070 = everywhere;
    }
    return _2070;
}

static inline __attribute__((always_inline))
bool ui_edge_px(thread const int2& q, thread const float4& bq, constant NgMotion& ng, texture2d<float> older, sampler olderSmplr, texture2d<float> newer, sampler newerSmplr)
{
    float3 b0 = bq.xyz;
    bool found = false;
    for (int k = 0; k < 16; k++)
    {
        int2 at = q + (_556[k & 3] * int2(4 + (6 * (k >> 2))));
        int2 param = at;
        float4 a = px(older, olderSmplr, param, ng);
        int2 param_1 = at;
        float4 b = px(newer, newerSmplr, param_1, ng);
        bool _620;
        if (!found)
        {
            bool _589 = a.w >= 215.0;
            bool _595;
            if (_589)
            {
                _595 = b.w >= 215.0;
            }
            else
            {
                _595 = _589;
            }
            bool _607;
            if (_595)
            {
                float4 param_2 = a;
                float4 param_3 = b;
                float3 param_4 = ad3(param_2, param_3);
                _607 = mx3(param_4) < 24.0;
            }
            else
            {
                _607 = _595;
            }
            bool _619;
            if (_607)
            {
                float3 param_5 = abs(b.xyz - b0);
                _619 = mx3(param_5) > 40.0;
            }
            else
            {
                _619 = _607;
            }
            _620 = _619;
        }
        else
        {
            _620 = found;
        }
        found = _620;
    }
    return found;
}

static inline __attribute__((always_inline))
uint tile_of(thread const int2& q)
{
    bool _3312 = q.x < 0;
    bool _3319;
    if (!_3312)
    {
        _3319 = q.y < 0;
    }
    else
    {
        _3319 = _3312;
    }
    bool _3327;
    if (!_3319)
    {
        _3327 = q.x >= 3840;
    }
    else
    {
        _3327 = _3319;
    }
    bool _3335;
    if (!_3327)
    {
        _3335 = q.y >= 2160;
    }
    else
    {
        _3335 = _3327;
    }
    uint _3336;
    if (_3335)
    {
        _3336 = 4294967295u;
    }
    else
    {
        _3336 = (uint(q.y >> 5) * 120u) + uint(q.x >> 5);
    }
    return _3336;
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
    bool _3467;
    bool _3490;
    float4 _3509;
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
                _3467 = tB != T;
            }
            else
            {
                bool _3475 = tB == 4294967295u;
                bool _3483;
                if (!_3475)
                {
                    uint param_2 = tB;
                    _3483 = ui_tile_state(param_2, uibuf) != 2u;
                }
                else
                {
                    _3483 = _3475;
                }
                _3467 = _3483;
            }
            if (_3467)
            {
                continue;
            }
            if (t < 0.5)
            {
                uint param_3 = 0u;
                int2 param_4 = int2(floor(pA));
                bool _3498 = uim(param_3, param_4, uibuf);
                _3490 = _3498;
            }
            else
            {
                uint param_5 = 0u;
                int2 param_6 = iB;
                bool _3503 = uim(param_5, param_6, uibuf);
                _3490 = _3503;
            }
            if (_3490)
            {
                drawn = true;
                if (t < 0.5)
                {
                    _3509 = older.sample(olderSmplr, ((pA / k) / size), level(0.0));
                }
                else
                {
                    _3509 = newer.sample(newerSmplr, ((pB / k) / size), level(0.0));
                }
                col = _3509 * 255.0;
            }
        }
    }
    if ((!drawn) && (t >= 0.5))
    {
        bool _3547;
        if (ui_near)
        {
            uint param_7 = D;
            _3547 = ui_tile_state(param_7, uibuf) == 2u;
        }
        else
        {
            _3547 = ui_near;
        }
        gone = _3547;
    }
    else
    {
        if ((!drawn) && ui_near)
        {
            uint j_1 = 0u;
            for (;;)
            {
                bool _3562 = j_1 < 8u;
                bool _3567;
                if (_3562)
                {
                    _3567 = !gone;
                }
                else
                {
                    _3567 = _3562;
                }
                if (_3567)
                {
                    uint T_1 = uibuf.w[(1583808u + ((16320u + D) * 8u)) + j_1];
                    if (T_1 == 4294967295u)
                    {
                        break;
                    }
                    int2 param_8 = int2(floor(c4 + float2(as_type<half2>(uibuf.w[1567488u + (2u * T_1)]))));
                    uint tB_1 = tile_of(param_8);
                    bool _3597 = tB_1 != 4294967295u;
                    bool _3604;
                    if (_3597)
                    {
                        uint param_9 = tB_1;
                        _3604 = ui_tile_state(param_9, uibuf) == 2u;
                    }
                    else
                    {
                        _3604 = _3597;
                    }
                    gone = _3604;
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
            bool _1798 = length(own_at(param, param_1, param_2, ng, snap) - pt.seamM) <= ((0.25 * lm) + 6.0);
            bool _1817;
            if (_1798)
            {
                uint param_3 = ng.prev;
                float2 param_4 = pa;
                float param_5 = s;
                _1817 = length(own_at(param_3, param_4, param_5, ng, snap) - pt.seamA0) <= ((0.3499999940395355224609375 * la0) + 8.0);
            }
            else
            {
                _1817 = _1798;
            }
            bool same = _1817;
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
            float4 _1843 = o;
            float3 _1854 = fast::max(_1843.xyz + fast::clamp(acc / float3(n), float3(-12.0), float3(12.0)), float3(0.0));
            o.x = _1854.x;
            o.y = _1854.y;
            o.z = _1854.z;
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

kernel void main0(constant NgMotion& ng [[buffer(0)]], const device NgSnap& snap [[buffer(3)]], const device NgKeys& keys [[buffer(4)]], const device NgField& field [[buffer(5)]], const device NgUiBuf& uibuf [[buffer(7)]], const device NgUiState& uist [[buffer(9)]], texture2d<float> older [[texture(1)]], texture2d<float> newer [[texture(2)]], texture2d<float, access::write> dst [[texture(6)]], sampler olderSmplr [[sampler(1)]], sampler newerSmplr [[sampler(2)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (any(p >= ng.display_size))
    {
        return;
    }
    float t = ng.t;
    int2 param = p;
    float param_1 = t;
    bool _3687 = scene_frame(param, param_1, older, olderSmplr, newer, newerSmplr, dst);
    if (_3687)
    {
        return;
    }
    bool _3698;
    if (false)
    {
        _3698 = all(p >= int2(64));
    }
    else
    {
        _3698 = false;
    }
    bool _3707;
    if (_3698)
    {
        _3707 = all(p < int2(406, 106));
    }
    else
    {
        _3707 = _3698;
    }
    if (_3707)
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
    bool isHole = keys.k[cell] == 0u;
    uint param_4 = field.f[(cell * 2u) + 1u];
    Point pt = Point{ float2(as_type<half2>(field.f[cell * 2u])), cell_depth(param_4), short(isHole), short(false), short(false), short(false), short(false), float2(0.0), float2(0.0), float2(0.0), float2(0.0), float2(0.0) };
    if (true)
    {
        Point param_5 = pt;
        int2 param_6 = p;
        int2 param_7 = r;
        float param_8 = t;
        float param_9 = s;
        float2 param_10 = size;
        float4 param_11 = a0;
        float4 param_12 = b0;
        fill_fix(param_5, param_6, param_7, param_8, param_9, param_10, param_11, param_12, ng, snap, keys, field);
        pt = param_5;
    }
    bool hole = bool(pt.hole);
    float depth = pt.depth;
    float2 mr = pt.m;
    float2 m = mr * s;
    float2 qA = c + (m * t);
    float2 qB = c - (m * (1.0 - t));
    float2 param_13 = qA;
    float2 rqA = sharp(param_13);
    float2 param_14 = qB;
    float2 rqB = sharp(param_14);
    float4 cA = older.sample(olderSmplr, (rqA / size), level(0.0)) * 255.0;
    float4 cB = newer.sample(newerSmplr, (rqB / size), level(0.0)) * 255.0;
    float4 nr = select(b0, a0, bool4(t < 0.5));
    bool moving = dot(m, m) > 4.0;
    bool _3873 = all(qA >= float2(0.0));
    bool _3880;
    if (_3873)
    {
        _3880 = all(qA < size);
    }
    else
    {
        _3880 = _3873;
    }
    bool inA = _3880;
    float2 tolB = float2(hole ? 0.0 : 4.0);
    bool _3890 = all(qB >= (-tolB));
    bool _3899;
    if (_3890)
    {
        _3899 = all(qB < (size + tolB));
    }
    else
    {
        _3899 = _3890;
    }
    bool inB = _3899;
    bool mapLarge = ui_map_large(uist);
    bool _3910 = float(p.y) < (size.y * 0.138888895511627197265625);
    bool _3953;
    if (!_3910)
    {
        float _3918;
        if (mapLarge)
        {
            _3918 = size.x * 0.28125;
        }
        else
        {
            _3918 = size.x * 0.22135417163372039794921875;
        }
        bool _3931 = float(p.x) < _3918;
        bool _3952;
        if (_3931)
        {
            float _3938;
            if (mapLarge)
            {
                _3938 = size.y * 0.68148148059844970703125;
            }
            else
            {
                _3938 = size.y * 0.740740716457366943359375;
            }
            _3952 = float(p.y) > _3938;
        }
        else
        {
            _3952 = _3931;
        }
        _3953 = _3952;
    }
    else
    {
        _3953 = _3910;
    }
    bool nearhudBox = _3953;
    bool nearhud = nearhudBox && true;
    bool visA = inA;
    int whyA = inA ? 0 : 1;
    bool thrownA = false;
    bool thrownB = false;
    int2 ra = int2(qA / float2(s));
    if (visA && true)
    {
        uint param_15 = ng.prev;
        int2 param_16 = ra;
        float dA = depth_of(param_15, param_16, ng, snap);
        float param_17 = dA;
        float zA = metres(param_17);
        float param_18 = depth;
        float zP = metres(param_18);
        bool _3994 = zA > ((zP * 0.9700000286102294921875) - 0.0500000007450580596923828125);
        bool _4002;
        if (_3994)
        {
            _4002 = zA < ((zP * 1.2999999523162841796875) + 1.0);
        }
        else
        {
            _4002 = _3994;
        }
        visA = _4002;
        int _4004;
        if (visA)
        {
            _4004 = 0;
        }
        else
        {
            _4004 = (zA < zP) ? 2 : 3;
        }
        whyA = _4004;
        if (visA)
        {
            float dn = dA;
            int _4030;
            int _4040;
            for (int k = 0; k < 4; k++)
            {
                if (k == 0)
                {
                    _4030 = 1;
                }
                else
                {
                    _4030 = (k == 1) ? (-1) : 0;
                }
                if (k == 2)
                {
                    _4040 = 1;
                }
                else
                {
                    _4040 = (k == 3) ? (-1) : 0;
                }
                uint param_19 = ng.prev;
                int2 param_20 = ra + int2(_4030, _4040);
                dn = fast::max(dn, depth_of(param_19, param_20, ng, snap));
            }
            float param_21 = dn;
            visA = metres(param_21) > ((zP * 0.89999997615814208984375) - 0.0500000007450580596923828125);
            whyA = visA ? 0 : 4;
        }
        uint param_22 = ng.prev;
        int2 param_23 = ra;
        float2 mA = motion_of(param_22, param_23, ng, snap);
        float2 _4078;
        if (bool(pt.carried))
        {
            _4078 = pt.mA;
        }
        else
        {
            _4078 = m;
        }
        float2 mref = _4078;
        if (visA && (!nearhud))
        {
            visA = distance(mA, mref / float2(s)) <= fast::max(4.0, 0.449999988079071044921875 * length(mref / float2(s)));
            whyA = visA ? 0 : 5;
        }
        if (dot(m, m) > 16.0)
        {
            float lim = (0.3499999940395355224609375 * length(mref)) + 8.0;
            bool _4127;
            if (visA)
            {
                _4127 = !bool(pt.own);
            }
            else
            {
                _4127 = visA;
            }
            bool _4131;
            if (_4127 || bool(pt.band))
            {
                _4131 = length((mA * s) - mref) > lim;
            }
            else
            {
                _4131 = false;
            }
            bool other = _4131;
            int _4161;
            int _4172;
            for (int k_1 = 0; ((k_1 < 4) && bool(pt.band)) && (!other); k_1++)
            {
                if (k_1 == 0)
                {
                    _4161 = 2;
                }
                else
                {
                    _4161 = (k_1 == 1) ? (-2) : 0;
                }
                if (k_1 == 2)
                {
                    _4172 = 2;
                }
                else
                {
                    _4172 = (k_1 == 3) ? (-2) : 0;
                }
                uint param_24 = ng.prev;
                int2 param_25 = ra + int2(_4161, _4172);
                other = length((motion_of(param_24, param_25, ng, snap) * s) - mref) > lim;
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
    bool _4205 = true && visB;
    bool _4212;
    if (_4205)
    {
        _4212 = dot(m, m) > 16.0;
    }
    else
    {
        _4212 = _4205;
    }
    if (_4212)
    {
        uint param_26 = ng.cur;
        int2 param_27 = int2(qB / float2(s));
        float2 mB = motion_of(param_26, param_27, ng, snap) * s;
        if (length(mB - m) > ((0.25 * length(m)) + 6.0))
        {
            visB = false;
            thrownB = true;
        }
    }
    float K = size.y / 2160.0;
    bool exactKeep = false;
    bool cmpKeep = false;
    uint param_28 = 0u;
    uint param_29 = ui_hud(uist);
    uint mapRules = hud_map_rules(param_28, param_29);
    bool map_up = (mapRules & 1u) != 0u;
    bool map_on = (mapRules & 2u) != 0u;
    bool _4267;
    if (false)
    {
        _4267 = all(c >= (float2(1320.0, 30.0) * K));
    }
    else
    {
        _4267 = false;
    }
    bool _4276;
    if (_4267)
    {
        _4276 = all(c < (float2(2520.0, 170.0) * K));
    }
    else
    {
        _4276 = _4267;
    }
    bool strip = _4276;
    bool _4289;
    if (map_on)
    {
        float2 param_30 = c;
        float param_31 = 40.0;
        float param_32 = K;
        bool param_33 = mapLarge;
        bool _4288 = on_minimap(param_30, param_31, param_32, param_33);
        _4289 = _4288;
    }
    else
    {
        _4289 = map_on;
    }
    bool mapHold = _4289;
    bool _4303;
    if (map_on)
    {
        float2 param_34 = c;
        float param_35 = 110.0;
        float param_36 = K;
        bool param_37 = mapLarge;
        bool _4302 = on_minimap(param_34, param_35, param_36, param_37);
        _4303 = _4302;
    }
    else
    {
        _4303 = map_on;
    }
    bool mapRej = _4303;
    bool _4317;
    if (map_on)
    {
        float2 param_38 = c;
        float param_39 = 34.0;
        float param_40 = K;
        bool param_41 = mapLarge;
        bool _4316 = on_minimap(param_38, param_39, param_40, param_41);
        _4317 = _4316;
    }
    else
    {
        _4317 = map_on;
    }
    bool mapIn = _4317;
    uint param_42 = 0u;
    uint param_43 = ui_hud(uist);
    float param_44 = K;
    bool cmp8 = hud_compass_px(param_42, param_43, param_44);
    bool uiA = false;
    bool uiB = false;
    bool _4329 = cmp8 && moving;
    bool _4354;
    if (_4329)
    {
        bool _4340;
        if (inA)
        {
            float2 param_45 = qA;
            float param_46 = K;
            _4340 = in_compass(param_45, param_46);
        }
        else
        {
            _4340 = inA;
        }
        bool _4353;
        if (!_4340)
        {
            bool _4352;
            if (inB)
            {
                float2 param_47 = qB;
                float param_48 = K;
                _4352 = in_compass(param_47, param_48);
            }
            else
            {
                _4352 = inB;
            }
            _4353 = _4352;
        }
        else
        {
            _4353 = _4340;
        }
        _4354 = _4353;
    }
    else
    {
        _4354 = _4329;
    }
    if (_4354)
    {
        float4 param_49 = cA;
        float4 param_50 = cB;
        float3 param_51 = ad3(param_49, param_50);
        bool differ = ((mx3(param_51) > 24.0) || (!inA)) || (!inB);
        bool _4375 = differ && inA;
        bool _4383;
        if (_4375)
        {
            float2 param_52 = qA;
            float param_53 = K;
            _4383 = in_compass(param_52, param_53);
        }
        else
        {
            _4383 = _4375;
        }
        bool _4389;
        if (_4383)
        {
            float2 param_54 = qA;
            _4389 = ui_opaque_at(older, olderSmplr, param_54, ng);
        }
        else
        {
            _4389 = _4383;
        }
        bool sA = _4389;
        bool _4393 = differ && inB;
        bool _4401;
        if (_4393)
        {
            float2 param_55 = qB;
            float param_56 = K;
            _4401 = in_compass(param_55, param_56);
        }
        else
        {
            _4401 = _4393;
        }
        bool _4407;
        if (_4401)
        {
            float2 param_57 = qB;
            _4407 = ui_opaque_at(newer, newerSmplr, param_57, ng);
        }
        else
        {
            _4407 = _4401;
        }
        bool sB = _4407;
        if ((((!sA) && (!sB)) && inA) && inB)
        {
            int2 param_58 = int2(qA);
            float4 tA = float4(cA.xyz, px(older, olderSmplr, param_58, ng).w);
            int2 param_59 = int2(qB);
            float4 tB = float4(cB.xyz, px(newer, newerSmplr, param_59, ng).w);
            bool _4454;
            if (!differ)
            {
                _4454 = abs(tA.w - tB.w) > 10.0;
            }
            else
            {
                _4454 = differ;
            }
            if (_4454)
            {
                float4 param_60 = tA;
                int2 param_61 = int2(qB);
                float param_62 = 24.0;
                sA = !like_near(newer, newerSmplr, param_60, param_61, param_62, ng);
                float4 param_63 = tB;
                int2 param_64 = int2(qA);
                float param_65 = 24.0;
                sB = !like_near(older, olderSmplr, param_63, param_64, param_65, ng);
            }
        }
        float2 param_66 = c;
        float param_67 = K;
        if (!on_compass_line(param_66, param_67))
        {
            bool _4494;
            if (!sA)
            {
                bool _4493;
                if (inA)
                {
                    float2 param_68 = qA;
                    float param_69 = K;
                    _4493 = on_compass_line(param_68, param_69);
                }
                else
                {
                    _4493 = inA;
                }
                _4494 = _4493;
            }
            else
            {
                _4494 = sA;
            }
            sA = _4494;
            bool _4508;
            if (!sB)
            {
                bool _4507;
                if (inB)
                {
                    float2 param_70 = qB;
                    float param_71 = K;
                    _4507 = on_compass_line(param_70, param_71);
                }
                else
                {
                    _4507 = inB;
                }
                _4508 = _4507;
            }
            else
            {
                _4508 = sB;
            }
            sB = _4508;
        }
        visA = visA && (!sA);
        visB = visB && (!sB);
        bool _4519 = sA && sB;
        bool _4527;
        if (!_4519)
        {
            _4527 = sA && (!visB);
        }
        else
        {
            _4527 = _4519;
        }
        bool _4535;
        if (!_4527)
        {
            _4535 = sB && (!visA);
        }
        else
        {
            _4535 = _4527;
        }
        cmpKeep = _4535;
        uiA = sA;
        uiB = sB;
    }
    if (moving && false)
    {
        float4 param_72 = cA;
        float4 param_73 = cB;
        float3 param_74 = ad3(param_72, param_73);
        bool differ_1 = ((mx3(param_74) > 12.0) || (!inA)) || (!inB);
        float _4559;
        if (inB)
        {
            _4559 = cB.w;
        }
        else
        {
            _4559 = nr.w;
        }
        float refA = _4559;
        float _4570;
        if (inA)
        {
            _4570 = cA.w;
        }
        else
        {
            _4570 = nr.w;
        }
        float refB = _4570;
        bool tA_1 = false;
        bool tB_1 = false;
        bool _4588;
        if (inA)
        {
            float param_75 = cA.w;
            _4588 = off_level(param_75);
        }
        else
        {
            _4588 = inA;
        }
        bool _4596;
        if (_4588)
        {
            _4596 = (cA.w - refA) > 24.0;
        }
        else
        {
            _4596 = _4588;
        }
        if (_4596)
        {
            float2 param_76 = rqA;
            tA_1 = touched_at(older, olderSmplr, param_76, ng);
        }
        bool _4609;
        if (inB)
        {
            float param_77 = cB.w;
            _4609 = off_level(param_77);
        }
        else
        {
            _4609 = inB;
        }
        bool _4617;
        if (_4609)
        {
            _4617 = (cB.w - refB) > 24.0;
        }
        else
        {
            _4617 = _4609;
        }
        if (_4617)
        {
            float2 param_78 = rqB;
            tB_1 = touched_at(newer, newerSmplr, param_78, ng);
        }
        bool _4653;
        if (!uiA)
        {
            bool _4652;
            if (inA)
            {
                bool _4636;
                if (differ_1)
                {
                    float2 param_79 = qA;
                    _4636 = ui_at(older, olderSmplr, newer, newerSmplr, param_79, ng);
                }
                else
                {
                    _4636 = differ_1;
                }
                bool _4649;
                if (!_4636)
                {
                    bool _4642 = strip || mapRej;
                    bool _4648;
                    if (_4642)
                    {
                        _4648 = cA.w > 200.0;
                    }
                    else
                    {
                        _4648 = _4642;
                    }
                    _4649 = _4648;
                }
                else
                {
                    _4649 = _4636;
                }
                _4652 = _4649 || tA_1;
            }
            else
            {
                _4652 = inA;
            }
            _4653 = _4652;
        }
        else
        {
            _4653 = uiA;
        }
        uiA = _4653;
        bool _4684;
        if (!uiB)
        {
            bool _4683;
            if (inB)
            {
                bool _4667;
                if (differ_1)
                {
                    float2 param_80 = qB;
                    _4667 = ui_at(newer, newerSmplr, older, olderSmplr, param_80, ng);
                }
                else
                {
                    _4667 = differ_1;
                }
                bool _4680;
                if (!_4667)
                {
                    bool _4673 = strip || mapRej;
                    bool _4679;
                    if (_4673)
                    {
                        _4679 = cB.w > 200.0;
                    }
                    else
                    {
                        _4679 = _4673;
                    }
                    _4680 = _4679;
                }
                else
                {
                    _4680 = _4667;
                }
                _4683 = _4680 || tB_1;
            }
            else
            {
                _4683 = inB;
            }
            _4684 = _4683;
        }
        else
        {
            _4684 = uiB;
        }
        uiB = _4684;
        visA = visA && (!uiA);
        visB = visB && (!uiB);
    }
    bool _4716;
    if (map_up)
    {
        float2 param_81 = qA;
        float param_82 = 2.0;
        float param_83 = K;
        bool param_84 = mapLarge;
        bool _4703 = on_minimap(param_81, param_82, param_83, param_84);
        bool _4715;
        if (!_4703)
        {
            float2 param_85 = qB;
            float param_86 = 2.0;
            float param_87 = K;
            bool param_88 = mapLarge;
            bool _4714 = on_minimap(param_85, param_86, param_87, param_88);
            _4715 = _4714;
        }
        else
        {
            _4715 = _4703;
        }
        _4716 = _4715;
    }
    else
    {
        _4716 = map_up;
    }
    if (_4716)
    {
        bool _4731;
        if (inA)
        {
            float2 param_89 = qA;
            float param_90 = 2.0;
            float param_91 = K;
            bool param_92 = mapLarge;
            bool _4730 = on_minimap(param_89, param_90, param_91, param_92);
            _4731 = _4730;
        }
        else
        {
            _4731 = inA;
        }
        bool panelA = _4731;
        bool _4744;
        if (inB)
        {
            float2 param_93 = qB;
            float param_94 = 2.0;
            float param_95 = K;
            bool param_96 = mapLarge;
            bool _4743 = on_minimap(param_93, param_94, param_95, param_96);
            _4744 = _4743;
        }
        else
        {
            _4744 = inB;
        }
        bool panelB = _4744;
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
        bool _4775;
        if (inA)
        {
            uint param_97 = 0u;
            float2 param_98 = qA * k4;
            _4775 = uim_at(param_97, param_98, uibuf);
        }
        else
        {
            _4775 = inA;
        }
        bool sA_1 = _4775;
        bool _4786;
        if (inB)
        {
            uint param_99 = 0u;
            float2 param_100 = qB * k4;
            _4786 = uim_at(param_99, param_100, uibuf);
        }
        else
        {
            _4786 = inB;
        }
        bool sB_1 = _4786;
        visA = visA && (!sA_1);
        visB = visB && (!sB_1);
        bool _4797 = sA_1 && sB_1;
        bool _4805;
        if (!_4797)
        {
            _4805 = sA_1 && (!visB);
        }
        else
        {
            _4805 = _4797;
        }
        bool _4813;
        if (!_4805)
        {
            _4813 = sB_1 && (!visA);
        }
        else
        {
            _4813 = _4805;
        }
        exactKeep = _4813;
        sxA = sA_1;
        sxB = sB_1;
    }
    float _4820;
    if (visA && visB)
    {
        _4820 = float(t < 0.5);
    }
    else
    {
        float _4828;
        if (visA)
        {
            _4828 = 1.0;
        }
        else
        {
            float _4833;
            if (visB)
            {
                _4833 = 0.0;
            }
            else
            {
                float _4840;
                if (hole && inA)
                {
                    _4840 = 1.0;
                }
                else
                {
                    _4840 = 1.0 - t;
                }
                _4833 = _4840;
            }
            _4828 = _4833;
        }
        _4820 = _4828;
    }
    float wA = _4820;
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
                    uint param_101 = ng.prev;
                    int2 param_102 = ra;
                    uint param_103 = ng.cur;
                    int2 param_104 = int2(qB / float2(s));
                    wA = float(depth_of(param_101, param_102, ng, snap) <= depth_of(param_103, param_104, ng, snap));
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
        bool _4945 = all(qA >= float2(62.0));
        bool _4954;
        if (_4945)
        {
            _4954 = all(qA < float2(408.0, 108.0));
        }
        else
        {
            _4954 = _4945;
        }
        bool onA = _4954;
        bool _4958 = all(qB >= float2(62.0));
        bool _4964;
        if (_4958)
        {
            _4964 = all(qB < float2(408.0, 108.0));
        }
        else
        {
            _4964 = _4958;
        }
        bool onB = _4964;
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
    float4 _4980;
    if (keep)
    {
        _4980 = nr;
    }
    else
    {
        _4980 = mix(cB, cA, float4(wA));
    }
    float4 o = _4980;
    int rule = int(keep);
    bool _4996 = !hole;
    bool _5009;
    if (_4996)
    {
        uint param_105 = ng.cur;
        int2 param_106 = r;
        _5009 = depth > (1.25 * depth_of(param_105, param_106, ng, snap));
    }
    else
    {
        _5009 = _4996;
    }
    bool _5025;
    if (_5009)
    {
        bool _5024;
        if (!false)
        {
            uint param_107 = ng.prev;
            int2 param_108 = r;
            _5024 = depth > (1.25 * depth_of(param_107, param_108, ng, snap));
        }
        else
        {
            _5024 = false;
        }
        _5025 = _5024;
    }
    else
    {
        _5025 = _5009;
    }
    bool passing = _5025;
    bool passPan = passing && true;
    bool passHold = passPan && false;
    bool passLike = passPan && false;
    bool param_109 = true;
    uint param_110 = 0u;
    uint param_111 = uist.w[18];
    bool travel = drive_hold(param_109, param_110, param_111);
    bool tHeld = false;
    bool _5051 = ((!keep) && (!uiA)) && (!uiB);
    bool _5061;
    if (_5051)
    {
        _5061 = float(p.y) >= (300.0 * K);
    }
    else
    {
        _5061 = _5051;
    }
    bool _5073;
    if (_5061)
    {
        float2 param_112 = c;
        float param_113 = 40.0;
        float param_114 = K;
        bool param_115 = mapLarge;
        bool _5071 = on_minimap(param_112, param_113, param_114, param_115);
        _5073 = !_5071;
    }
    else
    {
        _5073 = _5061;
    }
    if (_5073 && (!passHold))
    {
        float car_depth = 0.0;
        int2 car = int2(0);
        if (travel)
        {
            float param_116;
            int2 _5085 = car_texel(param_116, ng, snap);
            car_depth = param_116;
            car = _5085;
        }
        int2 param_117 = p;
        int2 param_118 = r;
        float2 param_119 = qA;
        float2 param_120 = qB;
        float4 param_121 = cA;
        float4 param_122 = cB;
        float4 param_123 = a0;
        float4 param_124 = b0;
        bool param_125 = visA;
        bool param_126 = visB;
        float2 param_127 = m;
        float param_128 = s;
        float2 param_129 = size;
        bool param_130 = travel;
        float param_131 = car_depth;
        bool reject = held(param_117, param_118, param_119, param_120, param_121, param_122, param_123, param_124, param_125, param_126, param_127, param_128, param_129, param_130, param_131, ng, older, olderSmplr, newer, newerSmplr, snap);
        tHeld = reject && travel;
        if (reject && (!travel))
        {
            o = nr;
            rule = 1;
        }
        if (tHeld)
        {
            uint param_132 = ng.cur;
            int2 param_133 = car;
            float2 mc = motion_of(param_132, param_133, ng, snap) * s;
            o = mix(a0, b0, float4(t));
            if (dot(mc, mc) < 4096.0)
            {
                o = mix(older.sample(olderSmplr, ((c + (mc * t)) / size), level(0.0)), newer.sample(newerSmplr, ((c - (mc * (1.0 - t))) / size), level(0.0)), float4(t)) * 255.0;
            }
            rule = 10;
        }
    }
    float4 param_134 = a0;
    float4 param_135 = b0;
    float3 param_136 = ad3(param_134, param_135);
    float du = mx3(param_136);
    bool param_137 = false;
    bool param_138 = false;
    uint param_139 = 0u;
    bool param_140 = false;
    bool same = hud_same_rules(param_137, param_138, param_139, param_140);
    if ((((du < 3.0) && moving) && (!passing)) && same)
    {
        o = (a0 + b0) * 0.5;
        rule = 2;
    }
    else
    {
        if ((visA && visB) && (!tHeld))
        {
            float4 param_141 = cA;
            float4 param_142 = cB;
            float3 param_143 = ad3(param_141, param_142);
            float dw = mx3(param_143);
            float lU = dot(mix(a0, b0, float4(t)).xyz, float3(0.2989999949932098388671875, 0.58700001239776611328125, 0.114000000059604644775390625));
            float eA = abs(dot(cA.xyz, float3(0.2989999949932098388671875, 0.58700001239776611328125, 0.114000000059604644775390625)) - lU);
            float eB = abs(dot(cB.xyz, float3(0.2989999949932098388671875, 0.58700001239776611328125, 0.114000000059604644775390625)) - lU);
            bool _5246 = passPan && true;
            bool _5263;
            if (_5246)
            {
                uint param_144 = ng.prev;
                int2 param_145 = ra;
                uint param_146 = ng.prev;
                int2 param_147 = r;
                _5263 = depth_of(param_144, param_145, ng, snap) > (1.25 * depth_of(param_146, param_147, ng, snap));
            }
            else
            {
                _5263 = _5246;
            }
            bool _5284;
            if (_5263)
            {
                uint param_148 = ng.cur;
                int2 param_149 = int2(qB / float2(s));
                uint param_150 = ng.cur;
                int2 param_151 = r;
                _5284 = depth_of(param_148, param_149, ng, snap) > (1.25 * depth_of(param_150, param_151, ng, snap));
            }
            else
            {
                _5284 = _5263;
            }
            bool passEdge = _5284;
            bool _5296 = (((!keep) && (!passEdge)) && (du < 24.0)) && (dw > 20.0);
            bool _5303;
            if (_5296)
            {
                _5303 = fast::max(eA, eB) > 20.0;
            }
            else
            {
                _5303 = _5296;
            }
            bool _5315;
            if (_5303)
            {
                _5315 = fast::min(eA, eB) < (0.4000000059604644775390625 * fast::max(eA, eB));
            }
            else
            {
                _5315 = _5303;
            }
            if (_5315)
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
                    bool _5350 = (dw > 40.0) && (!keep);
                    bool _5357;
                    if (_5350)
                    {
                        _5357 = !(travel && passLike);
                    }
                    else
                    {
                        _5357 = _5350;
                    }
                    if (_5357)
                    {
                        float4 _5362;
                        if (!travel)
                        {
                            _5362 = select(cB, cA, bool4(t < 0.5));
                        }
                        else
                        {
                            float4 param_152 = cA;
                            float4 param_153 = nr;
                            float3 param_154 = ad3(param_152, param_153);
                            float4 param_155 = cB;
                            float4 param_156 = nr;
                            float3 param_157 = ad3(param_155, param_156);
                            _5362 = select(cB, cA, bool4(mx3(param_154) <= mx3(param_157)));
                        }
                        o = _5362;
                        rule = 5;
                    }
                }
            }
        }
    }
    bool _5403;
    if (map_up)
    {
        float2 param_158 = c;
        float param_159 = 0.0;
        float param_160 = K;
        bool param_161 = mapLarge;
        bool _5402 = on_minimap(param_158, param_159, param_160, param_161);
        _5403 = _5402;
    }
    else
    {
        _5403 = map_up;
    }
    if (_5403)
    {
        o = nr;
        rule = 13;
    }
    else
    {
        if (map_up && mapIn)
        {
            float4 _5416;
            if (t < 0.5)
            {
                _5416 = newer.sample(newerSmplr, ((c - m) / size), level(0.0));
            }
            else
            {
                _5416 = older.sample(olderSmplr, ((c + m) / size), level(0.0));
            }
            float4 other_1 = _5416 * 255.0;
            float4 param_162 = nr;
            float4 param_163 = other_1;
            float3 param_164 = ad3(param_162, param_163);
            bool _5443 = mx3(param_164) > 40.0;
            bool _5455;
            if (!_5443)
            {
                float4 param_165 = cA;
                float4 param_166 = cB;
                float3 param_167 = ad3(param_165, param_166);
                _5455 = mx3(param_167) > 40.0;
            }
            else
            {
                _5455 = _5443;
            }
            if (_5455)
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
                    float2 param_168 = c;
                    float param_169 = K;
                    bool _5474 = on_compass_line(param_168, param_169);
                    bool _5486;
                    if (_5474)
                    {
                        _5486 = (abs(m.y) * fast::max(t, 1.0 - t)) > 0.75;
                    }
                    else
                    {
                        _5486 = _5474;
                    }
                    if (_5486)
                    {
                        held_1 = true;
                    }
                    else
                    {
                        float2 _5493;
                        if (t < 0.5)
                        {
                            _5493 = c - m;
                        }
                        else
                        {
                            _5493 = c + m;
                        }
                        float2 qo = _5493;
                        int2 iqo = int2(qo);
                        float4 _5510;
                        if (t < 0.5)
                        {
                            int2 param_170 = iqo;
                            _5510 = float4(newer.sample(newerSmplr, (qo / size), level(0.0)).xyz * 255.0, px(newer, newerSmplr, param_170, ng).w);
                        }
                        else
                        {
                            int2 param_171 = iqo;
                            _5510 = float4(older.sample(olderSmplr, (qo / size), level(0.0)).xyz * 255.0, px(older, olderSmplr, param_171, ng).w);
                        }
                        float4 other_2 = _5510;
                        float4 param_172 = nr;
                        float4 param_173 = other_2;
                        float3 param_174 = ad3(param_172, param_173);
                        bool otherColour = mx3(param_174) > 24.0;
                        if (nr.w >= 200.0)
                        {
                            held_1 = otherColour;
                        }
                        else
                        {
                            bool _5572;
                            if (!otherColour)
                            {
                                _5572 = abs(nr.w - other_2.w) > 10.0;
                            }
                            else
                            {
                                _5572 = otherColour;
                            }
                            if (_5572)
                            {
                                bool _5577;
                                if (t < 0.5)
                                {
                                    float4 param_175 = nr;
                                    int2 param_176 = iqo;
                                    float param_177 = 24.0;
                                    _5577 = !like_near(newer, newerSmplr, param_175, param_176, param_177, ng);
                                }
                                else
                                {
                                    float4 param_178 = nr;
                                    int2 param_179 = iqo;
                                    float param_180 = 24.0;
                                    _5577 = !like_near(older, olderSmplr, param_178, param_179, param_180, ng);
                                }
                                held_1 = _5577;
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
    bool _5619 = (false && moving) && (!tHeld);
    bool _5626;
    if (_5619)
    {
        float param_181 = nr.w;
        _5626 = tch(param_181);
    }
    else
    {
        _5626 = _5619;
    }
    if ((_5626 && (!strip)) && (!mapHold))
    {
        float2 _5638;
        if (t < 0.5)
        {
            _5638 = c - m;
        }
        else
        {
            _5638 = c + m;
        }
        float2 qo_1 = _5638;
        bool _5651 = all(qo_1 >= float2(0.0));
        bool _5658;
        if (_5651)
        {
            _5658 = all(qo_1 < size);
        }
        else
        {
            _5658 = _5651;
        }
        if (_5658)
        {
            float4 _5663;
            if (t < 0.5)
            {
                _5663 = newer.sample(newerSmplr, (qo_1 / size), level(0.0));
            }
            else
            {
                _5663 = older.sample(olderSmplr, (qo_1 / size), level(0.0));
            }
            ow = _5663 * 255.0;
            float param_182 = ow.w;
            bool _5683 = !off_level(param_182);
            bool _5692;
            if (_5683)
            {
                _5692 = (nr.w - ow.w) > 40.0;
            }
            else
            {
                _5692 = _5683;
            }
            want67 = _5692;
        }
    }
    bool _5696 = strip || mapHold;
    bool _5702;
    if (_5696)
    {
        _5702 = nr.w >= 215.0;
    }
    else
    {
        _5702 = _5696;
    }
    bool stripHold = _5702;
    bool _5705 = false && moving;
    bool _5711;
    if (_5705)
    {
        _5711 = a0.w >= 215.0;
    }
    else
    {
        _5711 = _5705;
    }
    bool _5717;
    if (_5711)
    {
        _5717 = b0.w >= 215.0;
    }
    else
    {
        _5717 = _5711;
    }
    bool both8 = (_5717 && (du < 64.0)) && (!mapIn);
    bool _5726 = false && moving;
    bool _5733;
    if (_5726)
    {
        float param_183 = a0.w;
        _5733 = tch(param_183);
    }
    else
    {
        _5733 = _5726;
    }
    bool _5740;
    if (_5733)
    {
        float param_184 = b0.w;
        _5740 = tch(param_184);
    }
    else
    {
        _5740 = _5733;
    }
    bool both9 = _5740 && (!mapIn);
    bool _5753 = ((inA && inB) && (!uiA)) && (!uiB);
    bool _5762;
    if (_5753)
    {
        _5762 = fast::max(cA.w, cB.w) < 200.0;
    }
    else
    {
        _5762 = _5753;
    }
    bool world_crosses = _5762;
    bool _5765;
    if (passUI)
    {
        bool _5780;
        if (!want67)
        {
            bool _5773 = !stripHold;
            bool _5779;
            if (_5773)
            {
                _5779 = both8 || both9;
            }
            else
            {
                _5779 = _5773;
            }
            _5780 = _5779;
        }
        else
        {
            _5780 = want67;
        }
        _5765 = _5780;
    }
    else
    {
        bool _5786 = (!want67) && (!stripHold);
        bool _5803;
        if (_5786)
        {
            bool _5790;
            if (both8)
            {
                _5790 = world_crosses;
            }
            else
            {
                bool _5801;
                if (both9)
                {
                    _5801 = nr.w >= 215.0;
                }
                else
                {
                    _5801 = both9;
                }
                _5790 = _5801;
            }
            _5803 = _5790;
        }
        else
        {
            _5803 = _5786;
        }
        _5765 = _5803;
    }
    bool askEdge = _5765;
    bool _5814;
    if (askEdge)
    {
        int2 param_185 = p;
        float4 param_186 = b0;
        _5814 = ui_edge_px(param_185, param_186, ng, older, olderSmplr, newer, newerSmplr);
    }
    else
    {
        _5814 = askEdge;
    }
    bool edge = _5814;
    bool ui_done = false;
    bool _5823;
    if (want67)
    {
        _5823 = (!passUI) || edge;
    }
    else
    {
        _5823 = want67;
    }
    if (_5823)
    {
        float al = fast::clamp((nr.w - ow.w) / (255.0 - ow.w), 0.0, 1.0);
        bool _5841 = inA && (!uiA);
        bool _5849;
        if (_5841)
        {
            float param_187 = cA.w;
            _5849 = !off_level(param_187);
        }
        else
        {
            _5849 = _5841;
        }
        bool cleanA = _5849;
        bool _5854 = inB && (!uiB);
        bool _5862;
        if (_5854)
        {
            float param_188 = cB.w;
            _5862 = !off_level(param_188);
        }
        else
        {
            _5862 = _5854;
        }
        bool cleanB = _5862;
        bool _5864 = al > 0.9700000286102294921875;
        bool _5872;
        if (!_5864)
        {
            _5872 = !(cleanA || cleanB);
        }
        else
        {
            _5872 = _5864;
        }
        if (_5872)
        {
            o = nr;
            rule = 6;
        }
        else
        {
            float4 _5881;
            if (cleanA && cleanB)
            {
                _5881 = mix(cB, cA, float4(wA));
            }
            else
            {
                _5881 = select(cB, cA, bool4(cleanA));
            }
            float4 gen = _5881;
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
    bool _5970;
    if (false)
    {
        uint param_189 = nearMask;
        int2 param_190 = p4;
        bool _5969 = uim(param_189, param_190, uibuf);
        _5970 = _5969;
    }
    else
    {
        _5970 = false;
    }
    bool nearUI = _5970;
    bool drawn = false;
    bool gone = false;
    float4 drawn_c = float4(0.0);
    if (false)
    {
        float2 param_191 = c;
        float param_192 = t;
        float2 param_193 = size;
        bool param_194 = nearUI;
        float4 param_195;
        bool param_196;
        bool _5986 = ui_moved(param_191, param_192, param_193, param_194, param_195, param_196, ng, older, olderSmplr, newer, newerSmplr, uibuf);
        drawn_c = param_195;
        gone = param_196;
        drawn = _5986;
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
        float4 _6006 = o;
        float3 _6011 = mix(_6006.xyz, float3(0.0, 255.0, 255.0), float3(0.60000002384185791015625));
        o.x = _6011.x;
        o.y = _6011.y;
        o.z = _6011.z;
    }
    else
    {
        if ((false && (!gone)) && nearUI)
        {
            float4 _6026 = o;
            float3 _6030 = mix(_6026.xyz, float3(255.0, 0.0, 255.0), float3(0.60000002384185791015625));
            o.x = _6030.x;
            o.y = _6030.y;
            o.z = _6030.z;
        }
    }
    if (((((rule == 0) && (!nearhud)) && inA) && bool(pt.carried)) && hole)
    {
        float4 param_197 = o;
        Point param_198 = pt;
        float2 param_199 = qB;
        float param_200 = s;
        float2 param_201 = size;
        float4 _6061 = seam_feather(param_197, param_198, param_199, param_200, param_201, ng, older, olderSmplr, newer, newerSmplr, snap);
        o = _6061;
    }
    o /= float4(255.0);
    dst.write(o, uint2(p));
}

