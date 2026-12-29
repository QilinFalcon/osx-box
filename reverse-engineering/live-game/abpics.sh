#!/bin/zsh
# abpics.sh <tag> [day|night]: one run with WINMAC_AB sides of 10 s; a picture every ~2 s for 160 s from a still camera. Then per side the median picture (removes traffic) and their difference. Read data/<tag>.pics (time, file). Set WINMAC_AB=<SWITCH>:10 before.
setopt nobgnice nullglob
R=${0:A:h}; cd $R; T=$1; S=street-${2:-day}; M=$R/scenemod; L=$HOME/Downloads/winmac-recorder/bench-logs/$T.log; D=$R/data/pics-$T; mkdir -p $D; rm -f $M/{cmd,out,status} data/$T.pics $L
pgrep -f 'release/winmac.exe run' && exit 1
fail() { echo "FAILED: $1"; tail -3 $L | cut -c1-200; ./stop.sh; exit 1; }
alive() { kill -0 $J 2>/dev/null && ! grep -qa 'WinMac: unhandled exception' $L; }
ask() { rm -f $M/out; echo "$*" > $M/cmd.part; mv $M/cmd.part $M/cmd; for i in {1..250}; do [ -f $M/out ] && { cat $M/out; return 0; }; sleep 0.1; done; rm -f $M/cmd; echo "no answer"; return 1; }
VISE= SCENEMOD=1 nohup ./launch.sh $T > data/$T.txt 2>&1 & J=$!
for i in {1..900}; do sleep 1; alive || fail 'game ended while starting'; [ -n "$(./winid | awk '($2=="wine" || $2=="winmac") && $3>1000')" ] && break; done; sleep 30
for i in {1..60}; do alive || fail 'game ended before the save loaded'; ask show | grep -q '^position' && break; ./key 0.5 Enter; sleep 5; done; ask show | grep -q '^position' || fail 'save did not load'; sleep 25
ask load $S || fail 'scene did not load'; sleep 36
E=$(($(date +%s) + 160)); n=0; while [ $(date +%s) -lt $E ]; do alive || fail 'game ended in the scene'; t0=$(perl -MTime::HiRes=time -e 'printf "%.2f", time'); ./shot $T-p > /dev/null; mv shot-$T-p.png $D/$n.png && echo "$t0 $n" >> data/$T.pics; n=$((n+1)); sleep 1.5; done
./stop.sh; echo "$n pictures"
