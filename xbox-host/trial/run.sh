#!/bin/zsh
# trial/run.sh [program]: builds the host without its graphics and runs the trial program under Wine in
# the game's place, in a prefix of its own. No window, no GPU.
# With the path of a program it also looks whether that program's imports are all there.
#   WINE         the wine to run
#   LLVM_MINGW   its bin folder has x86_64-w64-mingw32-clang
#   LIGHT_PACKS  the folder of the light packs; with GAME, the folder of the game, one of the
#                game's archives is read too
#   SAVES_FROM   saves of the host before this one, copied into a run folder that has none
#   WINDOWS_SDK  as in build.sh
set -e
host=${0:A:h:h}
root=${host:h}
folder=$root/target/trial
MORE_MODULES=$host/trial/modules.txt $host/build.sh $folder/host --features without-the-layer
cd $root
CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=$LLVM_MINGW/bin/x86_64-w64-mingw32-clang \
CC_x86_64_pc_windows_gnullvm=$LLVM_MINGW/bin/x86_64-w64-mingw32-clang \
AR_x86_64_pc_windows_gnullvm=$LLVM_MINGW/bin/llvm-ar \
CFLAGS_x86_64_pc_windows_gnullvm=-fms-extensions \
CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_RUSTFLAGS=-Ctarget-feature=+crt-static \
    cargo build -p host-trial --target x86_64-pc-windows-gnullvm
[[ -n $LIGHT_PACKS ]] && ln -sf ${GAME:?the folder of the game}/navmeshes.rpf target/x86_64-pc-windows-gnullvm/debug/
exec cargo run --release -p host-launcher -- \
    --wine $WINE --host $folder/host --run $folder ${LIGHT_PACKS:+--light-packs} $LIGHT_PACKS ${SAVES_FROM:+--saves-from} $SAVES_FROM target/x86_64-pc-windows-gnullvm/debug/host-trial.exe "$@"
