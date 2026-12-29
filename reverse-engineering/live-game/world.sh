#!/bin/zsh
# world.sh <tag> [workers]: launch, load the save, leave the game running.
R=/Users/you/Downloads/gta6-ports/binja/run; cd $R; [ -n "${2:-}" ] && export WINMAC_DSTORAGE_WORKERS=$2
nohup ./launch.sh $1 > data/$1.txt 2>&1 & disown
sleep 5; for i in 1 2 3; do ./up.sh $1 && break; done; sleep 35; ./key 0.5 Enter; sleep 75; ./shot $1; echo ready
