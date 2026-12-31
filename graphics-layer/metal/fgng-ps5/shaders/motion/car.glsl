// motion/car.glsl - the player's car, for the resolve's hold (hold.glsl).
// SPDX-License-Identifier: GPL-3.0-or-later
//
// The Mac layer's: the car is the same texel for every pixel of a frame, and the resolve looked for it at each one
// (five depths and their places, 3.7 million times). One thread of the holes pass (holes.comp, texel 0 0) looks
// for it now, with this same function, and leaves it in the UI state's words ST_CAR (which nothing else uses); the
// resolve reads the three words.
// Needs: depth_of().
#ifndef NG_CAR_GLSL
#define NG_CAR_GLSL

const uint ST_CAR = 1024u; // the car's texel (x, y) and its depth's bits, in the UI state

// the player's car: the nearest of five points across the screen at 62 % of its height. Its texel in the newer
// frame's snapshot.
ivec2 car_texel(out float depth)
{
    const int y = int(float(ng.render_size.y) * 0.62);
    ivec2 at = ivec2(int(float(ng.render_size.x) * 0.44), y);
    depth = -1.0;
    for (int j = 0; j < 5; j++) {
        const ivec2 q = ivec2(int(float(ng.render_size.x) * (0.44 + 0.03 * float(j))), y);
        const float d = depth_of(ng.cur, q);
        if (d > depth) {
            depth = d;
            at = q;
        }
    }
    return at;
}

#endif
