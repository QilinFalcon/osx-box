// The layer's own frame between against Metal's interpolator (MTL4FXFrameInterpolator), away from the game.
//
// No recording of the game holds colour, depth and motion of two frames in a row, so the pictures are made here:
// a street cast by rays (ground, houses, thin poles with arms and signs, wires, leaves cut out of a plane, three
// cars with their own motion and shadows the motion texture knows nothing of, smoke that is in the colour only),
// painted with a real picture of the game, drawn as the game hands it over: colour at 2304 x 1296, depth and
// motion at 1344 x 756 with a jitter that changes every frame. The frame in the middle of two is drawn too, so
// every interpolator is compared with the truth and with each other.
//
//   clang -O2 -fobjc-arc -framework Foundation -framework Metal -framework MetalFX -framework ImageIO -framework CoreGraphics \
//       -I ../../graphics-layer/metal/native frames-between.m -o frames-between
//   frames-between look <picture.png> <folder>   numbers for every scene, pictures into the folder
//   frames-between time <picture.png> [count]    GPU time of each, count times (200 at most)
//   frames-between real <dump> <folder>          Metal's and ours on frames the game dumped (GRAPHICS_LAYER_BETWEEN_DUMP)
//   frames-between dump <picture.png> <folder>   the made scene in the form of such a dump, to try `real` without the game
//
// Every GPU step is one commit that is waited for with a limit; the program stops at the first error or wait
// that runs out. No loop is open-ended.
#import <Foundation/Foundation.h>
#import <ImageIO/ImageIO.h>
#import <Metal/Metal.h>
#import <MetalFX/MetalFX.h>
#import <simd/simd.h>
#import "metal4_frames_between_own.h"
#import "metal4_frames_between_flow.h"
#import "frames-between-old.h"

enum { FRAMES = 7, SLOTS = 512 };
// The sizes of depth and picture, and what the interpolators are told: of the made scene, or of a dump of the game.
static int IW = 1344, IH = 756, OW = 2304, OH = 1296;
// The engine's cameras of the picture and of the one before, where the dump has them (`memory_when_kept`).
static SeamsCameraOfTheEngine cameraNow, cameraBefore, cameraBeforeThat;
static SeamsCameraOfTheEngine cameraOfTheDump(NSDictionary *frame) {
    SeamsCameraOfTheEngine none = {.known = false};
    NSString *memory = frame[@"memory_when_kept"];
    if (![memory isKindOfClass:[NSString class]]) return none;
    int32_t slot = -1;
    NSString *frames = nil;
    for (NSString *region in [memory componentsSeparatedByString:@","]) {
        NSArray<NSString *> *parts = [region componentsSeparatedByString:@":"];
        if (parts.count != 2) continue;
        const unsigned long long at = strtoull(parts[0].UTF8String, NULL, 16);
        if (at == 0x14a210d10 && parts[1].length >= 16) {
            uint8_t bytes[4];
            for (int i = 0; i < 4; i++) bytes[i] = (uint8_t)strtoul([parts[1] substringWithRange:NSMakeRange(8 + 2 * i, 2)].UTF8String, NULL, 16);
            memcpy(&slot, bytes, 4);
        }
        if (at == 0x14a94d870) frames = parts[1];
    }
    if (slot < 0 || slot > 3 || frames.length < 2 * 0xb0 * 4) return none;
    uint8_t frameBytes[0xb0];
    for (int i = 0; i < 0xb0; i++) frameBytes[i] = (uint8_t)strtoul([frames substringWithRange:NSMakeRange(2 * (slot * 0xb0 + i), 2)].UTF8String, NULL, 16);
    return seamsCameraFrom(frameBytes);
}
static struct { float motionX, motionY, near, far, angle, seconds; uint32_t reversed, linear; MTLPixelFormat colour, depth, motion; } given = {
    1344, 756, 0.15f, 10000, 50.0f * (float)M_PI / 180, 0.04f, 1, 0, MTLPixelFormatRGBA8Unorm, MTLPixelFormatDepth32Float, MTLPixelFormatRG16Float};

typedef struct Scene {
    simd_float4 eye, eyeBefore;
    simd_float2 size, jitter;
    float time, dt, tanHalf, aspect, near, far;
    uint32_t samples, flags;
} Scene;

static NSString *const sceneSource =
    @"#include <metal_stdlib>\n"
     "using namespace metal;\n"
     "struct Scene { float4 eye, eyeBefore; float2 size, jitter; float time, dt, tanHalf, aspect, near, far; uint samples, flags; };\n"
     "#define TO_THE_SUN float3(-0.15f, 0.60f, -0.79f)\n"
     "struct V { float4 p [[position]]; };\n"
     "vertex V corner(uint i [[vertex_id]]) { V o; o.p = float4(i == 1 ? 3 : -1, i == 2 ? 3 : -1, 0.5, 1); return o; }\n"
     "constexpr sampler tex(filter::linear, mip_filter::linear, address::mirrored_repeat);\n"
     "struct Hit { float t; float3 colour; float3 velocity; float figure; };\n"
     "static float hash1(float2 p) { return fract(sin(dot(p, float2(127.1f, 311.7f))) * 43758.5453f); }\n"
     "static bool box(float3 o, float3 d, float3 a, float3 b, float most, thread float &t, thread float3 &n) {\n"
     "    float3 i = 1.0f / d, x = (a - o) * i, y = (b - o) * i, l = min(x, y), g = max(x, y);\n"
     "    float nr = max3(l.x, l.y, l.z), fr = min3(g.x, g.y, g.z);\n"
     "    if (nr > fr || nr < 1e-3f || nr >= most) return false;\n"
     "    t = nr; n = float3(l.x == nr, l.y == nr && l.x != nr, l.z == nr && l.x != nr && l.y != nr); return true;\n"
     "}\n"
     "static float3 carCentre(int i, float time) {\n"
     "    return i == 0 ? float3(1.6f, 0.75f, -14.0f - 8.0f * time) : i == 1 ? float3(-1.8f, 0.75f, -90.0f + 20.0f * time) : float3(-16.0f + 12.0f * time, 0.75f, -24.0f);\n"
     "}\n"
     "static float3 carVelocity(int i) { return i == 0 ? float3(0, 0, -8) : i == 1 ? float3(0, 0, 20) : float3(12, 0, 0); }\n"
     "static Hit cast(float3 o, float3 d, float time, float pixel, texture2d<float> pic, uint flags) {\n"
     "    d += float3(abs(d) < 1e-6f) * 1e-6f;\n"
     "    Hit h; h.t = 1e9f; h.velocity = float3(0); h.figure = 0;\n"
     "    h.colour = pic.sample(tex, float2(atan2(d.x, -d.z) * 0.6f, 0.45f - d.y * 0.9f), level(2.5f)).rgb * float3(0.75f, 0.85f, 1.0f) + float3(0.05f, 0.08f, 0.15f);\n"
     "    float t; float3 n;\n"
     "    if (d.y < -1e-5f) {\n"
     "        t = -o.y / d.y;\n"
     "        if (t < 3000.0f) {\n"
     "            float3 p = o + d * t;\n"
     "            float lod = log2(max(t * pixel * 85.0f / sqrt(max(-d.y, 0.02f)), 1.0f));\n"
     "            float3 c = pic.sample(tex, p.xz / 24.0f, level(lod)).rgb;\n"
     "            float lane = step(abs(fract(p.x / 3.5f + 0.5f) - 0.5f), 0.02f) * step(fract(p.z / 6.0f), 0.5f) * step(abs(p.x), 6.0f);\n"
     "            c = mix(c, float3(0.9f), lane * saturate(2.0f - lod));\n"
     "            for (int i = 0; i < 3; i++) {\n"
     "                float3 cc = carCentre(i, time);\n"
     "                float2 q = (p.xz - cc.xz - float2(0.5f, 0.3f)) / (i == 2 ? float2(2.6f, 1.3f) : float2(1.3f, 2.6f));\n"
     "                // Flag 256: the shadow the car's box throws under a sun (TO_THE_SUN), not a painted one.\n"
     "                float ts; float3 ns;\n"
     "                float3 reachOf = i == 2 ? float3(2.1f, 0.7f, 0.9f) : float3(0.9f, 0.7f, 2.1f);\n"
     "                if (flags & 256) c *= box(p, TO_THE_SUN, cc - reachOf, cc + reachOf, 1e9f, ts, ns) ? 0.45f : 1.0f;\n"
     "                else c *= 1.0f - 0.55f * smoothstep(1.0f, 0.6f, length(q));\n"
     "            }\n"
     "            // Shade that moves over the ground about the figure (flag 128), 2.5 m a second: the ground's motion says nothing of it.\n"
     "            if (flags & 128) {\n"
     "                float q = fract((p.x + 0.6f * p.z - 2.5f * time) / 1.6f);\n"
     "                c *= 1.0f - 0.55f * smoothstep(0.0f, 0.06f, q) * smoothstep(0.5f, 0.44f, q) * smoothstep(7.0f, 5.0f, length(p.xz - float2(-0.5f, -9.0f)));\n"
     "            }\n"
     "            h.t = t; h.colour = c;\n"
     "        }\n"
     "    }\n"
     "    for (int i = 0; i < 12; i++) {\n"
     "        float side = (i & 1) ? 1.0f : -1.0f; int j = i >> 1; float z0 = -15.0f - 42.0f * float(j);\n"
     "        float3 a = float3(side > 0 ? 13.0f : -33.0f, 0, z0 - 34.0f), b = float3(side > 0 ? 33.0f : -13.0f, 14.0f + 6.0f * float((j * 7 + i) % 4), z0);\n"
     "        if (box(o, d, a, b, h.t, t, n)) {\n"
     "            float3 p = o + d * t;\n"
     "            float2 uv = (n.x > 0.5f ? p.zy : n.y > 0.5f ? p.xz : p.xy) / 19.0f + float2(0.31f, 0.17f) * float(i);\n"
     "            h.t = t; h.colour = pic.sample(tex, uv, level(log2(max(t * pixel * 108.0f, 1.0f)))).rgb * 0.9f; h.velocity = float3(0);\n"
     "        }\n"
     "    }\n"
     "    for (int i = 0; i < 20; i++) {\n"
     "        float side = (i & 1) ? 1.0f : -1.0f, z = -6.0f - 5.5f * float(i), x = side * 5.2f;\n"
     "        float3 grey = float3(0.16f, 0.17f, 0.19f) * (0.7f + 0.6f * hash1(float2(i, 3)));\n"
     "        if (box(o, d, float3(x - 0.07f, 0, z - 0.07f), float3(x + 0.07f, 7, z + 0.07f), h.t, t, n)) { h.t = t; h.colour = grey; h.velocity = float3(0); }\n"
     "        if (box(o, d, float3(min(x, x - side * 2.2f), 6.85f, z - 0.04f), float3(max(x, x - side * 2.2f), 6.95f, z + 0.04f), h.t, t, n)) { h.t = t; h.colour = grey * 1.3f; h.velocity = float3(0); }\n"
     "        if (i % 3 == 0 && box(o, d, float3(x - 0.7f, 3.2f, z - 0.03f), float3(x + 0.7f, 4.2f, z + 0.03f), h.t, t, n)) {\n"
     "            float3 p = o + d * t;\n"
     "            h.t = t; h.colour = pic.sample(tex, p.xy * 0.08f + 0.21f * float(i), level(log2(max(t * pixel * 164.0f, 1.0f)))).rgb * 1.2f; h.velocity = float3(0);\n"
     "        }\n"
     "    }\n"
     "    for (int j = 0; j < 3; j++) {\n"
     "        float z = -28.0f - 31.0f * float(j), y = 6.4f + 0.1f * float(j);\n"
     "        if (box(o, d, float3(-5.2f, y, z - 0.015f), float3(5.2f, y + 0.03f, z + 0.015f), h.t, t, n)) { h.t = t; h.colour = float3(0.03f); h.velocity = float3(0); }\n"
     "    }\n"
     "    for (int j = 0; j < 8; j++) {\n"
     "        float side = (j & 1) ? 1.0f : -1.0f, z = -18.0f - 13.0f * float(j), xc = side * 8.5f;\n"
     "        if (box(o, d, float3(xc - 0.15f, 0, z - 0.15f), float3(xc + 0.15f, 3, z + 0.15f), h.t, t, n)) { h.t = t; h.colour = float3(0.22f, 0.15f, 0.1f); h.velocity = float3(0); }\n"
     "        t = (z - o.z) / d.z;\n"
     "        if (t > 1e-3f && t < h.t) {\n"
     "            float3 p = o + d * t;\n"
     "            float2 q = float2(p.x - xc, p.y - 5.0f) / float2(3.0f, 3.5f);\n"
     "            float2 leaf = floor(p.xy * 7.0f);\n"
     "            if (dot(q, q) < 1.0f && hash1(leaf + float(j)) < 0.62f * (1.3f - dot(q, q))) {\n"
     "                h.t = t; h.colour = mix(float3(0.06f, 0.16f, 0.04f), float3(0.32f, 0.5f, 0.14f), hash1(leaf + 3.0f)); h.velocity = float3(0);\n"
     "            }\n"
     "        }\n"
     "    }\n"
     "    for (int i = 0; i < 3; i++) {\n"
     "        float3 cc = carCentre(i, time), reach = i == 2 ? float3(2.1f, 0.7f, 0.9f) : float3(0.9f, 0.7f, 2.1f);\n"
     "        if (box(o, d, cc - reach, cc + reach, h.t, t, n)) {\n"
     "            float3 p = o + d * t - cc;\n"
     "            float2 uv = (n.x > 0.5f ? p.zy : n.y > 0.5f ? p.xz : p.xy) * 0.2f + 0.37f * float(i + 1);\n"
     "            h.t = t; h.colour = pic.sample(tex, uv, level(log2(max(t * pixel * 410.0f, 1.0f)))).rgb * (i == 0 ? float3(1.3f, 0.6f, 0.5f) : i == 1 ? float3(0.6f, 0.8f, 1.3f) : float3(1.2f, 1.1f, 0.5f)); h.velocity = carVelocity(i);\n"
     "        }\n"
     "    }\n"
     "    // A standing figure of thin parts, for the camera that goes round it (flag 8): legs, body, arms, head, a strand of hair.\n"
     "    if (flags & 8) {\n"
     "        const float3 c = float3(-0.5f, 0, -9.0f);\n"
     "        const float3 from[8] = {float3(-0.19f, 0, -0.07f), float3(0.05f, 0, -0.07f), float3(-0.2f, 0.85f, -0.1f), float3(-0.33f, 0.75f, -0.05f), float3(0.25f, 0.75f, -0.05f), float3(-0.1f, 1.5f, -0.1f), float3(-0.13f, 1.45f, 0.1f), float3(0.33f, 1.05f, -0.4f)};\n"
     "        const float3 to[8] = {float3(-0.05f, 0.85f, 0.07f), float3(0.19f, 0.85f, 0.07f), float3(0.2f, 1.45f, 0.1f), float3(-0.25f, 1.42f, 0.05f), float3(0.33f, 1.42f, 0.05f), float3(0.1f, 1.74f, 0.1f), float3(-0.11f, 1.7f, 0.12f), float3(0.36f, 1.08f, -0.05f)};\n"
     "        // It walks on the spot (flag 16): legs and arms swing 1.5 times a second, the strand of hair sways.\n"
     "        float phase = time * 9.42f, swing = (flags & 16) ? sin(phase) : 0.0f, swingSpeed = (flags & 16) ? 9.42f * cos(phase) : 0.0f;\n"
     "        float sway = (flags & 16) ? sin(2.0f * phase) : 0.0f, swaySpeed = (flags & 16) ? 18.84f * cos(2.0f * phase) : 0.0f;\n"
     "        const float3 reach[8] = {float3(0, 0, 0.25f), float3(0, 0, -0.25f), float3(0), float3(0, 0, -0.2f), float3(0, 0, 0.2f), float3(0), float3(0.02f, 0, 0), float3(0.05f, 0, 0)};\n"
     "        for (int i = 0; i < 8; i++) {\n"
     "            float3 moved = reach[i] * (i < 6 ? swing : sway), speed = reach[i] * (i < 6 ? swingSpeed : swaySpeed);\n"
     "            if (box(o, d, c + from[i] + moved, c + to[i] + moved, h.t, t, n)) {\n"
     "                float3 p = o + d * t - moved;\n"
     "                float3 tint = i < 2 ? float3(0.25f, 0.3f, 0.5f) : i < 5 ? float3(0.75f, 0.2f, 0.15f) : i == 5 ? float3(0.8f, 0.6f, 0.5f) : float3(0.1f, 0.07f, 0.05f);\n"
     "                h.t = t; h.colour = tint * (0.6f + 0.8f * pic.sample(tex, (p.xy + p.zz) * 0.9f, level(log2(max(t * pixel * 900.0f, 1.0f)))).g); h.velocity = speed; h.figure = 1;\n"
     "            }\n"
     "        }\n"
     "    }\n"
     "    return h;\n"
     "}\n"
     "static float3 smoke(float3 o, float3 d, float most, float time, float3 colour) {\n"
     "    for (int i = 0; i < 3; i++) {\n"
     "        float3 c = i == 0 ? float3(-3.0f + 2.5f * time, 1.4f, -15.0f) : i == 1 ? float3(2.8f, 1.0f + 1.5f * time, -22.0f) : float3(0.3f, 2.2f, -34.0f + 6.0f * time);\n"
     "        float3 q = o - c; float b = dot(q, d), k = b * b - dot(q, q) + 1.69f;\n"
     "        if (k <= 0) continue;\n"
     "        float s = sqrt(k);\n"
     "        if (-b - s > most || -b + s < 0) continue;\n"
     "        colour = mix(colour, float3(0.82f, 0.8f, 0.78f), 0.8f * (1.0f - exp(-2.4f * s * (k / 1.69f))));\n"
     "    }\n"
     "    return colour;\n"
     "}\n"
     "static float3 forwardOf(float yaw) { return float3(sin(yaw), 0, -cos(yaw)); }\n"
     "static float3 rightOf(float yaw) { return float3(cos(yaw), 0, sin(yaw)); }\n"
     "static float3 rayOf(float2 px, Scene s) {\n"
     "    float2 uv = px / s.size, ndc = float2(uv.x * 2 - 1, 1 - uv.y * 2);\n"
     "    return normalize(rightOf(s.eye.w) * ndc.x * s.tanHalf * s.aspect + float3(0, 1, 0) * ndc.y * s.tanHalf + forwardOf(s.eye.w));\n"
     "}\n"
     "// Where a direction from the eye of the frame before is in its picture.\n"
     "static float2 seenBefore(float3 v, Scene s) {\n"
     "    float z = max(dot(v, forwardOf(s.eyeBefore.w)), 1e-4f);\n"
     "    float2 ndc = float2(dot(v, rightOf(s.eyeBefore.w)) / (z * s.tanHalf * s.aspect), v.y / (z * s.tanHalf));\n"
     "    return float2(ndc.x * 0.5f + 0.5f, 0.5f - ndc.y * 0.5f);\n"
     "}\n"
     "fragment float4 colourOfTheScene(V i [[stage_in]], const device Scene &scene [[buffer(0)]], texture2d<float> pic [[texture(0)]]) {\n"
     "    Scene s = scene;\n"
     "    const float2 spots[4] = {float2(-0.125f, -0.375f), float2(0.375f, -0.125f), float2(-0.375f, 0.125f), float2(0.125f, 0.375f)};\n"
     "    float3 sum = float3(0);\n"
     "    for (int k = 0; k < 4; k++) {\n"
     "        float3 d = rayOf(i.p.xy + spots[k], s);\n"
     "        Hit h = cast(s.eye.xyz, d, s.time, 2 * s.tanHalf / s.size.y, pic, s.flags);\n"
     "        sum += (s.flags & 1) ? smoke(s.eye.xyz, d, h.t, s.time, h.colour) : h.colour;\n"
     "    }\n"
     "    return float4(saturate(sum * 0.25f), 1);\n"
     "}\n"
     "struct Out { float4 motion [[color(0)]]; float depth [[depth(any)]]; };\n"
     "fragment Out depthOfTheScene(V i [[stage_in]], const device Scene &scene [[buffer(0)]], texture2d<float> pic [[texture(0)]]) {\n"
     "    Scene s = scene;\n"
     "    float2 px = i.p.xy + s.jitter;\n"
     "    float3 d = rayOf(px, s);\n"
     "    Hit h = cast(s.eye.xyz, d, s.time, 2 * s.tanHalf / s.size.y, pic, s.flags);\n"
     "    float z = s.far; float2 then;\n"
     "    if (h.t > 1e8f) then = seenBefore(d, s);\n"
     "    else { z = clamp(dot(d * h.t, forwardOf(s.eye.w)), s.near, s.far); then = seenBefore(s.eye.xyz + d * h.t - h.velocity * s.dt - s.eyeBefore.xyz, s); }\n"
     "    // What a broken path for skinned things would give: the camera's motion alone for the figure (flag 32), or none (flag 64).\n"
     "    if (h.figure > 0 && (s.flags & 32)) then = seenBefore(s.eye.xyz + d * h.t - s.eyeBefore.xyz, s);\n"
     "    if (h.figure > 0 && (s.flags & 64)) then = px / s.size;\n"
     "    Out o;\n"
     "    o.motion = float4(then - px / s.size, 0, 0);\n"
     "    o.depth = (s.flags & 2) ? s.far * (z - s.near) / (z * (s.far - s.near)) : s.near * (s.far - z) / (z * (s.far - s.near));\n"
     "    return o;\n"
     "}\n"
     "fragment float4 copyOfAPicture(V i [[stage_in]], const device Scene &scene [[buffer(0)]], texture2d<float> pic [[texture(0)]]) {\n"
     "    float3 c = saturate(pic.read(uint2(i.p.xy)).rgb);\n"
     "    if (scene.flags & 4) c = mix(c * 12.92f, 1.055f * pow(c, float3(1 / 2.4f)) - 0.055f, step(float3(0.0031308f), c));\n"
     "    return float4(c, 1);\n"
     "}\n";

