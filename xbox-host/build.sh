#!/bin/zsh
# build.sh <folder> [cargo options]: the host as a Wine prefix takes it.
#   <folder>/system32   host.dll, the Xbox's modules, which only lead to it, and the Windows half
#                       of the layer's native library
#   <folder>/wine       for WINEDLLPATH: host.dll again and its macOS half, as Wine wants its pairs,
#                       and the layer's native library, unless the host is built without the layer
#   <folder>/host-converter     the program with Apple's shader converter, started by the macOS half
#   <folder>/host-ahead         converts the game's programs before a start
# MORE_MODULES may name another list like modules.txt.
# WINDOWS_SDK names the folder with the arm64ec libraries of Microsoft's C runtime and SDK,
# LLVM_MINGW the one whose bin folder has the arm64ec clang.
set -e
folder=${1:?usage: WINDOWS_SDK=<folder> build.sh <folder>}
sdk=${WINDOWS_SDK:?the folder with crt and sdk}
here=${0:A:h}
root=${here:h}
lld_link=${LLD_LINK:-/opt/homebrew/opt/lld/bin/lld-link}
windows=$folder/system32
mac=$folder/wine/aarch64-unix
mkdir -p $windows $mac $folder/wine/aarch64-windows

shift
cd $root
# Where cargo builds: its own choice when CARGO_TARGET_DIR names one.
target=${CARGO_TARGET_DIR:-target}
libraries=(-Clink-arg=/libpath:$sdk/{crt/lib/arm64ec,sdk/lib/ucrt/arm64,sdk/lib/um/arm64})
CARGO_TARGET_ARM64EC_PC_WINDOWS_MSVC_LINKER=$lld_link \
CARGO_TARGET_ARM64EC_PC_WINDOWS_MSVC_RUSTFLAGS="$libraries" \
CC_arm64ec_pc_windows_msvc=$LLVM_MINGW/bin/arm64ec-w64-mingw32-clang \
AR_arm64ec_pc_windows_msvc=$LLVM_MINGW/bin/llvm-ar \
CFLAGS_arm64ec_pc_windows_msvc="-U__x86_64__ -U_M_X64" \
    cargo build --release -p host --target arm64ec-pc-windows-msvc "$@"
cargo build --release -p host-native -p host-ahead

install -m 755 $target/release/libhost_native.dylib $mac/host.so
codesign -s ${WINE_SIGNING_IDENTITY:--} -f $mac/host.so
install -m 755 $target/release/{host-converter,host-ahead} $folder/

# Wine looks for a macOS half only of modules with this mark, which must end before the PE header.
host=$target/arm64ec-pc-windows-msvc/release/host.dll
header_at=$(od -An -t u4 -j 60 -N 4 $host | tr -d ' ')
(( header_at >= 96 )) || { echo "the PE header at $header_at lies in the mark" >&2; exit 1 }
install -m 755 $host $windows/host.dll
{ printf 'Wine builtin DLL'; head -c 16 /dev/zero } | dd of=$windows/host.dll bs=1 seek=64 conv=notrunc 2>/dev/null
cp $windows/host.dll $folder/wine/aarch64-windows/

if [[ "$*" != *without-the-layer* ]]; then
    graphics-layer/metal/build-library.sh $folder/wine $LLVM_MINGW/bin/arm64ec-w64-mingw32-clang
    # Wine finds the pair only when its Windows half lies in the prefix as well.
    cp $folder/wine/aarch64-windows/graphics_layer_metal.dll $windows/
fi

typeset -A exports
while read -r module name answer; do
    [[ -z $module || $module == \#* ]] && continue
    if [[ $name == @* ]]; then exports[$module]+=" -export:number${name#@}=$answer,$name,NONAME"
    else exports[$module]+=" -export:$name=$answer"; fi
done < <(cat $here/modules.txt $MORE_MODULES)
nothing=target/nothing.lib
[[ -f $nothing ]] || $lld_link -lib -machine:arm64ec -out:$nothing -def:<(print 'LIBRARY nothing\nEXPORTS\nnothing') -nologo
for module in ${(k)exports}; do
    $lld_link -nologo -machine:arm64ec -dll -noentry -noimplib -out:$windows/$module.dll ${=exports[$module]} $nothing
done
