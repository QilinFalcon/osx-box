#!/bin/zsh
# warmpair.sh <tag> [threads only for scene]: one spot.sh run (day and night street) with real CPU time per thread (cputhreads.js, 8 s, up to 3 tries) and the load of the whole Mac, taken twice in the night scene: 60 s and 115 s in. Output data/<tag>.threads. No stand-in, no tracing.
setopt nobgnice; cd ${0:A:h}; T=$1; rm -f data/$T.threads data/$T.scenes
export PLAIN=1 OPT=3 UNITS=16 WINMAC_METAL_CPU_TIMES=1 WINMAC_AB_AFTER=1 TIMES=off ARM=1 WINMAC_AB=none:20
./spot.sh $T > data/$T.out 2>&1 & S=$!
while kill -0 $S 2>/dev/null; do
  N=$(awk '$2=="downtown-night"{print $1}' data/$T.scenes 2>/dev/null); E=$(( $(date +%s) - ${N:-9999999999} ))
  for a in 60 115; do if (( E >= a && E < a + 4 )); then echo "== $a s into the night $(date +%T)" >> data/$T.threads; for k in 1 2 3; do node cputhreads.js 8 >> data/$T.threads 2>&1 && break; done; top -l 2 -s 3 -n 0 | grep "CPU usage" | tail -1 >> data/$T.threads; fi; done
  sleep 1
done
wait $S; exit $?