static id<MTLDevice> device;
static id<MTL4CommandQueue> queue;
static id<MTLResidencySet> residency;
static id<MTLTexture> colours[FRAMES], depths[FRAMES], motions[FRAMES];

static void stop(const char *why) {
    fprintf(stderr, "stopped: %s\n", why);
    exit(2);
}

static id<MTLTexture> textureOf(MTLPixelFormat format, int width, int height, MTLTextureUsage usage, bool shared) {
    MTLTextureDescriptor *descriptor = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:width height:height mipmapped:NO];
    descriptor.usage = usage;
    descriptor.storageMode = shared ? MTLStorageModeShared : MTLStorageModePrivate;
    id<MTLTexture> texture = [device newTextureWithDescriptor:descriptor];
    if (!texture) stop("no texture");
    [residency addAllocation:texture];
    return texture;
}

static id<MTL4ComputeCommandEncoder> behindABarrier(id<MTL4CommandBuffer> commandBuffer) {
    id<MTL4ComputeCommandEncoder> encoder = [commandBuffer computeCommandEncoder];
    [encoder barrierAfterQueueStages:MTLStageAll beforeStages:MTLStageAll visibilityOptions:MTL4VisibilityOptionDevice];
    return encoder;
}

// One commit, waited for at most 20 s. The time the GPU took, in ms.
static double commit(void (^encode)(id<MTL4CommandBuffer>)) {
    [residency commit];
    id<MTL4CommandAllocator> allocator = [device newCommandAllocator];
    id<MTL4CommandBuffer> commandBuffer = [device newCommandBuffer];
    [commandBuffer beginCommandBufferWithAllocator:allocator];
    encode(commandBuffer);
    [commandBuffer endCommandBuffer];
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    __block double ms = -1;
    __block bool failed = false;
    MTL4CommitOptions *options = [MTL4CommitOptions new];
    [options addFeedbackHandler:^(id<MTL4CommitFeedback> feedback) {
        (void)allocator;
        if (feedback.error) {
            failed = true;
            fprintf(stderr, "GPU error: %s\n", feedback.error.localizedDescription.UTF8String);
        }
        ms = (feedback.GPUEndTime - feedback.GPUStartTime) * 1e3;
        dispatch_semaphore_signal(done);
    }];
    const id<MTL4CommandBuffer> list[1] = {commandBuffer};
    [queue commit:list count:1 options:options];
    if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, (int64_t)20e9))) stop("a commit was not done in 20 s");
    if (failed) stop("a commit failed");
    return ms;
}

static void copyWhole(id<MTL4ComputeCommandEncoder> encoder, id<MTLTexture> from, id<MTLTexture> to) {
    [encoder copyFromTexture:from sourceSlice:0 sourceLevel:0 toTexture:to destinationSlice:0 destinationLevel:0 sliceCount:1 levelCount:1];
}

