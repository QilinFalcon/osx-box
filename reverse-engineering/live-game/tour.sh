#!/bin/zsh
# tour.sh <tag> [script]: launch with VISE, run a scene script, take a picture near the end of each scene, note scene start times, stop.
# Ends at once with the reason if the game crashes or does not start.
setopt nobgnice nullglob
R=${0:A:h}; cd $R; V=$R/vise; export VISE=1 EVERY=${EVERY:-150} WINMAC_DSTORAGE_WORKERS=8; S=${2:-tour.luau}; L=$HOME/Downloads/winmac-recorder/bench-logs/$1.log
fail() { echo "FAILED: $1"; grep -a 'WinMac: unhandled exception' $L | head -1; tail -3 $L | cut -c1-200; rm -f $V/scripts/$S; ./stop.sh; exit 1; }
alive() { kill -0 $J 2>/dev/null && ! grep -qa 'WinMac: unhandled exception' $L; }
# Captures of the run before go to their own folder: same frame numbers would overwrite each other.
P=$(cat frames/run 2>/dev/null || echo before-$(date +%m%d-%H%M)); C=(frames/*.txt); if [ $#C -gt 0 ]; then mkdir -p frames-$P; mv $C frames-$P/; fi; echo $1 > frames/run; rm -f $V/vise.log data/$1.scenes $L; cp $S $V/scripts/$S
nohup ./launch.sh $1 > data/$1.txt 2>&1 & J=$!
for i in {1..900}; do sleep 1; alive || fail 'game ended while starting'; [ -n "$(./winid | awk '($2=="wine" || $2=="winmac") && $3>1000')" ] && break; done; echo "window up $(date +%T)"; sleep 30
for i in {1..60}; do grep -q 'fly: PLAYER' $V/vise.log 2>/dev/null && break; alive || fail 'game ended before the save loaded'; ./key 0.5 Enter; sleep 8; done
grep -q 'fly: PLAYER' $V/vise.log || fail 'save did not load'; echo "in the world $(date +%T)"
n=0; for i in {1..900}; do grep -q 'tour: DONE' $V/vise.log && break; alive || fail 'game ended during the tour'; c=$(grep -c 'tour: SCENE' $V/vise.log); if [ $c -gt $n ]; then n=$c; s=$(grep 'tour: SCENE' $V/vise.log | tail -1 | awk '{print $NF}'); echo "$(date +%s) $s" >> data/$1.scenes; echo "scene $s $(date +%T)"; sleep 36; ./shot $1-$s; fi; sleep 1; done
date +%s | sed 's/$/ end/' >> data/$1.scenes; cp $V/vise.log data/$1.vise.log; rm -f $V/scripts/$S; ./stop.sh; echo finished
