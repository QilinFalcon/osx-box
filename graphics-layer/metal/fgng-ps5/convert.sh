#!/bin/zsh
# convert.sh: the motion passes in shaders/ (GLSL compute) to Metal source in metal/, one file a pass.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Needs glslang and spirv-cross (Homebrew has both). glslang makes SPIR-V, spirv-cross makes Metal source whose kernel
# is `main0` and whose buffer, texture and sampler numbers are the GLSL bindings: what the layer's `buildFgngFrom`
# expects.
#
# The last pass is built with its rule flags as a constant, so the compiler drops every rule that is off: the number
# below must be the one `encodeFgngBefore` sends (metal4_frames_between.m), with its bit 1 (the frame before is there).
here=${0:A:h}
rules=$(( 1 | 0x400000 | 0x4000000 | 0x1000000 | 0x800000 | 0x10000000 | (10 << 16) ))
work=$(mktemp -d)
bad=0
while read name file flags; do
    glslang -V --quiet -S comp ${=flags} -I$here/shaders/motion -I$here/shaders/common -o $work/$name.spv $here/shaders/motion/$file || { bad=1; continue; }
    spirv-cross --msl --msl-version 30000 --msl-decoration-binding --output $here/metal/$name.metal $work/$name.spv || { bad=1; continue; }
    print "$name: $(wc -l < $here/metal/$name.metal | tr -d ' ') lines"
done <<END
prep clear.comp -DPREP=1
keys scatter.comp
write scatter.comp -DWRITE=1
down down.comp
up up.comp
holes holes.comp
resolve resolve.comp -DNG_FLAGS_CONST=${rules}u -DNG_UI_CONST=1
END
rm -rf $work
exit $bad
