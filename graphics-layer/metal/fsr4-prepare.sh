#!/bin/zsh
# fsr4-prepare.sh <folder>: the FSR 4 port (third-party/fsr4) unpacked into <folder>, with the Lite model's kernels
# and weights made for what this game gives an upscaler (reversed depth, motion of the drawn size and without the
# jitter, linear colour), for outputs up to 1920x1080 and above, with the exposure given and found by the scaler.
# About a minute the first time, nothing after that. Needs python3 and Xcode's Metal toolchain.
# The layer runs it from <folder> where GRAPHICS_LAYER_FSR4_ROOT names it (native/metal4_upscale_fsr4.h).
set -e
root=${1:?usage: fsr4-prepare.sh <folder>}
archive=${0:A:h:h:h}/third-party/fsr4/fsr4-mac-v4.7-crossover.zip
if [[ ! -f $root/src/fsr41x/fsr411_runtime.h ]]; then
    unpacked=$(mktemp -d ${root:h}/fsr4.XXXXXX)
    unzip -q $archive -d $unpacked
    rm -rf $root
    mv $unpacked/fsr4-mac-v4.7-crossover $root
    rmdir $unpacked
fi
[[ -f $root/build/.prepared-for-the-layer-1 ]] && exit 0
cd $root
for tier in 1080 2160; do
    for exposure_found in 0 1; do
        timeout 300 python3 -I -B tools/fsr412/compile_fsr412.py --root $root --builddir $root/build --res $tier \
            --depth-inverted 1 --low-res-mv 1 --jittered-mv 0 --colorspace 0 --auto-exposure $exposure_found --optimize 1 \
            --ultra-performance 0 --external-post-cnb 1 --lossy 0 --pixelization-fix 0 > /dev/null
    done
    timeout 300 python3 -I -B tools/fsr412/native_model.py --tier $tier --preset normal --outdir $root/build/fsr412_native_$tier \
        --profile int8-lite --root $root > /dev/null
done
touch $root/build/.prepared-for-the-layer-1
