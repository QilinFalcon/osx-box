#!/bin/zsh
# replay.sh [spoil|slot|swizzle|level|sampler]: the kept dispatches (KEEP, default work/keep) through our own code; a word breaks one thing on purpose.
set -e; setopt pipefail nonomatch; D=${0:A:h}; O=$(mktemp -d); $(ls -d ~/.rustup/toolchains/1.98*/bin | head -1)/rustc --crate-type staticlib --edition 2024 -O -C panic=abort -o $O/libentries.a $D/mtl4_views.rs
for f in mtl4_lists mtl4_compute mtl4_render mtl4_rays; do clang -O2 -fobjc-arc -c $D/$f.m -o $O/$f.o -Wno-arc-repeated-use-of-weak; done
clang++ -std=c++20 -O2 -fobjc-arc -framework Metal -framework Foundation $D/replay.mm $O/*.o $O/libentries.a -o $O/replay
LIB=${MSC_LIB:-$HOME/Downloads/winmac-arm64/target/msc/libmetalirconverter.dylib}; K=${KEEP:-$D/../work/keep}; [ -n "$L4_BUILD" ] && exit 0
if [ -z "$L4_TIME" ]; then MTL_DEBUG_LAYER=1 $O/replay $LIB $K "$@"; exit; fi
# Timing: one process a program, the first GPU error ends it all, and not while somebody uses the Mac (L4_HERE=1: anyway).
idle() { ioreg -c IOHIDSystem | awk -F'= ' '/HIDIdleTime/{print int($2/1e9);exit}'; }
for f in $K/${L4_ONLY}*-<->.txt; do [ -z "$L4_HERE" ] && [ "$(idle)" -lt 60 ] && { echo "stopped: the Mac is in use" >&2; exit 5; }
  L4_ONLY=${f:t:r} $O/replay $LIB $K "$@"; done | awk '/^sum/{ms=$(NF-1); k=$0; sub(/ +[0-9.]+ ms$/,"",k); if(!(k in s)) o[++n]=k; s[k]+=ms; next} {print; fflush()} END{for(i=1;i<=n;i++) printf "%-28s %.3f ms\n",o[i],s[o[i]]}'
