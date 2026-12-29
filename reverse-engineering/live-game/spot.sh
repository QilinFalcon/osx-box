#!/bin/zsh
# spot.sh <tag>: day and night in the busy downtown street (150 s each), driven by run/scenemod instead of VISE, so it also works on the native ARM64 build (ARM=1), where VISE hangs. Read with `node abdry.js <tag>`.
setopt nobgnice nullglob
R=${0:A:h}; cd $R; M=$R/scenemod; L=$HOME/Downloads/winmac-recorder/bench-logs/$1.log; rm -f $M/{cmd,out,status} data/$1.scenes $L
fail() { echo "FAILED: $1"; tail -3 $L | cut -c1-200; ./stop.sh; exit 1; }
alive() { kill -0 $J 2>/dev/null && ! grep -qa 'WinMac: unhandled exception' $L; }
ask() { rm -f $M/out; echo "$*" > $M/cmd.part; mv $M/cmd.part $M/cmd; for i in {1..250}; do [ -f $M/out ] && { cat $M/out; return 0; }; sleep 0.1; done; rm -f $M/cmd; echo "no answer"; return 1; }
VISE= SCENEMOD=1 nohup ./launch.sh $1 > data/$1.txt 2>&1 & J=$!
for i in {1..900}; do sleep 1; alive || fail 'game ended while starting'; [ -n "$(./winid | awk '($2=="wine" || $2=="winmac") && $3>1000')" ] && break; done; echo "window up $(date +%T)"; sleep 30
for i in {1..60}; do alive || fail 'game ended before the save loaded'; ask show | grep -q '^position' && break; ./key 0.5 Enter; sleep 5; done; ask show | grep -q '^position' || fail 'save did not load'; echo "in the world $(date +%T): $(ask show)"; sleep 25
for s in ${=SPOTS:-downtown-day:street-day downtown-night:street-night}; do ask load ${s#*:} || fail 'scene did not load'; echo "$(date +%s) ${s%:*}" >> data/$1.scenes; echo "scene ${s%:*} $(date +%T)"; sleep 36; ./shot $1-${s%:*}; [ -n "$KEEPGO" ] && touch $KEEPGO/go; O=; for i in {1..${SECS:-114}}; do sleep 1; alive || fail 'game ended in a scene'; [ -z "$O" ] && [ -f data/$1.counts.ab ] && tail -1 data/$1.counts.ab | awk -v n=$(date +%s) '{exit !($2=="A" && n-$1>8 && n-$1<15)}' && { O=1; ./shot $1-${s%:*}-ours; echo "our side $(date +%s)"; }; done; done
date +%s | sed 's/$/ end/' >> data/$1.scenes; ./stop.sh; echo finished
