// The function the converter writes for a vertex layout, in a library of its own.
#include <metal_stdlib>
using namespace metal;

[[visible]] float2 irconverter_stage_in_shader(uint corner) {
    return float2(corner == 1 ? 3 : -1, corner == 2 ? 3 : -1);
}
