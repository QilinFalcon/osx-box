// PS_Composite: the last full-screen step before the screen. Exposure, bloom, the colour tables,
// vignette and dither of the finished picture.
//
// Written from the console program, with xiaohu-launcher's replacement of the same program as the
// map of what it does (its `shaders/replace/7c649c422f6208e4.pixel.hlsl`; places in comments are the
// console's). Against the translation: the falloff of the vignette is worked out once, the depth
// is read only where a second colour table asks for it, the exposure of the older tone curve only
// on that curve's path, and one dither read serves bloom and the end.
#include "heap.h"

struct Corner {
    float4 position [[position]];
    float4 place_and_exposure [[user(texcoord0)]];
    float adapted [[user(texcoord1)]];
};

static inline float brightness(float3 colour) {
    return fma(as_type<float>(0x3d93a92au), colour.z, fma(as_type<float>(0x3e59999au), colour.x, as_type<float>(0x3f372474u) * colour.y));
}

static inline float middle(float a, float low, float high) {
    return max(min(a, low), min(max(a, low), high));
}

// 0x0470 and 0x0940: how far out of the vignette's ellipse the pixel lies.
static float falloff_at(const device float* cb, float2 uv, float scale) {
    float4 c250 = four(cb, 0x250), c270 = four(cb, 0x270), c280 = four(cb, 0x280);
    float2 d = uv - c250.xy;
    float rx = c250.z * fma(c270.y, d.y, c270.x * d.x);
    float ry = c250.w * fma(c270.w, d.y, c270.z * d.x);
    float t = max(0.0f, c280.w * fma(rx, rx, fma(ry, ry, -c280.x)));
    float f = t < 1.0f ? 1.0f - exp2(-10.0f * t) : as_type<float>(0x3f7f8034u) + (t - 1.0f > 0.0f ? exp2(10.0f * (t - 2.0f)) : 0.0f);
    return scale * f;
}

// 0x0cb8: one channel through the curve kept in a row of a texture, straight lines past its ends.
static float shaped(float x, Flat curve, FixedSampler with, float4 c530, float2 c504, float2 c540) {
    if (x < c530.x) return fma(c540.x, x - c530.x, c530.z);
    if (x > c530.y) return fma(c540.y, x - c530.y, c530.w);
    return at_its_first_level(curve, with, float2(fma(c504.x, x, c504.y), 0.5f)).x;
}

// 0x05a0: the exposure the older tone curve wants for one brightness.
struct Metering {
    bool from_rows;
    bool fixed_curve;
    float4 c3f0, c400, c420, c380;
    float c390;
    Flat curve;
    FixedSampler with;

    float of(float seen) const {
        float ev;
        if (from_rows) {
            ev = log2(c400.x / max(as_type<float>(0x358637bdu), seen));
            float along = (middle(ev, c3f0.x, c3f0.y) - c3f0.x) / (c3f0.y - c3f0.x);
            float bent = fixed_curve ? c400.z : middle(at_its_first_level(curve, with, float2(along, 0.5f)).x, c3f0.z, c3f0.w);
            ev = fma(c400.y, bent, ev);
        } else {
            ev = fma(c380.y, as_type<float>(0x3f317218u) * log2(c380.w + seen), c380.z + fma(c390, seen, -10.0f));
        }
        ev = middle(ev, c420.x, c420.y);
        return middle(c420.z + fma(c420.w * abs(ev), sign(ev), ev), c420.x, c420.y);
    }
};

