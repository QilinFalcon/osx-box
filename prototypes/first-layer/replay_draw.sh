#!/bin/zsh
# replay_draw.sh [mask|depth|swizzle|winding|vertex]: the game's kept draws (KEEP, default work/draws) through our own code; a word breaks one thing on purpose.
set -e; D=${0:A:h}; O=$(mktemp -d); $(ls -d ~/.rustup/toolchains/1.98*/bin | head -1)/rustc --crate-type staticlib --edition 2024 -O -C panic=abort -o $O/libentries.a $D/mtl4_views.rs
for f in mtl4_lists mtl4_compute mtl4_render; do clang -O2 -fobjc-arc -c $D/$f.m -o $O/$f.o -Wno-arc-repeated-use-of-weak; done
clang++ -std=c++20 -O2 -fobjc-arc -framework Metal -framework Foundation $D/replay_draw.mm $O/*.o $O/libentries.a -o $O/replay
MTL_DEBUG_LAYER=1 $O/replay ${MSC_LIB:-$HOME/Downloads/winmac-arm64/target/msc/libmetalirconverter.dylib} ${KEEP:-$D/../work/draws} "$@"
