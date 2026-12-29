#!/bin/zsh
# queue-depth.sh: after run async1, the present depth A/B (1 against 2) and its control, one after the other.
cd ${0:A:h}
for i in {1..500}; do grep -qE '^finished|FAILED' data/async1.out 2>/dev/null && break; sleep 5; done; sleep 10
for t in "depth1 WINMAC_METAL_PRESENT_DEPTH=2:20" "depthctl none:20"; do set -- ${=t}
  pgrep -f 'winmac.exe run' >/dev/null && { echo "game still running before $1"; exit 1; }
  PLAIN=1 OPT=3 UNITS=16 TIMES=off WINMAC_METAL_CPU_TIMES=1 WINMAC_AB=$2 WINMAC_AB_AFTER=1 ./tour.sh $1 abstreet.luau > data/$1.out 2>&1; echo "== $1"; tail -1 data/$1.out; node absum.js $1; sleep 10
done
