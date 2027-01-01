#!/bin/zsh
# build-library.sh <folder> <clang for arm64ec Windows>: the layer's native library, as Wine
# finds it when <folder> is on WINEDLLPATH: aarch64-unix/graphics_layer_metal.so and
# aarch64-windows/graphics_layer_metal.dll.
set -e
folder=${1:?usage: build-library.sh <folder> <windows clang>}
windows_clang=${2:?usage: build-library.sh <folder> <windows clang>}
native=${0:A:h}/native
native_half=$folder/aarch64-unix/graphics_layer_metal.so
windows_half=$folder/aarch64-windows/graphics_layer_metal.dll
mkdir -p ${native_half:h} ${windows_half:h}

sources=($native/(library|metal4)*.m)
sources=(${sources:#*_compare.m})
# FSR 4 beside Metal's scaler (native/metal4_upscale_fsr4.h), where the port's sources lie in the folder
# GRAPHICS_LAYER_FSR4_SOURCES names, or in local/toolchain/fsr4 (fsr4-prepare.sh unpacks them). Without them the
# library has no FSR 4.
fsr4=()
prepared=${GRAPHICS_LAYER_FSR4_SOURCES:-${0:A:h:h:h}/local/toolchain/fsr4}
if [[ -f $prepared/src/fsr41x/fsr411_runtime.h ]]; then
    port=$prepared/src
    xcrun clang++ -arch arm64 -std=c++17 -mmacosx-version-min=27.0 -O2 -fobjc-arc -fvisibility=hidden \
        -I$port/fsr41x -I$port/common -I$port -I$port/live -c $native/metal4_upscale_fsr4.mm -o ${native_half:h}/fsr4.o
    fsr4=(-DGRAPHICS_LAYER_FSR4=1 ${native_half:h}/fsr4.o -lc++)
fi
xcrun clang -arch arm64 -mmacosx-version-min=27.0 -O2 -fobjc-arc -fvisibility=hidden -Wall -Wextra -Werror \
    -dynamiclib -install_name @rpath/graphics_layer_metal.so -o $native_half.new $sources $fsr4 \
    -framework Metal -framework MetalFX -framework QuartzCore -framework AppKit -framework Foundation \
    -framework AVFoundation -framework CoreMedia -framework CoreVideo -framework IOSurface
codesign -s ${WINE_SIGNING_IDENTITY:--} -f $native_half.new
mv -f $native_half.new $native_half

# Under its own name from the start: the name goes into the file.
building=$(mktemp -d $folder/stub.XXXXXX)
trap 'rm -rf "${building:?}"' EXIT
$windows_clang -O2 -shared -o $building/graphics_layer_metal.dll $native/library_stub.c
# Wine takes a module for one of its own by this mark, which must end before the PE header.
header_at=$(od -An -t u4 -j 60 -N 4 $building/graphics_layer_metal.dll | tr -d ' ')
(( header_at >= 96 )) || { echo "the PE header at $header_at lies in the mark" >&2; exit 1 }
{ printf 'Wine builtin DLL'; head -c 16 /dev/zero } | dd of=$building/graphics_layer_metal.dll bs=1 seek=64 conv=notrunc 2>/dev/null
mv -f $building/graphics_layer_metal.dll $windows_half
