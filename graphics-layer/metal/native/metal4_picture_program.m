#import "metal4_picture_program.h"

static NSString *const source = @"#include <metal_stdlib>\n"
                                 "using namespace metal;\n"
                                 "struct Corner { float4 position [[position]]; float2 inThePicture; };\n"
                                 "vertex Corner cornerOfThePicture(uint corner [[vertex_id]]) {\n"
                                 "    float2 at = float2((corner << 1) & 2, corner & 2);\n"
                                 "    return Corner{float4(at * float2(2, -2) + float2(-1, 1), 0, 1), at};\n"
                                 "}\n"
                                 "constant bool toPQ [[function_constant(0)]];\n"
                                 "// A layer of BT.2100 PQ shows 100 nits as the desktop's white.\n"
                                 "constant float whiteOfTheDesktop = 100.0 / 10000.0;\n"
                                 "static float3 coloursFor(float3 colour) {\n"
                                 "    if (!toPQ) return colour;\n"
                                 "    float3 light = select(pow((colour + 0.055) / 1.055, 2.4), colour / 12.92, colour <= 0.04045);\n"
                                 "    const float3x3 toBT2020 = float3x3(float3(0.6274039, 0.0690973, 0.0163914), float3(0.3292830, 0.9195404, 0.0880133),\n"
                                 "                                       float3(0.0433131, 0.0113623, 0.8955953));\n"
                                 "    float3 power = pow(saturate(toBT2020 * light) * whiteOfTheDesktop, 0.1593017578125);\n"
                                 "    return pow((0.8359375 + 18.8515625 * power) / (1 + 18.6875 * power), 78.84375);\n"
                                 "}\n"
                                 "fragment float4 texelOfThePicture(Corner corner [[stage_in]], texture2d<float> picture [[texture(0)]]) {\n"
                                 "    constexpr sampler betweenTexels(filter::linear, address::clamp_to_edge);\n"
                                 "    return float4(coloursFor(picture.sample(betweenTexels, corner.inThePicture).rgb), 1);\n"
                                 "}\n"
                                 "fragment float4 texelOfAnOverlay(Corner corner [[stage_in]], texture2d<float> overlay [[texture(0)]]) {\n"
                                 "    constexpr sampler betweenTexels(filter::linear, address::clamp_to_edge);\n"
                                 "    float4 texel = overlay.sample(betweenTexels, corner.inThePicture);\n"
                                 "    if (toPQ && texel.a > 0) texel.rgb = coloursFor(texel.rgb / texel.a) * texel.a;\n"
                                 "    return texel;\n"
                                 "}\n";

static id<MTLRenderPipelineState> _Nullable pipeline(id<MTLDevice> device, MTLPixelFormat targetFormat, SeamsColours colours, bool laidOver) {
    id<MTLLibrary> library = [device newLibraryWithSource:source options:nil error:nil];
    MTLRenderPipelineDescriptor *descriptor = [MTLRenderPipelineDescriptor new];
    descriptor.vertexFunction = [library newFunctionWithName:@"cornerOfThePicture"];
    MTLFunctionConstantValues *constants = [MTLFunctionConstantValues new];
    const bool toPQ = colours == GRAPHICS_LAYER_COLOURS_FROM_SRGB_TO_PQ;
    [constants setConstantValue:&toPQ type:MTLDataTypeBool atIndex:0];
    descriptor.fragmentFunction = [library newFunctionWithName:laidOver ? @"texelOfAnOverlay" : @"texelOfThePicture"
                                                constantValues:constants
                                                         error:nil];
    MTLRenderPipelineColorAttachmentDescriptor *colour = descriptor.colorAttachments[0];
    colour.pixelFormat = targetFormat;
    if (laidOver) {
        // The overlay's colours are multiplied by its alpha already.
        colour.blendingEnabled = YES;
        colour.sourceRGBBlendFactor = colour.sourceAlphaBlendFactor = MTLBlendFactorOne;
        colour.destinationRGBBlendFactor = colour.destinationAlphaBlendFactor = MTLBlendFactorOneMinusSourceAlpha;
    }
    if (!descriptor.vertexFunction || !descriptor.fragmentFunction) return nil;
    return [device newRenderPipelineStateWithDescriptor:descriptor error:nil];
}

id<MTLRenderPipelineState> _Nullable graphics_layer_metal4_make_picture_pipeline(id<MTLDevice> device, MTLPixelFormat targetFormat,
                                                                                SeamsColours colours) {
    return pipeline(device, targetFormat, colours, false);
}

id<MTLRenderPipelineState> _Nullable graphics_layer_metal4_make_overlay_pipeline(id<MTLDevice> device, MTLPixelFormat targetFormat,
                                                                                SeamsColours colours) {
    return pipeline(device, targetFormat, colours, true);
}
