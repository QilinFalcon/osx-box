// CS_ComputeLuminanceBilateralGrid: the brightness of the picture gathered into a grid of 36 x 23
// tiles of 64 x 64 pixels, 32 steps of brightness deep. Written from the console program (places
// in comments are its registers).
//
// A group of 8 x 8 threads takes one tile; a thread takes every eighth pixel each way and counts
// them into 32 steps of its own, two numbers of 16 bits a step. Then the thread of step `b` adds
// up step `b` of all 64 threads, in the console's order, and writes the tile's texel of that step.
//
// Against the translation: the console wave of 64 is the whole group and needs no wait; here the
// group is two SIMD groups, so the one wait the console did not need is written. A thread counts
// in memory of its own, without atomics and bounds. What does not change from pixel to pixel is
// worked out once: three texels of the small table and the six colours made of them.
#include "heap.h"

struct WrittenVolume { ulong at; texture3d<float, access::read_write> view; ulong unused; };
struct Arguments { uint words[8]; constant FixedSampler* samplers; };

enum { STEPS = 32, TILE = 64, THREADS = 64 };

kernel void program(uint3 lane [[thread_position_in_threadgroup]], uint3 tile [[threadgroup_position_in_grid]],
                    constant Arguments& arguments [[buffer(2)]], constant WrittenVolume* written [[buffer(0)]]) {
    threadgroup uint counted[THREADS * STEPS];
    constant Bytes* views = (constant Bytes*)written;
    Heap heap = {views};
    uint table = arguments.words[5];
    const device float* cb = heap.bytes(table, 0x80, 0xfc);
    const device float* exposure = heap.bytes(arguments.words[4], 0x80, 0);
    if (!cb || !exposure) return;
    Flat limits = heap.flat(table, 0x00), picture = heap.flat(table, 0x20), over = heap.flat(table, 0x40);
    FixedSampler with = arguments.samplers[0];

    const float least = as_type<float>(0x322bcc77u);
    float4 ends = limits.view.read(uint2(4, 0));
    float darkest = ends.y, brightest = ends.z;
    float log_of_darkest = log2(darkest + least);
    float one_over_range = 1.0f / max(least, log2(brightest + least) - log_of_darkest);

    // s[8:23], s[32:38], s[64:71], s[84:87], s29: two rows of three colours each way, mixed below.
    float3 low = float3(one(cb, 0x70), one(cb, 0x74), one(cb, 0x78));
    float3 c50 = float3(one(cb, 0x50), one(cb, 0x54), one(cb, 0x58)), c60 = float3(one(cb, 0x60), one(cb, 0x64), one(cb, 0x68));
    float3 c94 = float3(one(cb, 0x94), one(cb, 0x98), one(cb, 0x9c)), ca4 = float3(one(cb, 0xa4), one(cb, 0xa8), one(cb, 0xac)), cb4 = float3(one(cb, 0xb4), one(cb, 0xb8), one(cb, 0xbc));
    float floor_of_all = one(cb, 0xe0);
    float3 a = limits.view.read(uint2(2, 0)).xyz, b = limits.view.read(uint2(3, 0)).xyz;
    float3 down_first = max(floor_of_all, fma(one(cb, 0x88), a.x, c50));
    float3 down_middle = max(floor_of_all, fma(one(cb, 0x8c), a.y, c60));
    float3 down_last = max(floor_of_all, fma(one(cb, 0x90), a.z, low));
    float3 across_first = max(floor_of_all, fma(one(cb, 0xcc), b.x, c94));
    float3 across_middle = max(floor_of_all, fma(one(cb, 0xd0), b.y, ca4));
    float3 across_last = max(floor_of_all, fma(one(cb, 0xd4), b.z, cb4));
    down_middle = fma(one(cb, 0xd8), fma(down_last + down_first, 0.5f, -down_middle), down_middle);
    across_middle = fma(one(cb, 0xdc), fma(across_last + across_first, 0.5f, -across_middle), across_middle);
    float3 down_first_step = down_middle - down_first, down_last_step = down_last - down_middle;
    float3 across_first_step = across_middle - across_first, across_last_step = across_last - across_middle;

    float2 texel = float2(one(cb, 0xf0), one(cb, 0xf4));
    uint2 size = uint2(word(cb, 0xf8), word(cb, 0xfc));
    bool has_over = word(cb, 0x00) != 0, has_vignette = word(cb, 0x2c) != 0;
    float level = max(picture.least_level, 0.0f), level_over = max(over.least_level, 0.0f);
    float scale = one(exposure, 0);

    uint mine = (lane.x * 8 + lane.y) * STEPS;
    for (uint step = 0; step < STEPS; step++) counted[mine + step] = 0;

    for (uint down = 0; down < TILE; down += 8) {
        uint y = tile.y * TILE + lane.y + down;
        float middle_y = float(y) + 0.5f;
        float v = texel.y * middle_y;
        float along_down_last = saturate(saturate(one(cb, 0x80) * saturate(fma(texel.y, middle_y, -one(cb, 0x6c)))) - one(cb, 0x7c));
        float from_the_side = fma(texel.y, middle_y, -one(cb, 0x14));
        float along_down_first = saturate(one(cb, 0x5c) + saturate(one(cb, 0x84) * v));
        float3 down_low = fma(down_first_step, along_down_first, down_first);
        float3 down_high = fma(down_last_step, along_down_last, down_middle);
        float3 down_colour = fma(down_high - down_low, v, down_low);
        for (uint across = 0; across < TILE; across += 8) {
            uint x = tile.x * TILE + lane.x + across;
            if (x >= size.x || y >= size.y) continue;
            float middle_x = float(x) + 0.5f;
            float u = texel.x * middle_x;
            float along_across_last = saturate(saturate(one(cb, 0xc4) * saturate(fma(texel.x, middle_x, -one(cb, 0xb0)))) - one(cb, 0xc0));
            float along_across_first = saturate(one(cb, 0xa0) + saturate(one(cb, 0xc8) * u));
            float3 across_low = fma(across_first_step, along_across_first, across_first);
            float3 across_high = fma(across_last_step, along_across_last, across_middle);
            float3 across_colour = fma(across_high - across_low, u, across_low);
            float3 colour = down_colour * picture.view.sample(with.state, float2(u, v), ::level(level)).xyz * across_colour;
            if (has_over) {
                float shade = 0.0f;
                if (has_vignette) {
                    float d = u - one(cb, 0x10);
                    float p = one(cb, 0x1c) * fma(one(cb, 0x3c), from_the_side, one(cb, 0x38) * d);
                    float q = one(cb, 0x18) * fma(one(cb, 0x34), from_the_side, one(cb, 0x30) * d);
                    float far = max(0.0f, one(cb, 0x4c) * fma(q, q, fma(p, p, -one(cb, 0x40))));
                    if (1.0f > far) {
                        shade = 1.0f - exp2(-10.0f * far);
                    } else {
                        shade = as_type<float>(0x3f7f8034u) + (far - 1.0f > 0.0f ? exp2(10.0f * (far - 2.0f)) : 0.0f);
                    }
                    shade = one(cb, 0x2c) * shade;
                }
                float share = saturate(fma(saturate(shade), one(cb, 0x04), one(cb, 0x00)));
                float3 other = over.view.sample(with.state, float2(u, v), ::level(level_over)).xyz;
                colour = fma(other - colour, share, colour);
            }
            colour = scale * colour;
            float brightness = fma(as_type<float>(0x3d93a92au), colour.z, fma(as_type<float>(0x3e59999au), colour.x, as_type<float>(0x3f372474u) * colour.y));
            brightness = min(max(darkest, brightness), brightest);
            float along = one_over_range * (log2(least + brightness) - log_of_darkest);
            float deep = 31.0f * saturate(along);
            float wide = 512.0f * along;
            float part = fract(deep), rest = 1.0f - part;
            uint first = min(31u, uint(deep)), second = min(31u, first + 1);
            counted[mine + first] += uint(wide * rest) << 16 | (uint(512.0f * rest) & 0xffffu);
            counted[mine + second] += uint(wide * part) << 16 | (uint(512.0f * part) & 0xffffu);
        }
    }

    threadgroup_barrier(mem_flags::mem_threadgroup);

    uint step = lane.y * 8 + lane.x;
    if (step >= STEPS) return;
    float range = 1.0f / one_over_range;
    float weight = 0.0f, sum = 0.0f;
    const float part_of_512 = as_type<float>(0x3b000000u);
    for (uint row = 0; row < 8; row++) {
        for (uint column = 0; column < 8; column++) {
            uint both = counted[(column * 8 + row) * STEPS + step];
            float count = part_of_512 * float(both & 0xffffu);
            weight = fma(part_of_512, float(both & 0xffffu), weight);
            sum = fma(fma(count * log_of_darkest, one_over_range, part_of_512 * float(both >> 16)), range, sum);
        }
    }
    WrittenVolume grid = written[Heap::slot(table, 0x60)];
    grid.view.write(float4(sum, weight, sum, sum), uint3(tile.x, tile.y, step));
}
