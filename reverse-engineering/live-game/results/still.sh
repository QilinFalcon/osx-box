#!/bin/zsh
# still.sh <tag> <switches...>: one place, the camera at rest, one run a switch list; the pictures shot-<tag>-<switches>-quick.png
# are held side by side. For a change that is meant to be seen.
setopt nobgnice; cd ${0:A:h}/..; T=$1; shift; export WINMAC_METAL_FPS_OVERLAY=0 WINMAC_METALFX_FG=0 WINMAC_NO_DEPTH_WRITE= SEAMS=1 PAST_DIFFERENCES=1 ENOUGH=20000000 MAX=${MAX:-40}
for w in $@; do SEAMS_ANSWER="$(cat data/$w.txt)" ./quick.sh $T-$w > data/$T-$w.quick 2>&1; cp data/$T-$w.seams data/$T-$w.final.seams; sleep 8; done; echo done > data/$T.done
