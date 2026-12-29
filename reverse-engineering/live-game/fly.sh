#!/bin/zsh
# fly.sh <tag> [workers]: launch with VISE, load the save, fly the fixed route, take pictures, stop.
# Presses Enter until the flight script reports a player, so a slow start does not spoil the run.
R=/Users/you/Downloads/gta6-ports/binja/run; cd $R; V=$R/vise; export VISE=1 WINMAC_AUDIO_DIAG=1; [ -n "${2:-}" ] && export WINMAC_DSTORAGE_WORKERS=$2
rm -f $V/vise.log data/$1.moving; cp fly.luau $V/scripts/fly.luau
nohup ./launch.sh $1 > data/$1.txt 2>&1 & disown
sleep 5; for i in 1 2 3; do ./up.sh $1 && break; done; sleep 30
for i in {1..20}; do grep -q 'fly: PLAYER' $V/vise.log 2>/dev/null && break; ./key 0.5 Enter; sleep 8; done
for i in {1..150}; do grep -q 'fly: MOVING' $V/vise.log 2>/dev/null && break; sleep 1; done
if grep -q 'fly: MOVING' $V/vise.log; then date +%s > data/$1.moving; sleep 11; ./shot $1-stale; ./shot $1-1; sleep 12; ./shot $1-2; sleep 12; ./shot $1-3; sleep 14; ./shot $1-4; else ./shot $1-failed; echo 'NO FLIGHT'; fi
cp $V/vise.log data/$1.vise.log; rm -f $V/scripts/fly.luau; ./stop.sh; echo finished