fragment float4 program(Corner in [[stage_in]], constant Draw& draw [[buffer(2)]], constant Bytes* views [[buffer(0)]]) {
    const Heap heap = { views };
    const uint a = draw.words[8], b = draw.words[9];
    const FixedSampler nearest = draw.samplers[0], smooth = draw.samplers[1], smooth_too = draw.samplers[2];
    const float2 uv = in.place_and_exposure.xy;
    const float exposure = in.place_and_exposure.z;

    const device float* cb = heap.bytes(b, 0x540, 0x524);
    const float4 r510 = four(cb, 0x510);
    const bool with_tables = as_type<uint>(r510.y) != 0;

    float3 scene = sampled(heap.flat(b, 0x4c0), smooth, uv).xyz;

    // The two ramps over the picture, down and across (texels 2 and 3 of table B +0x80).
    Flat marks = heap.flat(b, 0x080);
    float4 c290 = four(cb, 0x290), c2a0 = four(cb, 0x2a0), c2b0 = four(cb, 0x2b0), c2c0 = four(cb, 0x2c0), c2d0 = four(cb, 0x2d0);
    float4 c2e0 = four(cb, 0x2e0), c2f0 = four(cb, 0x2f0), c300 = four(cb, 0x300), c310 = four(cb, 0x310);
    float c320 = one(cb, 0x320);
    float3 down = marks.view.read(uint2(2, 0)).xyz, across = marks.view.read(uint2(3, 0)).xyz;

    float y_high = saturate(saturate(c2c0.x * saturate(uv.y - c2a0.w)) - c2b0.w);
    float y_low = saturate(c290.w + saturate(c2c0.y * uv.y));
    float3 y0 = max(c320, fma(c2c0.z, down.x, c290.xyz)), y1 = max(c320, fma(c2c0.w, down.y, c2a0.xyz)), y2 = max(c320, fma(c2d0.x, down.z, c2b0.xyz));
    y1 = fma(c310.z, fma(y2 + y0, 0.5f, -y1), y1);
    float3 ya = fma(y1 - y0, y_low, y0), yb = fma(y2 - y1, y_high, y1);
    float3 ramp_down = fma(yb - ya, uv.y, ya);

    float x_high = saturate(saturate(c300.y * saturate(uv.x - c2f0.x)) - c300.x);
    float x_low = saturate(c2e0.x + saturate(c300.z * uv.x));
    float3 x0 = max(c320, fma(c300.w, across.x, c2d0.yzw)), x1 = max(c320, fma(c310.x, across.y, c2e0.yzw)), x2 = max(c320, fma(c310.y, across.z, c2f0.yzw));
    x1 = fma(c310.w, fma(x2 + x0, 0.5f, -x1), x1);
    float3 xa = fma(x1 - x0, x_low, x0), xb = fma(x2 - x1, x_high, x1);
    float3 ramp_across = fma(xb - xa, uv.x, xa);

    float3 colour = ramp_down * scene * ramp_across;

    float4 c260 = four(cb, 0x260);
    const bool has_falloff = as_type<uint>(c260.w) != 0;
    float falloff = has_falloff ? falloff_at(cb, uv, c260.w) : 0.0f;

    // 0x050: the blurred picture mixed in toward the rim.
    float4 c040 = four(cb, 0x040);
    float2 c050 = two(cb, 0x050);
    if (as_type<uint>(c050.x) != 0) {
        float3 blurred = sampled(heap.flat(b, 0x480), smooth, uv).xyz;
        colour = fma(blurred - colour, saturate(fma(saturate(falloff), c050.y, c050.x)), colour);
    }

    float scale = one(heap.bytes(a, 0x080, 0), 0);
    float3 lit = scale * colour;
    float seen = brightness(lit);
    float dark = as_type<float>(0x3d23d70au) / (as_type<float>(0x3d23d70au) + seen);
    float3 tinted = has_falloff ? fma(fma(c260.xyz, lit, -lit), falloff, lit) : lit;

    const device float* frame = heap.bytes(a, 0x0c0, 0x5f0);
    Layers noise_of = heap.layers(a, 0x2a0);
    const uint2 pixel = uint2(int2(in.position.xy)) & 63;
    const uint slice = word(frame, 0x5f0) & 31;
    float noise = fma(noise_of.view.read(pixel, slice).x, 2.0f, -1.0f);

    float3 rgb;
    if (with_tables) {
        // 0x3c0: a gain of its own for each neighbourhood, from the grid of brightness.
        float4 c3c0 = four(cb, 0x3c0);
        float gain = 1.0f;
        if (as_type<uint>(c3c0.x) != 0) {
            const float least = as_type<float>(0x322bcc77u);
            float2 ends = marks.view.read(uint2(4, 0)).yz;
            float log_seen = log2(least + seen), log_low = log2(least + ends.x), log_high = log2(least + ends.y), log_exposure = log2(exposure);
            float depth = fma((log_seen - log_low) * as_type<float>(0x3f780000u), 1.0f / max(least, log_high - log_low), as_type<float>(0x3c800000u));
            float2 cell = sampled(heap.volume(b, 0x4a0), smooth, float3(uv, depth)).xy;
            float blurred = sampled(heap.flat(b, 0x3a0), smooth, uv).x;
            float local = cell.y < as_type<float>(0x3a83126fu) ? blurred : cell.x / cell.y;
            float adapted = fma(one(cb, 0x3d0), blurred - local, local + log_exposure);
            float total = log_exposure + log_seen;
            float shifted = adapted + as_type<float>(0x401e54e3u);
            gain = exp2(fma(shifted > 0.0f ? c3c0.z : c3c0.y, shifted, fma(c3c0.w, total - adapted, as_type<float>(0xc01e54e3u) - total)));
        }

        // Bloom, read a little beside the pixel by the dither.
        float2 step = two(heap.bytes(b, 0x520, 0x040), 0x040) * c040.y;
        float noise_turned = fma(noise_of.view.read(pixel.yx, slice).x, 2.0f, -1.0f);
        float3 bloom = scale * sampled(heap.flat(b, 0x4e0), smooth_too, fma(step, float2(noise, noise_turned), uv)).xyz;
        float3 c = max(0.0f, exposure * fma(c040.x, bloom, gain * tinted));

        uint2 c524 = uint2(word(cb, 0x524), word(cb, 0x528));
        if (c524.x != 0) {
            float c520 = one(cb, 0x520);
            c = c520 * exp2(r510.w * log2(c / c520));
        }
        float4 r500 = four(cb, 0x500);
        if (as_type<uint>(r500.x) != 0) {
            const device float* far = heap.bytes(b, 0x540, 0x540);
            float4 c530 = four(far, 0x530);
            float2 c540 = two(far, 0x540);
            Flat curve = heap.flat(b, 0x2c0);
            c = float3(shaped(c.x, curve, smooth, c530, r500.yz, c540), shaped(c.y, curve, smooth, c530, r500.yz, c540), shaped(c.z, curve, smooth, c530, r500.yz, c540));
        }

        float3 graded = at_its_first_level(heap.volume(b, 0x240), smooth, fma(as_type<float>(0x3d8dda53u), log2(as_type<float>(0x3b4b7e21u) + c), as_type<float>(0x3f179ac4u))).xyz;

        // Table B +0x60: up to two more colour tables, mixed in by depth and by a mask.
        const device float* more = heap.bytes(b, 0x060, 0);
        if (as_type<int>(one(more, 0)) >= 1) {
            more = heap.bytes(b, 0x060, 0x30);
            float4 c000 = four(cb, 0x000);
            float distance = c000.z / ((c000.w + 1.0f) - at_its_first_level(heap.flat(b, 0x400), nearest, uv).x);
            const float into = as_type<float>(0x3f783e10u), first_cell = as_type<float>(0x3c783e10u);
            float3 second = at_its_first_level(heap.volume(b, 0x300), smooth, fma(into, graded, first_cell)).xyz;
            float3 mask = sampled(heap.flat(b, 0x460), smooth, uv).xyz;
            float4 m10 = four(more, 0x10), m20 = four(more, 0x20);
            float2 m30 = two(more, 0x30);
            float near = saturate((distance - m10.x) * m10.y), far = saturate(-m10.w * (distance - m10.z) + 1.0f);
            graded = fma(second - graded, saturate((distance < m10.z ? near : far) + m20.x), graded);

            float3 third = at_its_first_level(heap.volume(b, 0x0c0), smooth, fma(into, graded, first_cell)).xyz;
            near = saturate((distance - m20.y) * m20.z);
            far = saturate(-m30.x * (distance - m20.w) + 1.0f);
            float weight = saturate((distance < m20.w ? near : far) + m30.y);
            float of_the_mask = fma(as_type<float>(0x3d93dd98u), mask.z, fma(as_type<float>(0x3e59b3d0u), mask.x, as_type<float>(0x3f371759u) * mask.y));
            graded = fma((third - graded) * weight, of_the_mask, graded);
        }

        // Table B +0x3e0: the colour table of the display.
        float size = as_type<float>(c524.y);
        float3 linear = fma(as_type<float>(0x3e3851ecu), exp2(14.0f * (graded + as_type<float>(0xbed6358du))), as_type<float>(0x33d6bf95u));
        float3 place = fma((size - 1.0f) / size, fma(as_type<float>(0x3d924925u), log2(linear), as_type<float>(0x3f18579au)), 0.5f / size);
        rgb = at_its_first_level(heap.volume(b, 0x3e0), smooth, place).xyz;
    } else {
        // The older tone curve, with an exposure metered here.
        const bool from_rows = word(cb, 0x410) != 0;
        float2 weights = saturate(from_rows ? heap.row(draw.kinds_of_rows, b, 0x000, 0).xy : two(cb, 0x3e8));
        float metered = exposure;
        if ((as_type<uint>(weights.x) | as_type<uint>(weights.y)) != 0) {
            Metering metering;
            metering.from_rows = from_rows;
            metering.c3f0 = four(cb, 0x3f0);
            metering.c400 = four(cb, 0x400);
            metering.c420 = four(cb, 0x420);
            metering.fixed_curve = as_type<uint>(metering.c400.w) != 0;
            metering.c380 = from_rows ? float4(0.0f) : four(cb, 0x380);
            metering.c390 = from_rows ? 0.0f : one(cb, 0x390);
            metering.curve = heap.flat(b, 0x1c0);
            metering.with = smooth;
            float2 c434 = two(cb, 0x434);
            float around = middle(brightness(scale * sampled(heap.flat(b, 0x100), smooth, uv).xyz), c434.x, c434.y);
            float ev = fma(weights.x, metering.of(around) - in.adapted, in.adapted);
            metered = exp2(fma(weights.y, metering.of(seen) - ev, ev));
        }
        float3 p0 = heap.row(draw.kinds_of_rows, b, 0x020, 0).xyz;
        float4 p1 = heap.row(draw.kinds_of_rows, b, 0x020, 1);
        float3 x = max(0.0f, metered * tinted);
        float3 above = fma(fma(x, p0.x, p1.x), x, p1.y), below = fma(fma(x, p0.x, p0.y), x, p1.z);
        rgb = saturate(p0.z * fma(above, 1.0f / below, -p1.w));
    }

    // 0x22c: a tint toward the rim, after the tone curve.
    float4 c220 = four(cb, 0x220);
    if (as_type<uint>(c220.w) != 0) {
        float4 c210 = four(cb, 0x210), c230 = four(cb, 0x230), c240 = four(cb, 0x240);
        float2 d = uv - c210.xy;
        float rx = c210.z * fma(c230.y, d.y, c230.x * d.x), ry = c210.w * fma(c230.w, d.y, c230.z * d.x);
        float out = saturate(fma(rx, rx, fma(ry, ry, -c240.x)) * c240.w);
        float weight = c220.w * sampled(heap.flat(b, 0x0a0), smooth, float2(out, 0.5f)).w;
        const bool wide = c240.z > 1.0f;
        if (!(c240.z <= 1.0f)) rgb = rgb / (c240.z + rgb);
        float3 toward = wide ? float3(middle(c220.x, 0.0f, 0.5f), middle(c220.y, 0.0f, 0.5f), middle(c220.z, 0.0f, 0.5f)) : c220.xyz;
        rgb = fma(toward - rgb, weight, rgb);
        if (wide) rgb = c240.z * rgb / max(as_type<float>(0x358637bdu), 1.0f - rgb);
    }

    if (!with_tables) {
        const device float* screen = heap.bytes(b, 0x500, 0x030);
        float4 curve = four(screen, 0x030);
        float3 bent = fma(exp2(curve.x * log2(rgb)), curve.y, -curve.z);
        rgb = select(bent, one(screen, 0x02c) * rgb, rgb < as_type<float>(0x3b4d2e1cu));
    }

    // 0x1428: colour of the dark parts.
    float4 c450 = four(cb, 0x450), c480 = four(cb, 0x480);
    float2 c460 = two(cb, 0x460);
    float m0 = fma(as_type<float>(0x3e248e8au), rgb.z, fma(as_type<float>(0x3ea617c2u), rgb.y, as_type<float>(0x3f03d07du) * rgb.x));
    float m1 = max(0.0f, fma(as_type<float>(0x3d837b4au), rgb.z, fma(as_type<float>(0x3f2b9f56u), rgb.y, as_type<float>(0x3e87e282u) * rgb.x)));
    float m2 = max(0.0f, fma(as_type<float>(0x3f59b3d0u), rgb.z, fma(as_type<float>(0x3dff9724u), rgb.y, as_type<float>(0x3ccb295fu) * rgb.x)));
    float ratio = fma(m2 + m1, 1.0f / max(as_type<float>(0x3c23d70au), m0), 1.0f);
    float night = c450.w * (fma(ratio, as_type<float>(0x3faa3d71u), as_type<float>(0xbfd70a3du)) * m1);
    rgb = fma(fma(night, c450.xyz, -rgb), saturate(fma(dark, c460.x, c460.y)), rgb);

    // 0x48c: a picture laid over the screen.
    if (as_type<uint>(c480.w) != 0) {
        float4 c490 = four(cb, 0x490);
        float2 over = float2(fma(c480.z * (uv.x - 0.5f), 1.0f / fma(c490.z - c490.w, uv.y, c490.w), 0.5f - c480.x),
                             fma(c480.z * (uv.y - 0.5f), 1.0f / fma(c490.y - c490.x, uv.x, c490.x), 0.5f - c480.y));
        rgb = fma(c480.w, sampled(heap.flat(b, 0x420), smooth, over).xyz - rgb, rgb);
    }

    // 0x159c: dither, and the brightness beside the colour.
    float light = brightness(rgb);
    float3 grain = four(cb, 0x180).xyz;
    if (word(heap.bytes(b, 0x500, 0x00c), 0x00c) != 0) {
        rgb = fma(grain, (1.0f - sqrt(1.0f - abs(noise))) * sign(noise), rgb);
    } else {
        rgb = saturate(fma(grain, noise, rgb));
        light = saturate(light);
    }
    return float4(rgb, light);
}
