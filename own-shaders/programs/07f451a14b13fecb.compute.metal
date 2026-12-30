// CS_ComputeMinMax: the least and the greatest depth of the shadow map, three levels down. Written
// from the console program.
//
// A thread takes a block of 4 x 4 texels with four gathers. The least of each 2 x 2 goes to the
// first level, the least of the block to the second; the first thread of every 2 x 2 threads takes
// the other three threads' results and writes the least and the greatest of 8 x 8 texels.
//
// Against the translation: the same reads and writes; the three other threads are asked by their
// lane of the SIMD group directly.
#include "heap.h"

struct Written { ulong at; texture2d<float, access::read_write> view; ulong unused; };
struct Arguments { uint words[8]; constant FixedSampler* samplers; };

static inline float least(float4 a) { return min(min(a.x, a.y), min(a.z, a.w)); }
static inline float greatest(float4 a) { return max(max(a.x, a.y), max(a.z, a.w)); }

kernel void program(uint3 lane [[thread_position_in_threadgroup]], uint3 group [[threadgroup_position_in_grid]],
                    ushort lane_of_its_simd_group [[thread_index_in_simdgroup]],
                    constant Arguments& arguments [[buffer(2)]], constant Written* written [[buffer(0)]]) {
    uint table = arguments.words[5];
    texture2d<float, access::read_write> first = written[Heap::slot(table, 0x60)].view;
    texture2d<float, access::read_write> second = written[Heap::slot(table, 0x40)].view;
    texture2d<float, access::read_write> third = written[Heap::slot(table, 0x20)].view;
    texture2d<float, access::read_write> both = written[Heap::slot(table, 0x00)].view;
    Flat depth = ((constant Flat*)written)[Heap::slot(arguments.words[4], 0x3a0)];
    sampler with = arguments.samplers[0].state;

    uint2 at = group.xy * 8 + lane.xy;
    float2 middle = float2(at) + 0.5f;
    float2 one_over_size = 1.0f / float2(float(first.get_width()), float(first.get_height()));
    float2 place = fma(middle, one_over_size, middle * one_over_size);

    float4 a = depth.view.gather(with, place, int2(-1, -1));
    float4 b = depth.view.gather(with, place, int2(1, -1));
    float4 c = depth.view.gather(with, place, int2(-1, 1));
    float4 d = depth.view.gather(with, place, int2(1, 1));
    float4 leasts = float4(least(a), least(b), least(c), least(d));
    first.write(float4(leasts.x), at * 2);
    first.write(float4(leasts.y), at * 2 + uint2(1, 0));
    first.write(float4(leasts.z), at * 2 + uint2(0, 1));
    first.write(float4(leasts.w), at * 2 + uint2(1, 1));
    float low = least(leasts);
    float high = max(max(greatest(a), greatest(b)), max(greatest(c), greatest(d)));
    second.write(float4(low), at);

    float low_beside = simd_shuffle(low, ushort(lane_of_its_simd_group ^ 1)), high_beside = simd_shuffle(high, ushort(lane_of_its_simd_group ^ 1));
    float low_below = simd_shuffle(low, ushort(lane_of_its_simd_group ^ 8)), high_below = simd_shuffle(high, ushort(lane_of_its_simd_group ^ 8));
    float low_across = simd_shuffle(low, ushort(lane_of_its_simd_group ^ 9)), high_across = simd_shuffle(high, ushort(lane_of_its_simd_group ^ 9));
    if ((lane.x | lane.y) & 1) return;
    low = min(min(low, low_beside), min(low_below, low_across));
    high = max(max(high, high_beside), max(high_below, high_across));
    both.write(float4(low, high, low, low), at / 2);
    third.write(float4(low), at / 2);
}
