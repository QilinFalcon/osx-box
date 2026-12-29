#!/bin/zsh
# road.sh <tag> <switch file> [seconds on the road]: starts a run, drives at once, reports once, ends the run.
setopt nobgnice; cd ~/Downloads/gta6-ports/binja/run; T=$1; W=$2; R=${3:-70}; Q=data/$T.quick; S=data/$T.seams
ask() { rm -f scenemod/out; echo "$*" > scenemod/cmd.part; mv scenemod/cmd.part scenemod/cmd; for i in {1..80}; do [ -f scenemod/out ] && break; sleep 0.1; done; head -c 45 scenemod/out | tr '\n' ' '; }
for i in {1..90}; do pgrep -f 'release/winmac.exe run|quick.sh seams' >/dev/null || break; sleep 1; done
pgrep -f 'release/winmac.exe run|quick.sh seams' >/dev/null && { echo "a game is still running"; exit 1; }
WINMAC_METALFX_FG=${WINMAC_METALFX_FG:-0} WINMAC_NO_DEPTH_WRITE= SEAMS=${SEAMS-1} SEAMS_ANSWER="$(cat $W)" PAST_DIFFERENCES=1 MAX=200 nohup ./quick.sh $T > $Q 2>&1 &
for i in {1..300}; do grep -qE '^(scene|FAILED)' $Q && break; sleep 1; done
grep -q '^FAILED' $Q && { tail -3 $Q | cut -c1-200; exit 1; }
sleep 8; grep '^FAILED' $Q && exit 1; echo "fly: $(ask fly user1 18)"; sleep $((R/2)); ./shot $T-a >/dev/null 2>&1; sleep $((R/2)); ./shot $T-b >/dev/null 2>&1; echo "road: $(ask fly)"
grep -q '^FAILED' $Q && { echo "the game ended on the road"; tail -3 $Q | cut -c1-200; }
cp $S data/$T.final.seams; ./stop.sh | tail -1
F=data/$T.final.seams
node /private/tmp/claude-501/s/772272667428/scratchpad/grp.js $F | awk '/last window: (draw calls|passes)/'
grep '^watched pass_compare' $F | sed 's/, /\n/g' | grep -E 'passes (compared|different)|judged DIFFERENT [0-9]' | cut -c1-130
grep '^watched pass_shadow' $F | awk '{p=$3; n=split($0,a,", "); for(i=1;i<=n;i++) if(a[i] ~ /(compared DIFFERENT|CLOSED for the run.*) [1-9][0-9]*$/) print p, a[i]}' | cut -c1-200
grep -E '^watched [a-z_]+_pass: ' $F | grep -oE '^watched [a-z_]+|differs [0-9]+' | paste - - | cut -c1-90
grep '^first difference' $F | cut -c1-420
