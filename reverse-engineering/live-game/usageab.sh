#!/bin/zsh
# usageab.sh <switch> <value a> <value b> <tag>: a switch that only counts at start: four whole runs a, b, b, a (spot.sh each), results with abdry.js. About 30 minutes.
setopt nobgnice; cd ${0:A:h}; export PLAIN=1 OPT=3 UNITS=16 WINMAC_METAL_CPU_TIMES=1 TIMES=off ARM=1; unset STANDIN SGA_STANDIN_AB WINMAC_AB
i=0; for v in "$2" "$3" "$3" "$2"; do i=$((i+1)); while pgrep -f 'release/winmac.exe run' >/dev/null; do sleep 5; done; t=$4-$i-$v; export $1=$v; echo "== $t"; ./spot.sh $t > data/$t.out 2>&1 || { echo FAILED; tail -3 data/$t.out; exit 1; }; node abdry.js $t; done
