#!/bin/zsh
# replay_direct.sh <folders of directly made libraries, by commas> [word]: the kept dispatches (KEEP) through libraries of
# alone_directly, each with its <name>.layout beside it. L4_TIME=1: all folders in turn, timed. L4_WHICH=n: the folder compared.
# L4_DUMP=<folder>: what each dispatch wrote, to hold two folders against each other. L4_ONLY=<first digits>.
set -e; setopt pipefail nonomatch; D=${0:A:h}; O=${L4_OUT:-$(mktemp -d)}; mkdir -p $O
if [ ! -x $O/replay ]; then $(ls -d ~/.rustup/toolchains/1.98*/bin | head -1)/rustc --crate-type staticlib --edition 2024 -O -C panic=abort -o $O/libentries.a $D/mtl4_views.rs
for f in mtl4_lists mtl4_compute mtl4_render mtl4_rays; do clang -O2 -fobjc-arc -c $D/$f.m -o $O/$f.o -Wno-arc-repeated-use-of-weak; done
clang++ -std=c++20 -O2 -fobjc-arc -framework Metal -framework Foundation $D/replay_direct.mm $O/*.o $O/libentries.a -o $O/replay; fi
K=${KEEP:-$D/../../local/code-analysis/street1}; [ -n "$L4_BUILD" ] && exit 0
if [ -z "$L4_TIME" ]; then MTL_DEBUG_LAYER=${L4_DEBUG:-1} $O/replay "$@[1]" $K "$@[2,-1]"; exit; fi
for f in $K/${L4_ONLY}*-<->.txt; do L4_ONLY=${f:t:r} $O/replay "$@[1]" $K "$@[2,-1]"; done | awk '/^sum/{ms=$(NF-1); k=$0; sub(/ +[0-9.]+ ms$/,"",k); if(!(k in s)) o[++n]=k; s[k]+=ms; next} {print; fflush()} END{for(i=1;i<=n;i++) printf "%-28s %.3f ms\n",o[i],s[o[i]]}'
