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
layout=3
# clear.comp and scatter.comp are not built: the layer's own first pass (metal4_frames_between.m, `snapOfTheFrame`)
# takes the snapshot, dilates and scatters in one, and there is no buffer of keys (common/ng_motion.glsl, cell_word).
rm -f $here/metal/prep.metal $here/metal/keys.metal $here/metal/write.metal $here/metal/resolve-drawn.metal
work=$(mktemp -d)
bad=0
while read name file flags; do
    glslang -V --quiet -S comp ${=flags} -I$here/shaders/motion -I$here/shaders/common -o $work/$name.spv $here/shaders/motion/$file || { bad=1; continue; }
    spirv-cross --msl --msl-version 30000 --msl-decoration-binding --output $work/$name.metal $work/$name.spv || { bad=1; continue; }
    # The layer says which buffers it hands the passes (FGNG_LAYOUT, buildFgngFrom). A host built before a change of
    # them does not say this number: the pass is not built there and that host goes on with the layer's own frames,
    # instead of running a pass on buffers it does not hand over. Raise the number with every such change.
    { print "#if !defined(FGNG_LAYOUT) || FGNG_LAYOUT != $layout"
      print "#error these passes are for a layer that hands them the buffers of layout $layout: build the host anew"
      print "#endif"
      cat $work/$name.metal } > $here/metal/$name.metal
    print "$name: $(wc -l < $here/metal/$name.metal | tr -d ' ') lines"
done <<END
down down.comp
up up.comp
holes holes.comp
resolve resolve.comp -DNG_FLAGS_CONST=${rules}u -DNG_UI_CONST=1
END
rm -rf $work
exit $bad
