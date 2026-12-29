// The programs of `gpu_library_pipelines`: written here, in the shapes the shader converter gives.
#include <metal_stdlib>
using namespace metal;

constant uint places = 2;

kernel void numbers(device uint *numbers [[buffer(places)]], uint lane [[thread_index_in_threadgroup]]) {
    numbers[lane] = lane * 3 + 1;
}

struct Corner {
    float4 position [[position]];
    float4 colour;
};

struct CornerInBuffers {
    float2 position [[attribute(11)]];
    float4 colour [[attribute(12)]];
};

vertex Corner corner_of_buffers(CornerInBuffers corner [[stage_in]]) {
    return {float4(corner.position, 0, 1), corner.colour};
}

fragment float4 colour_of_the_corner(Corner corner [[stage_in]]) {
    return corner.colour;
}

// One triangle that covers the whole target.
static float2 covering(uint corner) {
    return float2(corner == 1 ? 3 : -1, corner == 2 ? 3 : -1);
}

using Triangle = metal::mesh<Corner, void, 3, 1, topology::triangle>;

[[mesh]] void covering_triangle(Triangle triangle, uint lane [[thread_index_in_threadgroup]]) {
    if (lane == 0) triangle.set_primitive_count(1);
    if (lane >= 3) return;
    triangle.set_index(lane, lane);
    triangle.set_vertex(lane, {float4(covering(lane), 0, 1), float4(0, 0, 1, 1)});
}

// The two stages of the converter's emulation, with its names of the constants and of the
// function that fetches a vertex.
constant bool tessellationEnabled [[function_constant(0)]];
constant int vertex_shader_output_size_fc [[function_constant(1)]];

struct Payload {
    float2 positions[3];
    int byte_count_in_the_object_stage;
};

[[visible]] float2 irconverter_stage_in_shader(uint corner);

[[object, max_total_threadgroups_per_mesh_grid(1)]] void emulated_object(object_data Payload &payload [[payload]],
                                                                         mesh_grid_properties grid) {
    for (uint corner = 0; corner < 3; corner++) payload.positions[corner] = irconverter_stage_in_shader(corner);
    payload.byte_count_in_the_object_stage = vertex_shader_output_size_fc;
    grid.set_threadgroups_per_grid(tessellationEnabled ? uint3(0) : uint3(1));
}

[[mesh]] void emulated_mesh(Triangle triangle, const object_data Payload &payload [[payload]],
                            uint lane [[thread_index_in_threadgroup]]) {
    if (lane == 0) triangle.set_primitive_count(1);
    if (lane >= 3) return;
    triangle.set_index(lane, lane);
    float4 colour = float4(payload.byte_count_in_the_object_stage, vertex_shader_output_size_fc, 0, 255) / 255;
    triangle.set_vertex(lane, {float4(payload.positions[lane], 0, 1), colour});
}
