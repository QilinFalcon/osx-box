#!/bin/zsh
# street-still.sh <tag> <switches...>: the road of road.sh without traffic, halted at the same two metres in every run,
# with full-size pictures shot-<tag>-<switches>-<metre>.png. For a change of sharpness that is meant to be seen.
setopt nobgnice; cd ${0:A:h}/..; T=$1; shift; export WINMAC_METAL_FPS_OVERLAY=0 WINMAC_METALFX_FG=0 WINMAC_NO_DEPTH_WRITE= SEAMS=1 PAST_DIFFERENCES=1 ENOUGH=20000000 MAX=125 SCENE="street-day quiet"
ask() { rm -f scenemod/out; echo "$*" > scenemod/cmd.part; mv scenemod/cmd.part scenemod/cmd; for i in {1..80}; do [ -f scenemod/out ] && break; sleep 0.1; done; head -c 90 scenemod/out | tr '\n' ' '; }
for w in $@; do
  N=$T-$w; Q=data/$N.quick; rm -f $Q; SEAMS_ANSWER="$(cat data/$w.txt)" ./quick.sh $N > $Q 2>&1 & J=$!
  for i in {1..300}; do grep -qE '^(scene|FAILED)' $Q 2>/dev/null && break; sleep 1; done
  if grep -q '^scene' $Q; then
    sleep 8; echo "$w: $(ask fly user1 40)"
    for m in 810 1640; do
      ask fly halt $m >/dev/null; for i in {1..60}; do [ -f scenemod/halted ] && break; sleep 0.5; done
      [ -f scenemod/halted ] || echo "$w: did not halt at $m"; sleep 15; echo "$w at $m: $(ask fly)"; FULL=1 ./shot $N-$m; rm -f scenemod/halted; ask fly speed 40 >/dev/null
    done
  fi
  wait $J; cp data/$N.seams data/$N.final.seams; sleep 8
done; echo done > data/$T.done