// The real picture as a texture with all its levels, 2048 x 1024.
static id<MTLTexture> pictureFrom(const char *path) {
    enum { W = 2048, H = 1024 };
    uint8_t *bytes = calloc(W * H, 4);
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef context = CGBitmapContextCreate(bytes, W, H, 8, W * 4, space, (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
    CGImageSourceRef source = CGImageSourceCreateWithURL((__bridge CFURLRef)[NSURL fileURLWithPath:@(path)], NULL);
    CGImageRef image = source ? CGImageSourceCreateImageAtIndex(source, 0, NULL) : NULL;
    if (!image) stop("the picture is not read");
    CGContextSetInterpolationQuality(context, kCGInterpolationHigh);
    CGContextDrawImage(context, CGRectMake(0, 0, W, H), image);
    MTLTextureDescriptor *descriptor = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm width:W height:H mipmapped:YES];
    descriptor.usage = MTLTextureUsageShaderRead;
    descriptor.storageMode = MTLStorageModeShared;
    id<MTLTexture> texture = [device newTextureWithDescriptor:descriptor];
    [residency addAllocation:texture];
    int width = W, height = H;
    for (NSUInteger level = 0; level < texture.mipmapLevelCount; level++) {
        [texture replaceRegion:MTLRegionMake2D(0, 0, width, height) mipmapLevel:level withBytes:bytes bytesPerRow:width * 4];
        int nextWidth = width > 1 ? width / 2 : 1, nextHeight = height > 1 ? height / 2 : 1;
        for (int y = 0; y < nextHeight; y++) {
            for (int x = 0; x < nextWidth; x++) {
                for (int c = 0; c < 4; c++) {
                    int x1 = x * 2 + 1 < width ? x * 2 + 1 : x * 2, y1 = y * 2 + 1 < height ? y * 2 + 1 : y * 2;
                    int sum = bytes[(y * 2 * width + x * 2) * 4 + c] + bytes[(y * 2 * width + x1) * 4 + c] + bytes[(y1 * width + x * 2) * 4 + c] + bytes[(y1 * width + x1) * 4 + c];
                    bytes[(y * nextWidth + x) * 4 + c] = (uint8_t)((sum + 2) / 4);
                }
            }
        }
        width = nextWidth;
        height = nextHeight;
    }
    CGImageRelease(image);
    CFRelease(source);
    CGContextRelease(context);
    CGColorSpaceRelease(space);
    free(bytes);
    return texture;
}

static void savePNG(NSString *path, const uint8_t *rgba, int width, int height) {
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGDataProviderRef provider = CGDataProviderCreateWithData(NULL, rgba, (size_t)width * height * 4, NULL);
    CGImageRef image = CGImageCreate(width, height, 8, 32, width * 4, space, (CGBitmapInfo)kCGImageAlphaNoneSkipLast, provider, NULL, false, kCGRenderingIntentDefault);
    CGImageDestinationRef destination = CGImageDestinationCreateWithURL((__bridge CFURLRef)[NSURL fileURLWithPath:path], CFSTR("public.png"), 1, NULL);
    if (!destination) stop("a picture is not written");
    CGImageDestinationAddImage(destination, image, NULL);
    CGImageDestinationFinalize(destination);
    CFRelease(destination);
    CGImageRelease(image);
    CGDataProviderRelease(provider);
    CGColorSpaceRelease(space);
}

// --- The scene ---------------------------------------------------------------------------------------------

typedef struct Way {
    const char *name;
    simd_float3 eye, speed;
    float yaw, turn, bob;
    uint32_t flags;
} Way;

static const Way ways[] = {
    {"drive", {0.3f, 1.6f, 0}, {0, 0, -15}, 0, 0.05f, 0.1f, 0},
    {"turn", {0, 1.6f, 0}, {0, 0, -10}, -0.3f, 1.0f, 0, 0},
    {"strafe", {-2, 1.6f, 0}, {5, 0, -3}, 0, 0, 0, 0},
    {"still", {0, 1.6f, 0}, {0, 0, 0}, 0.1f, 0, 0, 0},
    {"fast", {0.3f, 1.6f, 0}, {0, 0, -40}, 0, -0.3f, 0.2f, 0},
    {"smoke", {0.3f, 1.6f, 0}, {1, 0, -8}, 0, 0.2f, 0, 1},
    // The camera goes round a standing figure, 3.5 m from it, a quarter turn a second: `eye` is the figure's place.
    {"orbit", {-0.5f, 1.5f, -9.0f}, {0, 0, 0}, 0.2f, 1.57f, 0, 8},
    // The same slower (about 45 pixels of 2560 a frame far off) and faster (about 190), and with the figure walking on the
    // spot: with its true vectors, with the camera's alone, with none; and with shade moving over the ground without vectors.
    {"orbit-slow", {-0.5f, 1.5f, -9.0f}, {0, 0, 0}, 0.2f, 0.6f, 0, 8},
    {"orbit-fast", {-0.5f, 1.5f, -9.0f}, {0, 0, 0}, 0.2f, 2.6f, 0, 8},
    {"walk", {-0.5f, 1.5f, -9.0f}, {0, 0, 0}, 0.2f, 1.57f, 0, 8 | 16},
    {"walk-camera-only", {-0.5f, 1.5f, -9.0f}, {0, 0, 0}, 0.2f, 1.57f, 0, 8 | 16 | 32},
    {"walk-no-vectors", {-0.5f, 1.5f, -9.0f}, {0, 0, 0}, 0.2f, 1.57f, 0, 8 | 16 | 64},
    {"shade", {-0.5f, 1.5f, -9.0f}, {0, 0, 0}, 0.2f, 1.57f, 0, 8 | 16 | 128},
    // Flag 256, shadows thrown by a sun the interpolator is told of: the camera behind a car at the car's speed (the
    // shadow stands in the picture, the road runs under it), and the drive past the cars.
    {"follow", {1.6f, 2.4f, -4.0f}, {0, 0, -8}, 0, 0, 0, 256},
    {"drive-sun", {0.3f, 1.6f, 0}, {0, 0, -15}, 0, 0.05f, 0.1f, 256},
    {"shade-slow", {-0.5f, 1.5f, -9.0f}, {0, 0, 0}, 0.2f, 0.3f, 0, 8 | 128},
};
enum { WAY_COUNT = sizeof ways / sizeof ways[0] };

static simd_float4 eyeAt(const Way *way, float time) {
    if (way->flags & 8) {
        float yaw = way->yaw + way->turn * time;
        return simd_make_float4(way->eye - 3.5f * simd_make_float3(sinf(yaw), 0, -cosf(yaw)), yaw);
    }
    simd_float3 eye = way->eye + way->speed * time;
    eye.y += way->bob * sinf(3 * time);
    return simd_make_float4(eye, way->yaw + way->turn * time);
}

static float halton(int index, int base) {
    float result = 0, fraction = 1;
    for (int i = index; i > 0; i /= base) {
        fraction /= base;
        result += fraction * (i % base);
    }
    return result;
}

typedef struct Drawing {
    id<MTLRenderPipelineState> colour, depth, copy;
    id<MTLDepthStencilState> depthState;
    id<MTL4ArgumentTable> table;
    id<MTLBuffer> scenes;
    int sceneNumber;
    id<MTLTexture> picture;
} Drawing;

static bool sunIsTold;
// Toward the sun as a dump of the game has it (`memory_when_kept`, 12 bytes at 1484dcec0: the way the light goes), and 1 where it has.
static float sunOfTheDump[4];
static void readTheSunOfTheDump(NSDictionary *frame) {
    sunOfTheDump[3] = 0;
    NSString *memory = frame[@"memory_when_kept"];
    if (![memory isKindOfClass:[NSString class]]) return;
    for (NSString *region in [memory componentsSeparatedByString:@","]) {
        NSArray<NSString *> *parts = [region componentsSeparatedByString:@":"];
        if (parts.count != 2 || strtoull(parts[0].UTF8String, NULL, 16) != 0x1484dcec0 || parts[1].length < 24) continue;
        uint8_t bytes[12];
        float goes[3];
        for (int i = 0; i < 12; i++) bytes[i] = (uint8_t)strtoul([parts[1] substringWithRange:NSMakeRange(2 * i, 2)].UTF8String, NULL, 16);
        memcpy(goes, bytes, 12);
        if (!(goes[2] < -0.03f)) return;
        for (int i = 0; i < 3; i++) sunOfTheDump[i] = -goes[i];
        sunOfTheDump[3] = 1;
    }
}
static SeamsCameraOfTheEngine cameraOfTheEye(simd_float4 eye) {
    SeamsCameraOfTheEngine camera = {.place = {eye.x, eye.y, eye.z}, .right = {cosf(eye.w), 0, sinf(eye.w)}, .forward = {sinf(eye.w), 0, -cosf(eye.w)},
                                     .up = {0, 1, 0}, .angle = 50.0f, .known = true};
    return camera;
}
static Scene sceneOf(const Way *way, float time, float dt, int width, int height, int frame, bool jittered) {
    Scene scene = {
        .eye = eyeAt(way, time),
        .eyeBefore = eyeAt(way, time - dt),
        .size = {(float)width, (float)height},
        .jitter = jittered ? simd_make_float2(halton(frame + 1, 2) - 0.5f, halton(frame + 1, 3) - 0.5f) : simd_make_float2(0, 0),
        .time = time,
        .dt = dt,
        .tanHalf = tanf(25.0f * (float)M_PI / 180),
        .aspect = (float)OW / OH,
        .near = 0.15f,
        .far = 10000,
        .flags = way->flags,
    };
    return scene;
}

static void drawColour(Drawing *drawing, id<MTL4CommandBuffer> commandBuffer, Scene scene, id<MTLTexture> target) {
    drawing->sceneNumber = (drawing->sceneNumber + 1) % SLOTS;
    ((Scene *)drawing->scenes.contents)[drawing->sceneNumber] = scene;
    MTL4RenderPassDescriptor *pass = [MTL4RenderPassDescriptor new];
    pass.colorAttachments[0].texture = target;
    pass.colorAttachments[0].loadAction = MTLLoadActionDontCare;
    pass.colorAttachments[0].storeAction = MTLStoreActionStore;
    id<MTL4RenderCommandEncoder> encoder = [commandBuffer renderCommandEncoderWithDescriptor:pass];
    [encoder barrierAfterQueueStages:MTLStageAll beforeStages:MTLStageAll visibilityOptions:MTL4VisibilityOptionDevice];
    [encoder setRenderPipelineState:drawing->colour];
    [encoder setViewport:(MTLViewport){0, 0, target.width, target.height, 0, 1}];
    [drawing->table setAddress:drawing->scenes.gpuAddress + drawing->sceneNumber * sizeof(Scene) atIndex:0];
    [drawing->table setTexture:drawing->picture.gpuResourceID atIndex:0];
    [encoder setArgumentTable:drawing->table atStages:MTLRenderStageFragment];
    [encoder drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [encoder endEncoding];
}

static void drawDepth(Drawing *drawing, id<MTL4CommandBuffer> commandBuffer, Scene scene, id<MTLTexture> motion, id<MTLTexture> depth) {
    drawing->sceneNumber = (drawing->sceneNumber + 1) % SLOTS;
    ((Scene *)drawing->scenes.contents)[drawing->sceneNumber] = scene;
    MTL4RenderPassDescriptor *pass = [MTL4RenderPassDescriptor new];
    pass.colorAttachments[0].texture = motion;
    pass.colorAttachments[0].loadAction = MTLLoadActionDontCare;
    pass.colorAttachments[0].storeAction = MTLStoreActionStore;
    pass.depthAttachment.texture = depth;
    pass.depthAttachment.loadAction = MTLLoadActionClear;
    pass.depthAttachment.storeAction = MTLStoreActionStore;
    id<MTL4RenderCommandEncoder> encoder = [commandBuffer renderCommandEncoderWithDescriptor:pass];
    [encoder barrierAfterQueueStages:MTLStageAll beforeStages:MTLStageAll visibilityOptions:MTL4VisibilityOptionDevice];
    [encoder setRenderPipelineState:drawing->depth];
    [encoder setDepthStencilState:drawing->depthState];
    [encoder setViewport:(MTLViewport){0, 0, motion.width, motion.height, 0, 1}];
    [drawing->table setAddress:drawing->scenes.gpuAddress + drawing->sceneNumber * sizeof(Scene) atIndex:0];
    [drawing->table setTexture:drawing->picture.gpuResourceID atIndex:0];
    [encoder setArgumentTable:drawing->table atStages:MTLRenderStageFragment];
    [encoder drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [encoder endEncoding];
}

// --- The interpolators -------------------------------------------------------------------------------------

typedef struct Own {
    id<MTLRenderPipelineState> pipeline, inpainted;
    id<MTLComputePipelineState> dilated, field, firstVectors, nextVectors, mask, firstColours, nextColours, quads, inpaintedByAKernel, primaries, secondaries, fused;
    id<MTLBuffer> fieldBuffer, views;
    // Dilated motion; dilated distance of this frame and of the one before, by turns.
    id<MTLTexture> dilatedMotion[2], dilatedDistance[2], maskTexture, weights;
    id<MTLTexture> vectors[SEAMS_OWN_BETWEEN_VECTOR_LEVELS], colourLevels[SEAMS_OWN_BETWEEN_COLOUR_LEVELS];
    id<MTL4ArgumentTable> table, tableBefore, tablesOfVectors[SEAMS_OWN_BETWEEN_VECTOR_LEVELS], tablesOfColours[SEAMS_OWN_BETWEEN_COLOUR_LEVELS];
    int viewNumber, turn;
    // Their optical flow beside the game's vectors (`FLOW=1`), as the layer encodes it.
    SeamsFlow flow;
    bool flowIsOn;
} Own;

static id<MTLLibrary> libraryOf(NSString *source, bool gather) {
    MTLCompileOptions *options = [MTLCompileOptions new];
    if (!gather) options.preprocessorMacros = @{@"DEPTH_TEXTURE" : @"depth2d<float>", @"DEPTH_READ(read)" : @"(read)"};
    NSError *error = nil;
    id<MTLLibrary> library = [device newLibraryWithSource:source options:options error:&error];
    if (!library) {
        fprintf(stderr, "%s\n", error.localizedDescription.UTF8String);
        stop("a program is not built");
    }
    return library;
}

static id<MTLRenderPipelineState> renderPipelineOfTwo(id<MTLLibrary> library, NSString *vertex, NSString *fragment, MTLPixelFormat colour, MTLPixelFormat second,
                                                      MTLPixelFormat depth) {
    MTLRenderPipelineDescriptor *descriptor = [MTLRenderPipelineDescriptor new];
    descriptor.vertexFunction = [library newFunctionWithName:vertex];
    descriptor.fragmentFunction = [library newFunctionWithName:fragment];
    descriptor.colorAttachments[0].pixelFormat = colour;
    descriptor.colorAttachments[1].pixelFormat = second;
    descriptor.depthAttachmentPixelFormat = depth;
    NSError *error = nil;
    id<MTLRenderPipelineState> pipeline = [device newRenderPipelineStateWithDescriptor:descriptor error:&error];
    if (!pipeline) {
        fprintf(stderr, "%s\n", error.localizedDescription.UTF8String);
        stop("a pipeline is not built");
    }
    return pipeline;
}

static id<MTLRenderPipelineState> renderPipeline(id<MTLLibrary> library, NSString *vertex, NSString *fragment, MTLPixelFormat colour, MTLPixelFormat depth) {
    return renderPipelineOfTwo(library, vertex, fragment, colour, MTLPixelFormatInvalid, depth);
}

static id<MTL4ArgumentTable> tableOf(int textures, int buffers) {
    MTL4ArgumentTableDescriptor *descriptor = [MTL4ArgumentTableDescriptor new];
    descriptor.maxBufferBindCount = buffers;
    descriptor.maxTextureBindCount = textures;
    id<MTL4ArgumentTable> table = [device newArgumentTableWithDescriptor:descriptor error:nil];
    if (!table) stop("no argument table");
    return table;
}

static id<MTLBuffer> bufferOf(NSUInteger length, bool shared) {
    id<MTLBuffer> buffer = [device newBufferWithLength:length options:shared ? MTLResourceStorageModeShared : MTLResourceStorageModePrivate];
    if (!buffer) stop("no buffer");
    [residency addAllocation:buffer];
    return buffer;
}

static id<MTLComputePipelineState> kernelOf(id<MTLLibrary> library, NSString *name) {
    NSError *error = nil;
    id<MTLFunction> function = [library newFunctionWithName:name];
    id<MTLComputePipelineState> kernel = function ? [device newComputePipelineStateWithFunction:function error:&error] : nil;
    if (!kernel) {
        fprintf(stderr, "%s: %s\n", name.UTF8String, error.localizedDescription.UTF8String);
        stop("a kernel is not built");
    }
    return kernel;
}

static bool depthIsPlain(void) { return given.depth == MTLPixelFormatR32Float; }

static Own ownMade(void) {
    Own own = {0};
    MTLCompileOptions *plain = [MTLCompileOptions new];
    plain.preprocessorMacros = @{@"DEPTH_IS_PLAIN" : @"1"};
    id<MTLLibrary> library = depthIsPlain() ? [device newLibraryWithSource:seamsOwnBetweenSource options:plain error:nil] : libraryOf(seamsOwnBetweenSource, true);
    if (!library) stop("ours is not built for a plain depth");
    own.pipeline = renderPipelineOfTwo(library, @"cornerOfTheFrame", @"texelOfTheFrame", given.colour, MTLPixelFormatR8Unorm, MTLPixelFormatInvalid);
    own.inpainted = renderPipeline(library, @"cornerOfTheFrame", @"texelInpainted", given.colour, MTLPixelFormatInvalid);
    own.dilated = kernelOf(library, @"dilatedOfTheFrame");
    own.field = kernelOf(library, @"fieldOfTheFrame");
    own.firstVectors = kernelOf(library, @"firstOfTheVectorPyramid");
    own.nextVectors = kernelOf(library, @"nextOfTheVectorPyramid");
    own.mask = kernelOf(library, @"maskOfTheFrame");
    own.firstColours = kernelOf(library, @"firstOfTheColourPyramid");
    own.quads = kernelOf(library, @"quadsOfTheFrame");
    own.primaries = kernelOf(library, @"primariesOfTheField");
    // `OWN_FUSED=1`: the dilation and the primaries in one kernel (with OWN_TWO_FIELDS).
    if (getenv("OWN_FUSED") && getenv("OWN_TWO_FIELDS")) own.fused = kernelOf(library, @"dilatedWithPrimaries");
    own.secondaries = kernelOf(library, @"secondariesOfTheField");
    own.inpaintedByAKernel = kernelOf(library, @"inpaintedOfTheFrame");
    own.nextColours = kernelOf(library, @"nextOfTheColourPyramid");
    own.fieldBuffer = bufferOf(seamsOwnBetweenPlacesOf(IW, IH) * 4 * SEAMS_OWN_BETWEEN_WORDS_OF_A_PLACE, false);
    own.views = bufferOf(64 * sizeof(SeamsOwnBetweenView), true);
    const MTLTextureUsage written = MTLTextureUsageShaderRead | MTLTextureUsageShaderWrite;
    own.dilatedMotion[0] = textureOf(MTLPixelFormatRGBA16Float, IW, IH, written, false);
    own.dilatedMotion[1] = textureOf(MTLPixelFormatRGBA16Float, IW, IH, written, false);
    own.dilatedDistance[0] = textureOf(MTLPixelFormatRG32Float, IW, IH, written, false);
    own.dilatedDistance[1] = textureOf(MTLPixelFormatRG32Float, IW, IH, written, false);
    own.maskTexture = textureOf(MTLPixelFormatRG8Unorm, IW, IH, written, false);
    own.weights = textureOf(MTLPixelFormatR8Unorm, OW, OH, MTLTextureUsageShaderRead | MTLTextureUsageShaderWrite | MTLTextureUsageRenderTarget, false);
    own.table = tableOf(SEAMS_OWN_BETWEEN_TEXTURE_COUNT, SEAMS_OWN_BETWEEN_BUFFER_COUNT);
    if (getenv("FLOW")) {
        if (!seamsFlowBuild(&own.flow, device, library)) stop("the kernels of the flow are not built");
        // `FLOW=1` theirs, `FLOW=2` and `FLOW=3` ending at half and a quarter of the picture; `FLOW_LEFT_OUT=<n>` top
        // levels left out; `FLOW_HALF_ROWS=1` every other row of a block compared.
        seamsFlowChoose(&own.flow, getenv("FLOW"), getenv("FLOW_LEFT_OUT"), getenv("FLOW_HALF_ROWS"));
        bool sized = seamsFlowSize(
            &own.flow, OW, OH, ^id<MTLTexture>(MTLPixelFormat format, NSUInteger width, NSUInteger height) { return textureOf(format, (int)width, (int)height, written, false); },
            ^id<MTLBuffer>(NSUInteger length, bool shared) { return bufferOf(length, shared); }, ^(id<MTLAllocation> allocation) { (void)allocation; });
        if (!sized) stop("the flow has no textures");
        own.flowIsOn = true;
    }
    own.tableBefore = tableOf(7, 1);
    for (int level = 0; level < SEAMS_OWN_BETWEEN_VECTOR_LEVELS; level++) {
        own.vectors[level] = textureOf(MTLPixelFormatRGBA16Float, IW >> (level + 1), IH >> (level + 1), written, false);
        own.tablesOfVectors[level] = tableOf(3, 2);
    }
    for (int level = 0; level < SEAMS_OWN_BETWEEN_COLOUR_LEVELS; level++) {
        own.colourLevels[level] = textureOf(MTLPixelFormatRGBA16Float, OW >> (level + 1), OH >> (level + 1), written, false);
        own.tablesOfColours[level] = tableOf(3, 2);
    }
    return own;
}

static void dispatchOver(id<MTL4ComputeCommandEncoder> encoder, id<MTLComputePipelineState> kernel, id<MTL4ArgumentTable> table, NSUInteger width, NSUInteger height) {
    [encoder barrierAfterEncoderStages:MTLStageDispatch | MTLStageBlit beforeEncoderStages:MTLStageDispatch visibilityOptions:MTL4VisibilityOptionDevice];
    [encoder setComputePipelineState:kernel];
    [encoder setArgumentTable:table];
    [encoder dispatchThreads:MTLSizeMake(width, height, 1) threadsPerThreadgroup:MTLSizeMake(8, 8, 1)];
}

// As metal4_frames_between.m encodes it. `picture` and `before` are two pictures in a row with the depth and the
// motion of each; the dilated distance of `before` is made here too, which the layer keeps from the frame before.
static void encodeOwn(Own *own, id<MTL4CommandBuffer> commandBuffer, id<MTLTexture> picture, id<MTLTexture> before, id<MTLTexture> motion,
                      id<MTLTexture> depth, id<MTLTexture> depthBefore, id<MTLTexture> motionBefore, id<MTLTexture> made, uint32_t parts) {
    own->viewNumber = (own->viewNumber + 1) % 64;
    SeamsOwnBetweenView *view = (SeamsOwnBetweenView *)own->views.contents + own->viewNumber;
    const float tanHalf = tanf(given.angle / 2), aspect = (float)OW / OH;
    *view = (SeamsOwnBetweenView){
        .motionToPicture = {given.motionX / IW, given.motionY / IH},
        .sizeOfDepth = {IW, IH},
        .sizeOfThePicture = {OW, OH},
        .nearPlane = getenv("GAME_PLANES") ? given.far : given.near,
        .farPlane = getenv("GAME_PLANES") ? given.near : given.far,
        .depthIsReversed = given.reversed,
        .colourIsLinear = given.linear,
        .cornerOverCentre = sqrtf(1 + tanHalf * tanHalf * (1 + aspect * aspect)),
        .hiddenFromBefore = getenv("AS_THEIRS") == NULL,
        .flowIsOn = own->flowIsOn ? 1 + (uint32_t)own->flow.first : 0,
        // The bench has no history of ten frames: it counts as past theirs' first ten, where the flow has its say.
        .framesSinceReset = 100,
        .show = getenv("OWN_SHOW") ? (uint32_t)atoi(getenv("OWN_SHOW")) : 0,
        .variant = getenv("OWN_VARIANT") ? (uint32_t)atoi(getenv("OWN_VARIANT")) : 0,
    };
    seamsCamerasInto(view, cameraNow, cameraBefore, aspect);
    if (sunOfTheDump[3] != 0 && !sunIsTold) memcpy(view->toTheSun, sunOfTheDump, sizeof sunOfTheDump);
    if (sunIsTold) { view->toTheSun[0] = -0.15f; view->toTheSun[1] = 0.60f; view->toTheSun[2] = -0.79f; view->toTheSun[3] = 1.0f; }
    uint64_t viewAddress = own->views.gpuAddress + own->viewNumber * sizeof(SeamsOwnBetweenView);
    id<MTL4ArgumentTable> table = own->table;
    [table setTexture:picture.gpuResourceID atIndex:0];
    [table setTexture:before.gpuResourceID atIndex:1];
    [table setTexture:own->dilatedMotion[0].gpuResourceID atIndex:4];
    [table setTexture:own->dilatedDistance[0].gpuResourceID atIndex:5];
    [table setTexture:own->dilatedDistance[1].gpuResourceID atIndex:6];
    [table setTexture:own->dilatedMotion[1].gpuResourceID atIndex:9];
    [table setTexture:own->maskTexture.gpuResourceID atIndex:7];
    [table setTexture:own->weights.gpuResourceID atIndex:8];
    for (int level = 0; level < SEAMS_OWN_BETWEEN_VECTOR_LEVELS; level++) [table setTexture:own->vectors[level].gpuResourceID atIndex:10 + level];
    for (int level = 0; level < SEAMS_OWN_BETWEEN_COLOUR_LEVELS; level++) [table setTexture:own->colourLevels[level].gpuResourceID atIndex:20 + level];
    [table setAddress:viewAddress atIndex:0];
    [table setAddress:own->fieldBuffer.gpuAddress atIndex:1];
    [table setAddress:(own->flowIsOn ? own->flow.fieldBuffer : own->fieldBuffer).gpuAddress atIndex:2];
    for (int level = 0; level < SEAMS_OWN_BETWEEN_VECTOR_LEVELS; level++) {
        if (level > 0) [own->tablesOfVectors[level] setTexture:own->vectors[level - 1].gpuResourceID atIndex:0];
        [own->tablesOfVectors[level] setTexture:own->vectors[level].gpuResourceID atIndex:1];
        [own->tablesOfVectors[level] setAddress:viewAddress atIndex:0];
        [own->tablesOfVectors[level] setAddress:own->fieldBuffer.gpuAddress atIndex:1];
    }
    for (int level = 0; level < SEAMS_OWN_BETWEEN_COLOUR_LEVELS; level++) {
        [own->tablesOfColours[level] setTexture:(level > 0 ? own->colourLevels[level - 1] : made).gpuResourceID atIndex:0];
        [own->tablesOfColours[level] setTexture:own->colourLevels[level].gpuResourceID atIndex:1];
        [own->tablesOfColours[level] setTexture:own->weights.gpuResourceID atIndex:2];
    }
    // The dilated distance of the picture before: in the layer it is the one made a frame ago.
    id<MTL4ComputeCommandEncoder> earlier = behindABarrier(commandBuffer);
    [own->tableBefore setTexture:motionBefore.gpuResourceID atIndex:2];
    [own->tableBefore setTexture:depthBefore.gpuResourceID atIndex:3];
    [own->tableBefore setTexture:own->dilatedMotion[1].gpuResourceID atIndex:4];
    [own->tableBefore setTexture:own->dilatedDistance[1].gpuResourceID atIndex:5];
    // The picture before under its own two cameras; its distance before is not kept here, so the way of a shadow in
    // it is the thing's own (the layer has the real one: it made the planes a frame ago).
    own->viewNumber = (own->viewNumber + 1) % 64;
    SeamsOwnBetweenView *viewBefore = (SeamsOwnBetweenView *)own->views.contents + own->viewNumber;
    *viewBefore = *view;
    seamsCamerasInto(viewBefore, cameraBefore, cameraBeforeThat, aspect);
    [own->tableBefore setTexture:own->dilatedDistance[0].gpuResourceID atIndex:6];
    [own->tableBefore setAddress:own->views.gpuAddress + own->viewNumber * sizeof(SeamsOwnBetweenView) atIndex:0];
    if (parts & 2) dispatchOver(earlier, own->dilated, own->tableBefore, IW, IH);
    [earlier endEncoding];
    id<MTL4ComputeCommandEncoder> kernels = behindABarrier(commandBuffer);
    [table setTexture:motion.gpuResourceID atIndex:2];
    [table setTexture:depth.gpuResourceID atIndex:3];
    [table setTexture:own->dilatedDistance[0].gpuResourceID atIndex:5];
    [kernels fillBuffer:own->fieldBuffer range:NSMakeRange(0, own->fieldBuffer.length) value:0];
    dispatchOver(kernels, own->fused ? own->fused : own->dilated, table, IW, IH);
    // `OWN_TWO_FIELDS=1`: primaries, then secondaries (see primariesOfTheField).
    if (getenv("OWN_TWO_FIELDS")) {
        if (!own->fused) dispatchOver(kernels, own->primaries, table, IW, IH);
        dispatchOver(kernels, own->secondaries, table, IW, IH);
    } else {
        dispatchOver(kernels, own->field, table, IW, IH);
    }
    for (int level = 0; level < SEAMS_OWN_BETWEEN_VECTOR_LEVELS; level++) {
        dispatchOver(kernels, level ? own->nextVectors : own->firstVectors, own->tablesOfVectors[level], own->vectors[level].width, own->vectors[level].height);
    }
    dispatchOver(kernels, own->mask, table, IW, IH);
    if (own->flowIsOn) {
        // The layer keeps the luminance of the picture before from the frame before.
        if (parts & 2) seamsFlowEncodeLuma(&own->flow, kernels, 1, before);
        seamsFlowEncodeLuma(&own->flow, kernels, 0, picture);
        seamsFlowEncode(&own->flow, kernels, 0, viewAddress, picture, before);
    }
    // `OWN_QUADS=1`: the frame, its pyramid and the inpainting by kernels in this one encoder (see quadsOfTheFrame).
    if (getenv("OWN_QUADS")) {
        [table setTexture:made.gpuResourceID atIndex:30];
        dispatchOver(kernels, own->quads, table, own->colourLevels[0].width, own->colourLevels[0].height);
        if (parts & 1) {
            for (int level = 1; level < SEAMS_OWN_BETWEEN_COLOUR_LEVELS; level++) {
                dispatchOver(kernels, own->nextColours, own->tablesOfColours[level], own->colourLevels[level].width, own->colourLevels[level].height);
            }
            dispatchOver(kernels, own->inpaintedByAKernel, table, made.width, made.height);
        }
        [kernels endEncoding];
        return;
    }
    [kernels endEncoding];
    MTL4RenderPassDescriptor *pass = [MTL4RenderPassDescriptor new];
    pass.colorAttachments[0].texture = made;
    pass.colorAttachments[0].loadAction = MTLLoadActionDontCare;
    pass.colorAttachments[0].storeAction = MTLStoreActionStore;
    pass.colorAttachments[1].texture = own->weights;
    pass.colorAttachments[1].loadAction = MTLLoadActionDontCare;
    pass.colorAttachments[1].storeAction = MTLStoreActionStore;
    id<MTL4RenderCommandEncoder> encoder = [commandBuffer renderCommandEncoderWithDescriptor:pass];
    [encoder barrierAfterQueueStages:MTLStageAll beforeStages:MTLStageVertex | MTLStageFragment visibilityOptions:MTL4VisibilityOptionDevice];
    [encoder setRenderPipelineState:own->pipeline];
    [encoder setViewport:(MTLViewport){0, 0, (double)made.width, (double)made.height, 0, 1}];
    [encoder setArgumentTable:table atStages:MTLRenderStageFragment];
    [encoder drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [encoder endEncoding];
    if (!(parts & 1)) return;
    id<MTL4ComputeCommandEncoder> pyramid = behindABarrier(commandBuffer);
    for (int level = 0; level < SEAMS_OWN_BETWEEN_COLOUR_LEVELS; level++) {
        dispatchOver(pyramid, level ? own->nextColours : own->firstColours, own->tablesOfColours[level], own->colourLevels[level].width, own->colourLevels[level].height);
    }
    [pyramid endEncoding];
    MTL4RenderPassDescriptor *last = [MTL4RenderPassDescriptor new];
    last.colorAttachments[0].texture = made;
    last.colorAttachments[0].loadAction = MTLLoadActionLoad;
    last.colorAttachments[0].storeAction = MTLStoreActionStore;
    id<MTL4RenderCommandEncoder> inpainting = [commandBuffer renderCommandEncoderWithDescriptor:last];
    [inpainting barrierAfterQueueStages:MTLStageAll beforeStages:MTLStageVertex | MTLStageFragment visibilityOptions:MTL4VisibilityOptionDevice];
    [inpainting setRenderPipelineState:own->inpainted];
    [inpainting setViewport:(MTLViewport){0, 0, (double)made.width, (double)made.height, 0, 1}];
    [inpainting setArgumentTable:table atStages:MTLRenderStageFragment];
    [inpainting drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [inpainting endEncoding];
}

typedef struct Old {
    id<MTLRenderPipelineState> pipeline;
    id<MTLComputePipelineState> places;
    id<MTLBuffer> placesBuffer, views;
    id<MTL4ArgumentTable> table;
    int viewNumber;
} Old;

// `FLOW_SHOW=1`: what the flow found for the frame just made, level by level, and how much of its field holds a vector.
static void showTheFlow(Own *own) {
    for (int level = SEAMS_FLOW_LEVELS - 1; level >= -1; level--) {
        bool ofField = level < 0;
        id<MTLTexture> texture = ofField ? nil : own->flow.filtered[level];
        NSUInteger length = ofField ? own->flow.fieldBuffer.length : texture.width * texture.height * 4;
        id<MTLBuffer> shared = bufferOf(length, true);
        commit(^(id<MTL4CommandBuffer> commandBuffer) {
            id<MTL4ComputeCommandEncoder> encoder = behindABarrier(commandBuffer);
            if (ofField) {
                [encoder copyFromBuffer:own->flow.fieldBuffer sourceOffset:0 toBuffer:shared destinationOffset:0 size:length];
            } else {
                [encoder copyFromTexture:texture sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0, 0, 0) sourceSize:MTLSizeMake(texture.width, texture.height, 1)
                                toBuffer:shared destinationOffset:0 destinationBytesPerRow:texture.width * 4 destinationBytesPerImage:length];
            }
            [encoder endEncoding];
        });
        if (ofField) {
            const uint32_t *words = shared.contents;
            long held = 0, places = (long)(length / 8);
            for (long i = 0; i < places; i++) held += words[2 * i] != 0;
            printf("flow: the field holds a vector in %ld of %ld places\n", held, places);
        } else {
            const int16_t *vectors = shared.contents;
            long count = (long)(texture.width * texture.height), moved = 0;
            double sumX = 0, sumY = 0;
            int most = 0;
            for (long i = 0; i < count; i++) {
                int x = vectors[2 * i], y = vectors[2 * i + 1];
                moved += x != 0 || y != 0;
                sumX += x, sumY += y;
                if (abs(x) > most) most = abs(x);
                if (abs(y) > most) most = abs(y);
            }
            printf("flow: level %d, %lu x %lu blocks, %ld moved, mean (%.2f, %.2f), longest part %d\n", level, (unsigned long)texture.width, (unsigned long)texture.height, moved,
                   sumX / (double)count, sumY / (double)count, most);
        }
    }
}

static Old oldMade(void) {
    Old old = {0};
    id<MTLLibrary> library = libraryOf(oldOwnSource, false);
    old.pipeline = renderPipeline(library, @"cornerOfTheFrame", @"texelOfTheFrame", MTLPixelFormatRGBA8Unorm, MTLPixelFormatInvalid);
    old.places = [device newComputePipelineStateWithFunction:[library newFunctionWithName:@"placesOfTheFrame"] error:nil];
    if (!old.places) stop("the old kernel is not built");
    old.placesBuffer = bufferOf(IW * IH * 4, false);
    old.views = bufferOf(64 * sizeof(OldOwnView), true);
    old.table = tableOf(5, 2);
    return old;
}

static void encodeOld(Old *old, id<MTL4CommandBuffer> commandBuffer, id<MTLTexture> picture, id<MTLTexture> before, id<MTLTexture> motion,
                      id<MTLTexture> depth, id<MTLTexture> depthBefore, id<MTLTexture> made) {
    old->viewNumber = (old->viewNumber + 1) % 64;
    OldOwnView *view = (OldOwnView *)old->views.contents + old->viewNumber;
    *view = (OldOwnView){
        .motionToPicture = {1, 1},
        .texelOfDepth = {1.0f / IW, 1.0f / IH},
        .sizeOfThePicture = {OW, OH},
        .nearPlane = 0.1f,
        .farPlane = 10000,
        .depthIsReversed = 1,
    };
    [old->table setTexture:picture.gpuResourceID atIndex:0];
    [old->table setTexture:before.gpuResourceID atIndex:1];
    [old->table setTexture:motion.gpuResourceID atIndex:2];
    [old->table setTexture:depth.gpuResourceID atIndex:3];
    [old->table setTexture:depthBefore.gpuResourceID atIndex:4];
    [old->table setAddress:old->views.gpuAddress + old->viewNumber * sizeof(OldOwnView) atIndex:0];
    [old->table setAddress:old->placesBuffer.gpuAddress atIndex:1];
    id<MTL4ComputeCommandEncoder> places = behindABarrier(commandBuffer);
    [places fillBuffer:old->placesBuffer range:NSMakeRange(0, old->placesBuffer.length) value:0];
    [places barrierAfterEncoderStages:MTLStageBlit beforeEncoderStages:MTLStageDispatch visibilityOptions:MTL4VisibilityOptionDevice];
    [places setComputePipelineState:old->places];
    [places setArgumentTable:old->table];
    [places dispatchThreads:MTLSizeMake(depth.width, depth.height, 1) threadsPerThreadgroup:MTLSizeMake(8, 8, 1)];
    [places endEncoding];
    MTL4RenderPassDescriptor *pass = [MTL4RenderPassDescriptor new];
    pass.colorAttachments[0].texture = made;
    pass.colorAttachments[0].loadAction = MTLLoadActionDontCare;
    pass.colorAttachments[0].storeAction = MTLStoreActionStore;
    id<MTL4RenderCommandEncoder> encoder = [commandBuffer renderCommandEncoderWithDescriptor:pass];
    [encoder barrierAfterQueueStages:MTLStageAll beforeStages:MTLStageVertex | MTLStageFragment visibilityOptions:MTL4VisibilityOptionDevice];
    [encoder setRenderPipelineState:old->pipeline];
    [encoder setViewport:(MTLViewport){0, 0, (double)made.width, (double)made.height, 0, 1}];
    [encoder setArgumentTable:old->table atStages:MTLRenderStageFragment];
    [encoder drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [encoder endEncoding];
}

static id<MTL4FXFrameInterpolator> metalsMade(void) {
    id<MTL4Compiler> compiler = [device newCompilerWithDescriptor:[MTL4CompilerDescriptor new] error:nil];
    MTLFXFrameInterpolatorDescriptor *descriptor = [MTLFXFrameInterpolatorDescriptor new];
    descriptor.colorTextureFormat = given.colour;
    descriptor.outputTextureFormat = given.colour;
    descriptor.depthTextureFormat = given.depth;
    descriptor.motionTextureFormat = given.motion;
    descriptor.inputWidth = IW;
    descriptor.inputHeight = IH;
    descriptor.outputWidth = OW;
    descriptor.outputHeight = OH;
    descriptor.requiresPrevColorTexture = NO;
    id<MTL4FXFrameInterpolator> interpolator = [descriptor newFrameInterpolatorWithDevice:device compiler:compiler];
    if (!interpolator) stop("Metal's interpolator is not made");
    return interpolator;
}

// As metal4_frames_between.m gives it its frame.
static void encodeMetals(id<MTL4FXFrameInterpolator> interpolator, id<MTL4CommandBuffer> commandBuffer, id<MTLTexture> picture, id<MTLTexture> motion,
                         id<MTLTexture> depth, id<MTLTexture> made, float dt, bool first, float sign) {
    [behindABarrier(commandBuffer) endEncoding];
    interpolator.colorTexture = picture;
    interpolator.depthTexture = depth;
    interpolator.motionTexture = motion;
    interpolator.outputTexture = made;
    interpolator.motionVectorScaleX = sign * given.motionX;
    interpolator.motionVectorScaleY = sign * given.motionY;
    interpolator.jitterOffsetX = 0;
    interpolator.jitterOffsetY = 0;
    interpolator.deltaTime = dt;
    interpolator.nearPlane = getenv("GAME_PLANES") ? given.far : given.near;
    interpolator.farPlane = getenv("GAME_PLANES") ? given.near : given.far;
    interpolator.fieldOfView = given.angle * (float)(180 / M_PI);
    interpolator.aspectRatio = (float)OW / OH;
    interpolator.depthReversed = given.reversed != 0;
    interpolator.shouldResetHistory = first;
    [interpolator encodeToCommandBuffer:commandBuffer];
    [behindABarrier(commandBuffer) endEncoding];
}

// --- Numbers -----------------------------------------------------------------------------------------------

typedef struct Numbers {
    double psnr, ssim, wrong, mean;
} Numbers;

static inline int lumaOf(const uint8_t *p) { return (p[0] * 54 + p[1] * 183 + p[2] * 19) >> 8; }

// PSNR over the three colours; SSIM of the luma in windows of 8 x 8; the part of the texels of which a colour is
// more than 24 of 255 off; the mean error of a colour.
// The part of the picture the numbers and the tiles are of: all of it, or the place of the player's car.
static int partX0 = 0, partY0 = 0, partX1 = 1 << 20, partY1 = 1 << 20;

static Numbers numbersOf(const uint8_t *one, const uint8_t *truth) {
    double squares = 0, sum = 0;
    long wrong = 0, counted = 0;
    int x0 = partX0 < OW ? partX0 : 0, y0 = partY0 < OH ? partY0 : 0, x1 = partX1 < OW ? partX1 : OW, y1 = partY1 < OH ? partY1 : OH;
    for (long i = 0; i < (long)OW * OH; i++) {
        if (i % OW < x0 || i % OW >= x1 || i / OW < y0 || i / OW >= y1) continue;
        counted++;
        int most = 0;
        for (int c = 0; c < 3; c++) {
            int apart = abs(one[i * 4 + c] - truth[i * 4 + c]);
            squares += apart * apart;
            sum += apart;
            if (apart > most) most = apart;
        }
        if (most > 24) wrong++;
    }
    double ssim = 0;
    long windows = 0;
    for (int y = y0; y + 8 <= y1; y += 8) {
        for (int x = x0; x + 8 <= x1; x += 8) {
            double a = 0, b = 0, aa = 0, bb = 0, ab = 0;
            for (int v = 0; v < 8; v++) {
                for (int u = 0; u < 8; u++) {
                    long i = ((long)(y + v) * OW + x + u) * 4;
                    double p = lumaOf(one + i), q = lumaOf(truth + i);
                    a += p, b += q, aa += p * p, bb += q * q, ab += p * q;
                }
            }
            a /= 64, b /= 64;
            double va = aa / 64 - a * a, vb = bb / 64 - b * b, cov = ab / 64 - a * b;
            ssim += (2 * a * b + 6.5025) * (2 * cov + 58.5225) / ((a * a + b * b + 6.5025) * (va + vb + 58.5225));
            windows++;
        }
    }
    double mse = squares / ((double)counted * 3);
    return (Numbers){mse > 0 ? 10 * log10(255.0 * 255.0 / mse) : 99, ssim / (windows ? windows : 1), 100.0 * wrong / (double)counted, sum / ((double)counted * 3)};
}

static void readBack(id<MTLTexture> from, id<MTLTexture> shared, uint8_t *bytes) {
    commit(^(id<MTL4CommandBuffer> commandBuffer) {
        id<MTL4ComputeCommandEncoder> encoder = behindABarrier(commandBuffer);
        copyWhole(encoder, from, shared);
        [encoder endEncoding];
    });
    [shared getBytes:bytes bytesPerRow:OW * 4 fromRegion:MTLRegionMake2D(0, 0, OW, OH) mipmapLevel:0];
}

// How far a picture is from the truth, six times as bright, at half the size.
static void saveError(NSString *path, const uint8_t *one, const uint8_t *truth) {
    int width = OW / 2, height = OH / 2;
    uint8_t *out = malloc((size_t)width * height * 4);
    for (int y = 0; y < height; y++) {
        for (int x = 0; x < width; x++) {
            int most = 0;
            for (int v = 0; v < 2; v++) {
                for (int u = 0; u < 2; u++) {
                    long i = ((long)(y * 2 + v) * OW + x * 2 + u) * 4;
                    for (int c = 0; c < 3; c++) {
                        int apart = abs(one[i + c] - truth[i + c]);
                        if (apart > most) most = apart;
                    }
                }
            }
            int shown = most * 6 > 255 ? 255 : most * 6;
            uint8_t *to = out + ((long)y * width + x) * 4;
            to[0] = to[1] = to[2] = (uint8_t)shown;
            to[3] = 255;
        }
    }
    savePNG(path, out, width, height);
    free(out);
}

enum { TILE = 192, ROWS = 4, COLUMNS = 4 };

// The tiles where `worst` is farthest from the truth, each shown twice as large from every picture side by side.
static void saveTiles(NSString *path, const uint8_t *const pictures[COLUMNS], const uint8_t *worst, const uint8_t *truth) {
    int across = OW / TILE, down = OH / TILE;
    double *errors = calloc((size_t)across * down, sizeof(double));
    for (int y = 0; y < down * TILE; y++) {
        for (int x = 0; x < across * TILE; x++) {
            long i = ((long)y * OW + x) * 4;
            for (int c = 0; c < 3; c++) {
                int apart = worst && x >= partX0 && x < partX1 && y >= partY0 && y < partY1 ? abs(worst[i + c] - truth[i + c]) : 0;
                errors[(y / TILE) * across + x / TILE] += apart * apart;
            }
        }
    }
    int width = COLUMNS * TILE * 2, height = ROWS * TILE * 2;
    uint8_t *out = malloc((size_t)width * height * 4);
    for (int row = 0; row < ROWS; row++) {
        int best = 0;
        for (int i = 1; i < across * down; i++) {
            if (errors[i] > errors[best]) best = i;
        }
        errors[best] = -1;
        int x0 = (best % across) * TILE, y0 = (best / across) * TILE;
        // `SPOTS="x,y x,y x,y x,y"` names the tiles instead.
        if (!worst) {
            const char *spots = getenv("SPOTS");
            for (int skipped = 0; spots && skipped < row; skipped++) spots = strchr(spots, ' ') ? strchr(spots, ' ') + 1 : NULL;
            if (!spots || sscanf(spots, "%d,%d", &x0, &y0) != 2) x0 = y0 = 0;
            if (x0 < 0 || x0 > OW - TILE) x0 = 0;
            if (y0 < 0 || y0 > OH - TILE) y0 = 0;
        }
        for (int column = 0; column < COLUMNS; column++) {
            for (int y = 0; y < TILE * 2; y++) {
                for (int x = 0; x < TILE * 2; x++) {
                    const uint8_t *from = pictures[column] + ((long)(y0 + y / 2) * OW + x0 + x / 2) * 4;
                    uint8_t *to = out + ((long)(row * TILE * 2 + y) * width + column * TILE * 2 + x) * 4;
                    bool line = x == 0 || y == 0;
                    to[0] = line ? 255 : from[0], to[1] = line ? 255 : from[1], to[2] = line ? 255 : from[2], to[3] = 255;
                }
            }
        }
    }
    savePNG(path, out, width, height);
    free(out);
    free(errors);
}

// The part of the picture from each of `count` pictures, side by side, texel for texel.
static void saveThePart(NSString *path, const uint8_t *const pictures[], int count) {
    int x0 = partX0 < OW ? partX0 : 0, y0 = partY0 < OH ? partY0 : 0, x1 = partX1 < OW ? partX1 : OW, y1 = partY1 < OH ? partY1 : OH;
    int w = x1 - x0, h = y1 - y0;
    uint8_t *out = malloc((size_t)w * count * h * 4);
    for (int p = 0; p < count; p++) {
        for (int y = 0; y < h; y++) memcpy(out + ((size_t)y * w * count + (size_t)p * w) * 4, pictures[p] + ((size_t)(y0 + y) * OW + x0) * 4, (size_t)w * 4);
    }
    savePNG(path, out, w * count, h);
    free(out);
}

static int byValue(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return x < y ? -1 : x > y;
}

// --- A dump of the game (`GRAPHICS_LAYER_BETWEEN_DUMP`, metal4_frames_between.m) ------------------------------

static id<MTLTexture> textureFromFile(NSString *path, MTLPixelFormat format, int width, int height, NSUInteger bytesOfATexel, MTLTextureUsage usage) {
    NSData *data = [NSData dataWithContentsOfFile:path];
    if (data.length != (NSUInteger)width * height * bytesOfATexel) {
        fprintf(stderr, "%s: %lu bytes, %lu awaited\n", path.UTF8String, (unsigned long)data.length, (unsigned long)((NSUInteger)width * height * bytesOfATexel));
        stop("a file of the dump is not whole");
    }
    id<MTLTexture> texture = textureOf(format, width, height, usage, true);
    [texture replaceRegion:MTLRegionMake2D(0, 0, width, height) mipmapLevel:0 withBytes:data.bytes bytesPerRow:(NSUInteger)width * bytesOfATexel];
    return texture;
}

// Any picture as 8-bit sRGB bytes, for numbers and files.
static void shownBytes(Drawing *drawing, id<MTLTexture> picture, id<MTLTexture> eight, id<MTLTexture> shared, uint8_t *bytes) {
    commit(^(id<MTL4CommandBuffer> commandBuffer) {
        drawing->sceneNumber = (drawing->sceneNumber + 1) % SLOTS;
        Scene scene = {.flags = given.linear ? 4 : 0};
        ((Scene *)drawing->scenes.contents)[drawing->sceneNumber] = scene;
        MTL4RenderPassDescriptor *pass = [MTL4RenderPassDescriptor new];
        pass.colorAttachments[0].texture = eight;
        pass.colorAttachments[0].loadAction = MTLLoadActionDontCare;
        pass.colorAttachments[0].storeAction = MTLStoreActionStore;
        id<MTL4RenderCommandEncoder> encoder = [commandBuffer renderCommandEncoderWithDescriptor:pass];
        [encoder barrierAfterQueueStages:MTLStageAll beforeStages:MTLStageAll visibilityOptions:MTL4VisibilityOptionDevice];
        [encoder setRenderPipelineState:drawing->copy];
        [encoder setViewport:(MTLViewport){0, 0, eight.width, eight.height, 0, 1}];
        [drawing->table setAddress:drawing->scenes.gpuAddress + drawing->sceneNumber * sizeof(Scene) atIndex:0];
        [drawing->table setTexture:picture.gpuResourceID atIndex:0];
        [encoder setArgumentTable:drawing->table atStages:MTLRenderStageFragment];
        [encoder drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
        [encoder endEncoding];
    });
    readBack(eight, shared, bytes);
}

// Metal's interpolator and ours on the frames of a dump: ours against Metal's, there being no true middle frame.
static int real(NSString *folder, NSString *out, Drawing *drawing) {
    NSMutableArray<NSDictionary *> *frames = [NSMutableArray array];
    for (NSString *name in [[NSFileManager defaultManager] contentsOfDirectoryAtPath:folder error:nil]) {
        if (![name hasSuffix:@".json"]) continue;
        NSData *data = [NSData dataWithContentsOfFile:[folder stringByAppendingPathComponent:name]];
        NSDictionary *frame = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:nil] : nil;
        if ([frame isKindOfClass:[NSDictionary class]]) [frames addObject:frame];
    }
    [frames sortUsingComparator:^NSComparisonResult(NSDictionary *a, NSDictionary *b) { return [a[@"present"] compare:b[@"present"]]; }];
    if (frames.count < 2 || frames.count > 64) stop("the dump holds fewer than two frames, or more than 64");
    [[NSFileManager defaultManager] createDirectoryAtPath:out withIntermediateDirectories:YES attributes:nil error:nil];
    NSDictionary *first = frames[0];
    OW = [first[@"width"] intValue], OH = [first[@"height"] intValue], IW = [first[@"depth_width"] intValue], IH = [first[@"depth_height"] intValue];
    if (OW < 64 || OH < 64 || IW < 64 || IH < 64 || OW > 8192 || OH > 8192 || IW > OW || IH > OH) stop("sizes of the dump");
    given.colour = [first[@"colour_format"] unsignedIntegerValue];
    given.motion = [first[@"motion_format"] unsignedIntegerValue];
    // The depth alone was dumped: 32-bit floats of a depth and stencil format, as a depth texture.
    NSUInteger dumpedDepth = [first[@"depth_format"] unsignedIntegerValue];
    given.depth = dumpedDepth == MTLPixelFormatDepth32Float_Stencil8 || dumpedDepth == MTLPixelFormatDepth32Float ? MTLPixelFormatDepth32Float : MTLPixelFormatR32Float;
    if (getenv("PLAIN_DEPTH")) given.depth = MTLPixelFormatR32Float;
    given.linear = given.colour == MTLPixelFormatRGBA16Float || given.colour == MTLPixelFormatRG11B10Float || given.colour == MTLPixelFormatRGBA8Unorm_sRGB ||
                   given.colour == MTLPixelFormatBGRA8Unorm_sRGB;
    NSUInteger ofColour = [[[NSFileManager defaultManager] attributesOfItemAtPath:[NSString stringWithFormat:@"%@/%@-colour.raw", folder, first[@"present"]] error:nil] fileSize] /
                          ((NSUInteger)OW * OH);
    NSUInteger ofMotion = [[[NSFileManager defaultManager] attributesOfItemAtPath:[NSString stringWithFormat:@"%@/%@-motion.raw", folder, first[@"present"]] error:nil] fileSize] /
                          ((NSUInteger)IW * IH);
    printf("dump: %lu frames, picture %d x %d format %lu, depth %d x %d format %lu, motion format %lu\n", (unsigned long)frames.count, OW, OH,
           (unsigned long)given.colour, IW, IH, (unsigned long)dumpedDepth, (unsigned long)given.motion);
    const MTLTextureUsage all = MTLTextureUsageShaderRead | MTLTextureUsageShaderWrite | MTLTextureUsageRenderTarget, read = MTLTextureUsageShaderRead;
    id<MTLTexture> made = textureOf(given.colour, OW, OH, all, false), eight = textureOf(MTLPixelFormatRGBA8Unorm, OW, OH, all, false);
    id<MTLTexture> shared = textureOf(MTLPixelFormatRGBA8Unorm, OW, OH, read, true);
    Own own = ownMade();
    Own *owns = &own;
    size_t byteCount = (size_t)OW * OH * 4;
    uint8_t *ofMetals = malloc(byteCount), *ofOwn = malloc(byteCount), *ofBefore = malloc(byteCount), *ofNow = malloc(byteCount), *ofGames = malloc(byteCount);
    id<MTL4FXFrameInterpolator> metals = nil;
    id<MTLTexture> colourBefore = nil, depthBefore = nil, motionBefore = nil;
    long long presentBefore = -10;
    printf("ours against Metal's: PSNR dB / SSIM / %% of texels more than 24 off / mean error (8-bit, as shown)\n");
    for (NSDictionary *frame in frames) {
        long long present = [frame[@"present"] longLongValue];
        NSString *(^file)(NSString *) = ^(NSString *what) { return [NSString stringWithFormat:@"%@/%lld-%@.raw", folder, present, what]; };
        given.near = [frame[@"near"] floatValue], given.far = [frame[@"far"] floatValue], given.angle = [frame[@"vertical_angle"] floatValue];
        given.seconds = [frame[@"seconds"] floatValue], given.motionX = [frame[@"motion_scale_x"] floatValue], given.motionY = [frame[@"motion_scale_y"] floatValue];
        given.reversed = [frame[@"depth_is_reversed"] intValue];
        if (!(given.angle > 0.01f && given.angle < 3.0f)) given.angle = 0.87f;
        cameraBeforeThat = cameraBefore;
        cameraBefore = cameraNow;
        cameraNow = cameraOfTheDump(frame);
        readTheSunOfTheDump(frame);
        id<MTLTexture> colour = textureFromFile(file(@"colour"), given.colour, OW, OH, ofColour, read | MTLTextureUsageRenderTarget);
        id<MTLTexture> depth = textureFromFile(file(@"depth"), given.depth, IW, IH, 4, read | MTLTextureUsageRenderTarget);
        id<MTLTexture> motion = textureFromFile(file(@"motion"), given.motion, IW, IH, ofMotion, read);
        bool follows = present == presentBefore + 1 && ![frame[@"history_is_dropped"] boolValue];
        static int inBurst = 0;
        inBurst = follows ? inBurst + 1 : 0;
        // A new interpolator of Metal's for every burst; it is given every frame of the burst in turn.
        if (!follows) metals = metalsMade();
        id<MTL4FXFrameInterpolator> theMetals = metals;
        commit(^(id<MTL4CommandBuffer> commandBuffer) {
            encodeMetals(theMetals, commandBuffer, colour, motion, depth, made, given.seconds, !follows, 1);
        });
        if (follows) {
            shownBytes(drawing, made, eight, shared, ofMetals);
            id<MTLTexture> before = colourBefore, earlierDepth = depthBefore, earlierMotion = motionBefore;
            // OWN_TIMES=1: the same frame made eleven times over; the first wakes the GPU, the middle of the rest is said.
            if (getenv("OWN_TIMES")) {
                double times[10];
                for (int turn = 0; turn < 11; turn++) {
                    const double ms = commit(^(id<MTL4CommandBuffer> commandBuffer) {
                        encodeOwn(owns, commandBuffer, colour, before, motion, depth, earlierDepth, earlierMotion, made, 3);
                    });
                    if (turn) times[turn - 1] = ms;
                }
                qsort(times, 10, sizeof(double), byValue);
                printf("present %lld  ours on the GPU %.3f ms (least %.3f)\n", present, times[5], times[0]);
            }
            commit(^(id<MTL4CommandBuffer> commandBuffer) {
                encodeOwn(owns, commandBuffer, colour, before, motion, depth, earlierDepth, earlierMotion, made, 3);
            });
            shownBytes(drawing, made, eight, shared, ofOwn);
            shownBytes(drawing, colour, eight, shared, ofNow);
            shownBytes(drawing, colourBefore, eight, shared, ofBefore);
            Numbers numbers = numbersOf(ofOwn, ofMetals);
            printf("present %lld  ours against Metal's          %6.2f dB  %.4f  %6.3f %%  %.3f%s\n", present, numbers.psnr, numbers.ssim, numbers.wrong, numbers.mean,
                   inBurst < 2 ? "   (Metal's first made frame of a history: not a true one, do not judge by it)" : "");
            NSString *(^named)(NSString *) = ^(NSString *what) { return [NSString stringWithFormat:@"%@/%lld-%@.png", out, present, what]; };
            if ([[NSFileManager defaultManager] fileExistsAtPath:file(@"made")]) {
                id<MTLTexture> games = textureFromFile(file(@"made"), given.colour, OW, OH, ofColour, read);
                shownBytes(drawing, games, eight, shared, ofGames);
                Numbers same = numbersOf(ofOwn, ofGames);
                printf("present %lld  ours here against ours in the game %6.2f dB  %.4f  %6.3f %%  %.3f\n", present, same.psnr, same.ssim, same.wrong, same.mean);
                savePNG(named(@"made-in-the-game"), ofGames, OW, OH);
            }
            savePNG(named(@"before"), ofBefore, OW, OH);
            savePNG(named(@"now"), ofNow, OW, OH);
            savePNG(named(@"metal"), ofMetals, OW, OH);
            savePNG(named(@"own"), ofOwn, OW, OH);
            saveError(named(@"error-own-against-metal"), ofOwn, ofMetals);
            // Before, Metal's, ours, now: where ours and Metal's are farthest apart.
            const uint8_t *const side[COLUMNS] = {ofBefore, ofMetals, ofOwn, ofNow};
            saveTiles(named(@"tiles-farthest-apart"), side, ofOwn, ofMetals);
            if (getenv("SPOTS")) saveTiles(named(@"tiles-named"), side, NULL, ofMetals);
            // The player's car in the chase camera: the lower middle of the picture, or `CAR="x0,y0,x1,y1"` in parts of it.
            float car[4] = {0.30f, 0.45f, 0.70f, 0.97f};
            if (getenv("CAR")) sscanf(getenv("CAR"), "%f,%f,%f,%f", &car[0], &car[1], &car[2], &car[3]);
            partX0 = (int)(car[0] * OW), partY0 = (int)(car[1] * OH), partX1 = (int)(car[2] * OW), partY1 = (int)(car[3] * OH);
            if (partX0 >= 0 && partY0 >= 0 && partX1 <= OW && partY1 <= OH && partX1 - partX0 >= TILE && partY1 - partY0 >= TILE) {
                Numbers ofCar = numbersOf(ofOwn, ofMetals);
                printf("present %lld  ours against Metal's, the car  %6.2f dB  %.4f  %6.3f %%  %.3f\n", present, ofCar.psnr, ofCar.ssim, ofCar.wrong, ofCar.mean);
                saveTiles(named(@"car-tiles-farthest-apart"), side, ofOwn, ofMetals);
                const uint8_t *const two[2] = {ofMetals, ofOwn};
                saveThePart(named(@"car-metal-and-own"), two, 2);
            }
            partX0 = partY0 = 0, partX1 = partY1 = 1 << 20;
        }
        colourBefore = colour, depthBefore = depth, motionBefore = motion, presentBefore = present;
    }
    return 0;
}

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc < 3) stop("frames-between look <picture.png> <folder> | time <picture.png> [count]");
        bool look = strcmp(argv[1], "look") == 0;
        // `PICTURE=2560x1440`: the made scene at another size of the picture (depth and motion stay 1344 x 756).
        if (getenv("PICTURE")) sscanf(getenv("PICTURE"), "%dx%d", &OW, &OH);
        if (OW < 64 || OH < 64 || OW > 4096 || OH > 4096) stop("PICTURE out of bounds");
        device = MTLCreateSystemDefaultDevice();
        queue = [device newMTL4CommandQueue];
        residency = [device newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:nil];
        [queue addResidencySet:residency];
        if (![MTLFXFrameInterpolatorDescriptor supportsMetal4FX:device]) stop("no interpolator for Metal 4 on this device");

        Drawing drawing = {0};
        id<MTLLibrary> sceneLibrary = libraryOf(sceneSource, false);
        drawing.colour = renderPipeline(sceneLibrary, @"corner", @"colourOfTheScene", MTLPixelFormatRGBA8Unorm, MTLPixelFormatInvalid);
        drawing.depth = renderPipeline(sceneLibrary, @"corner", @"depthOfTheScene", MTLPixelFormatRG16Float, MTLPixelFormatDepth32Float);
        MTLDepthStencilDescriptor *depthDescriptor = [MTLDepthStencilDescriptor new];
        depthDescriptor.depthWriteEnabled = YES;
        depthDescriptor.depthCompareFunction = MTLCompareFunctionAlways;
        drawing.depthState = [device newDepthStencilStateWithDescriptor:depthDescriptor];
        drawing.table = tableOf(1, 1);
        drawing.scenes = bufferOf(SLOTS * sizeof(Scene), true);
        drawing.copy = renderPipeline(sceneLibrary, @"corner", @"copyOfAPicture", MTLPixelFormatRGBA8Unorm, MTLPixelFormatInvalid);
        if (strcmp(argv[1], "real") == 0) {
            if (argc < 4) stop("frames-between real <folder of the dump> <folder for pictures>");
            return real(@(argv[2]), @(argv[3]), &drawing);
        }
        drawing.picture = pictureFrom(argv[2]);

        const MTLTextureUsage all = MTLTextureUsageShaderRead | MTLTextureUsageShaderWrite | MTLTextureUsageRenderTarget;
        for (int i = 0; i < FRAMES; i++) {
            colours[i] = textureOf(MTLPixelFormatRGBA8Unorm, OW, OH, all, false);
            depths[i] = textureOf(MTLPixelFormatDepth32Float, IW, IH, MTLTextureUsageShaderRead | MTLTextureUsageRenderTarget, false);
            motions[i] = textureOf(MTLPixelFormatRG16Float, IW, IH, all, false);
        }
        id<MTLTexture> truth = textureOf(MTLPixelFormatRGBA8Unorm, OW, OH, all, false), made = textureOf(MTLPixelFormatRGBA8Unorm, OW, OH, all, false);
        id<MTLTexture> kept = textureOf(MTLPixelFormatRGBA8Unorm, OW, OH, MTLTextureUsageShaderRead, false);
        id<MTLTexture> shared = textureOf(MTLPixelFormatRGBA8Unorm, OW, OH, MTLTextureUsageShaderRead, true);
        Own own = ownMade();
        Old old = oldMade();
        id<MTL4FXFrameInterpolator> metals = metalsMade();
        [residency commit];
        Drawing *draws = &drawing;
        Own *owns = &own;
        Old *olds = &old;
        const float dt = 0.04f, start = 0.4f;
        float sign = getenv("SIGN") ? (float)atof(getenv("SIGN")) : 1;

        void (^drawFrames)(const Way *) = ^(const Way *way) {
            for (int i = 0; i < FRAMES; i++) {
                float time = start + dt * i;
                commit(^(id<MTL4CommandBuffer> commandBuffer) {
                    drawColour(draws, commandBuffer, sceneOf(way, time, dt, OW, OH, i, false), colours[i]);
                    drawDepth(draws, commandBuffer, sceneOf(way, time, dt, IW, IH, i, getenv("NOJITTER") == NULL), motions[i], depths[i]);
                });
            }
        };

        if (strcmp(argv[1], "dump") == 0) {
            if (argc < 4) stop("no folder");
            NSString *folder = @(argv[3]);
            [[NSFileManager defaultManager] createDirectoryAtPath:folder withIntermediateDirectories:YES attributes:nil error:nil];
            drawFrames(&ways[0]);
            uint8_t *bytes = malloc((size_t)OW * OH * 4);
            id<MTLBuffer> small = bufferOf((NSUInteger)IW * IH * 4, true);
            for (int i = 0; i < 3; i++) {
                readBack(colours[i], shared, bytes);
                [[NSData dataWithBytes:bytes length:(NSUInteger)OW * OH * 4] writeToFile:[NSString stringWithFormat:@"%@/%d-colour.raw", folder, 3200 + i] atomically:NO];
                for (int part = 0; part < 2; part++) {
                    id<MTLTexture> from = part ? motions[i] : depths[i];
                    commit(^(id<MTL4CommandBuffer> commandBuffer) {
                        id<MTL4ComputeCommandEncoder> encoder = behindABarrier(commandBuffer);
                        [encoder copyFromTexture:from sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0, 0, 0) sourceSize:MTLSizeMake(IW, IH, 1) toBuffer:small
                               destinationOffset:0 destinationBytesPerRow:(NSUInteger)IW * 4 destinationBytesPerImage:(NSUInteger)IW * IH * 4];
                        [encoder endEncoding];
                    });
                    [[NSData dataWithBytes:small.contents length:small.length] writeToFile:[NSString stringWithFormat:@"%@/%d-%s.raw", folder, 3200 + i, part ? "motion" : "depth"]
                                                                                atomically:NO];
                }
                NSString *said = [NSString stringWithFormat:@"{\"present\": %d, \"burst\": 0, \"in_burst\": %d, \"width\": %d, \"height\": %d, \"colour_format\": 70, \"depth_width\": %d, "
                                                            @"\"depth_height\": %d, \"depth_format\": 252, \"depth_bytes_of_a_texel\": 4, \"motion_format\": 65, \"near\": 0.1, \"far\": 10000, "
                                                            @"\"vertical_angle\": %.9g, \"seconds\": 0.04, \"motion_scale_x\": %d, \"motion_scale_y\": %d, \"depth_is_reversed\": 1, "
                                                            @"\"history_is_dropped\": 0, \"jitter\": \"not told\", \"written\": \"colour depth motion \"}\n",
                                                            3200 + i, i, OW, OH, IW, IH, 50.0 * M_PI / 180, IW, IH];
                [said writeToFile:[NSString stringWithFormat:@"%@/%d.json", folder, 3200 + i] atomically:YES encoding:NSUTF8StringEncoding error:nil];
            }
            return 0;
        }
        if (!look) {
            int count = argc > 3 ? atoi(argv[3]) : 100;
            if (count < 10) count = 10;
            if (count > 200) count = 200;
            drawFrames(&ways[0]);
            double *times[4];
            for (int i = 0; i < 4; i++) times[i] = calloc(count, sizeof(double));
            for (int n = 0; n < count; n++) {
                int i = 1 + n % (FRAMES - 1);
                times[0][n] = commit(^(id<MTL4CommandBuffer> commandBuffer) {
                    encodeMetals(metals, commandBuffer, colours[i], motions[i], depths[i], made, dt, n == 0, sign);
                });
                times[1][n] = commit(^(id<MTL4CommandBuffer> commandBuffer) {
                    encodeOwn(owns, commandBuffer, colours[i], colours[i - 1], motions[i], depths[i], depths[i - 1], motions[i - 1], made, 1);
                    id<MTL4ComputeCommandEncoder> keeps = behindABarrier(commandBuffer);
                    copyWhole(keeps, colours[i], kept);
                    [keeps endEncoding];
                });
                times[2][n] = commit(^(id<MTL4CommandBuffer> commandBuffer) {
                    encodeOld(olds, commandBuffer, colours[i], colours[i - 1], motions[i], depths[i], depths[i - 1], made);
                    id<MTL4ComputeCommandEncoder> keeps = behindABarrier(commandBuffer);
                    copyWhole(keeps, colours[i], kept);
                    [keeps endEncoding];
                });
                // Ten of ours in one commit: the GPU is awake for all but the first.
                times[3][n] = commit(^(id<MTL4CommandBuffer> commandBuffer) {
                    for (int k = 0; k < 10; k++) {
                        encodeOwn(owns, commandBuffer, colours[i], colours[i - 1], motions[i], depths[i], depths[i - 1], motions[i - 1], made, 1);
                        id<MTL4ComputeCommandEncoder> keeps = behindABarrier(commandBuffer);
                        copyWhole(keeps, colours[i], kept);
                        [keeps endEncoding];
                    }
                }) / 10;
            }
            const char *names[4] = {"Metal's interpolator", "ours (with the copy of the picture)", "the old one of ours (with the copy)", "ours, ten in a commit, each"};
            for (int i = 0; i < 4; i++) {
                qsort(times[i], count, sizeof(double), byValue);
                printf("%-40s %.2f ms (%.2f to %.2f), %d times\n", names[i], times[i][count / 2], times[i][count / 10], times[i][count * 9 / 10], count);
            }
            return 0;
        }

        if (argc < 4) stop("no folder");
        NSString *folder = @(argv[3]);
        [[NSFileManager defaultManager] createDirectoryAtPath:folder withIntermediateDirectories:YES attributes:nil error:nil];
        size_t byteCount = (size_t)OW * OH * 4;
        uint8_t *ofTruth = malloc(byteCount), *ofMetals = malloc(byteCount), *ofOwn = malloc(byteCount), *ofOld = malloc(byteCount), *ofBefore = malloc(byteCount),
                *ofNow = malloc(byteCount), *ofBlend = malloc(byteCount);
        const int shownFrame = getenv("FRAME") ? atoi(getenv("FRAME")) : 3;
        printf("against the true middle frame: PSNR dB / SSIM / %% of texels more than 24 off / mean error; then ours against Metal's\n");
        // `HARD=1`: the eight scenes of the camera round the figure alone, and at the end one line to rank a variant by.
        const bool hard = getenv("HARD") != NULL;
        double worstGap = 99, sumOfGaps = 0, worstWhole = 99;
        const char *worstIn = "", *worstWholeIn = "";
        int hardCount = 0;
        for (int w = 0; w < WAY_COUNT; w++) {
            const Way *way = &ways[w];
            if (getenv("WAY") && strcmp(getenv("WAY"), way->name) != 0) continue;
            if (hard && !(way->flags & 8)) continue;
            drawFrames(way);
            // A new interpolator of Metal's for every scene, and its first made frame is not counted: the layer shows none
            // for the first picture of a history either.
            id<MTL4FXFrameInterpolator> metals = metalsMade();
            Numbers sums[5] = {{0}}, ofFigure[3] = {{0}};
            for (int i = 0; i < FRAMES; i++) {
                // Metal's interpolator keeps the picture before itself: it is given every frame in turn.
                commit(^(id<MTL4CommandBuffer> commandBuffer) {
                    encodeMetals(metals, commandBuffer, colours[i], motions[i], depths[i], made, dt, i == 0, sign);
                });
                if (i < 2) continue;
                readBack(made, shared, ofMetals);
                commit(^(id<MTL4CommandBuffer> commandBuffer) {
                    drawColour(draws, commandBuffer, sceneOf(way, start + dt * i - dt * (getenv("PHASE") ? (float)atof(getenv("PHASE")) : 0.5f), dt, OW, OH, i, false), truth);
                });
                readBack(truth, shared, ofTruth);
                cameraNow = cameraOfTheEye(eyeAt(way, start + dt * i));
                cameraBefore = cameraOfTheEye(eyeAt(way, start + dt * (i - 1)));
                cameraBeforeThat = cameraOfTheEye(eyeAt(way, start + dt * (i - 2)));
                sunIsTold = (way->flags & 256) != 0;
                commit(^(id<MTL4CommandBuffer> commandBuffer) {
                    encodeOwn(owns, commandBuffer, colours[i], colours[i - 1], motions[i], depths[i], depths[i - 1], motions[i - 1], made, 3);
                });
                readBack(made, shared, ofOwn);
                if (owns->flowIsOn && getenv("FLOW_SHOW") && i == shownFrame) showTheFlow(owns);
                commit(^(id<MTL4CommandBuffer> commandBuffer) {
                    encodeOld(olds, commandBuffer, colours[i], colours[i - 1], motions[i], depths[i], depths[i - 1], made);
                });
                readBack(made, shared, ofOld);
                readBack(colours[i], shared, ofNow);
                readBack(colours[i - 1], shared, ofBefore);
                for (size_t b = 0; b < byteCount; b++) ofBlend[b] = (uint8_t)((ofNow[b] + ofBefore[b] + 1) / 2);
                const uint8_t *compared[5] = {ofMetals, ofOwn, ofOld, ofBlend, ofOwn};
                for (int c = 0; c < 5; c++) {
                    Numbers numbers = numbersOf(compared[c], c == 4 ? ofMetals : ofTruth);
                    sums[c].psnr += numbers.psnr, sums[c].ssim += numbers.ssim, sums[c].wrong += numbers.wrong, sums[c].mean += numbers.mean;
                }
                NSString *(^named)(NSString *) = ^(NSString *what) { return [NSString stringWithFormat:@"%@/%s-%@.png", folder, way->name, what]; };
                // The figure the camera goes round, and the ground about its feet: the middle of the picture, apart.
                if (way->flags & 8) {
                    partX0 = (int)(0.36f * OW), partY0 = (int)(0.38f * OH), partX1 = (int)(0.64f * OW), partY1 = OH;
                    const uint8_t *three[3] = {ofMetals, ofOwn, ofOwn};
                    for (int c = 0; c < 3; c++) {
                        Numbers numbers = numbersOf(three[c], c == 2 ? ofMetals : ofTruth);
                        ofFigure[c].psnr += numbers.psnr, ofFigure[c].ssim += numbers.ssim, ofFigure[c].wrong += numbers.wrong, ofFigure[c].mean += numbers.mean;
                    }
                    if (i == shownFrame) {
                        // Truth, Metal's, ours; then how far Metal's and ours are from the truth, four times as bright.
                        uint8_t *offMetals = malloc(byteCount), *offOwn = malloc(byteCount);
                        for (size_t at = 0; at < byteCount; at++) {
                            int m = abs(ofMetals[at] - ofTruth[at]) * 4, o = abs(ofOwn[at] - ofTruth[at]) * 4;
                            offMetals[at] = at % 4 == 3 ? 255 : (uint8_t)(m > 255 ? 255 : m), offOwn[at] = at % 4 == 3 ? 255 : (uint8_t)(o > 255 ? 255 : o);
                        }
                        const uint8_t *const beside[5] = {ofTruth, ofMetals, ofOwn, offMetals, offOwn};
                        saveThePart(named(@"figure-truth-metal-own"), beside, 5);
                        free(offMetals), free(offOwn);
                    }
                    partX0 = partY0 = 0, partX1 = partY1 = 1 << 20;
                }
                if (i != shownFrame || getenv("FIGURE_ONLY")) continue;
                savePNG(named(@"truth"), ofTruth, OW, OH);
                savePNG(named(@"metal"), ofMetals, OW, OH);
                savePNG(named(@"own"), ofOwn, OW, OH);
                savePNG(named(@"old"), ofOld, OW, OH);
                saveError(named(@"error-metal"), ofMetals, ofTruth);
                saveError(named(@"error-own"), ofOwn, ofTruth);
                saveError(named(@"error-old"), ofOld, ofTruth);
                const uint8_t *const side[COLUMNS] = {ofTruth, ofMetals, ofOwn, ofOld};
                saveTiles(named(@"tiles-worst-of-own"), side, ofOwn, ofTruth);
                saveTiles(named(@"tiles-worst-of-metal"), side, ofMetals, ofTruth);
                if (getenv("SPOTS")) saveTiles(named(@"tiles-named"), side, NULL, ofTruth);
            }
            const char *names[5] = {"Metal's", "ours", "old ours", "plain blend", "ours against Metal's"};
            for (int c = 0; c < 5; c++) {
                int n = FRAMES - 2;
                printf("%-7s %-22s %6.2f dB  %.4f  %6.3f %%  %.3f\n", way->name, names[c], sums[c].psnr / n, sums[c].ssim / n, sums[c].wrong / n, sums[c].mean / n);
            }
            const char *ofTheFigure[3] = {"the figure, Metal's", "the figure, ours", "the figure, ours against Metal's"};
            for (int c = 0; c < 3 && (way->flags & 8); c++) {
                int n = FRAMES - 2;
                printf("%-7s %-32s %6.2f dB  %.4f  %6.3f %%  %.3f\n", way->name, ofTheFigure[c], ofFigure[c].psnr / n, ofFigure[c].ssim / n, ofFigure[c].wrong / n, ofFigure[c].mean / n);
            }
            if (way->flags & 8) {
                int n = FRAMES - 2;
                double gap = (ofFigure[1].psnr - ofFigure[0].psnr) / n, whole = (sums[1].psnr - sums[0].psnr) / n;
                printf("table %-17s figure: Metal's %5.2f ours %5.2f (%+.2f)   whole: Metal's %5.2f ours %5.2f (%+.2f)\n", way->name, ofFigure[0].psnr / n, ofFigure[1].psnr / n, gap,
                       sums[0].psnr / n, sums[1].psnr / n, whole);
                sumOfGaps += gap, hardCount++;
                if (gap < worstGap) worstGap = gap, worstIn = way->name;
                if (whole < worstWhole) worstWhole = whole, worstWholeIn = way->name;
            }
        }
        if (hard && hardCount > 0) {
            // The time of ours on the last scene's frames, with the copy of the picture, as `time` takes it.
            enum { TIMES = 40 };
            double times[TIMES];
            for (int n = 0; n < TIMES; n++) {
                int i = 1 + n % (FRAMES - 1);
                times[n] = commit(^(id<MTL4CommandBuffer> commandBuffer) {
                    encodeOwn(owns, commandBuffer, colours[i], colours[i - 1], motions[i], depths[i], depths[i - 1], motions[i - 1], made, 1);
                    id<MTL4ComputeCommandEncoder> keeps = behindABarrier(commandBuffer);
                    copyWhole(keeps, colours[i], kept);
                    [keeps endEncoding];
                });
            }
            qsort(times, TIMES, sizeof(double), byValue);
            printf("summary %s: worst figure gap to Metal's %+.2f dB (%s), mean %+.2f dB over %d scenes, worst whole picture %+.2f dB (%s), ours %.2f ms\n",
                   getenv("VARIANT") ? getenv("VARIANT") : "plain", worstGap, worstIn, sumOfGaps / hardCount, hardCount, worstWhole, worstWholeIn, times[TIMES / 2]);
        }
        return 0;
    }
}
