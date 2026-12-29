#!/bin/zsh
# loadtest.sh <tag> [workers]: one clean launch, loads the save, waits, stops. Results: bench-logs/<tag>.log
R=/Users/you/Downloads/gta6-ports/binja/run; cd $R; [ -n "${2:-}" ] && export WINMAC_DSTORAGE_WORKERS=$2
./launch.sh $1 > data/$1.txt 2>&1 &
sleep 5; for i in 1 2 3; do ./up.sh $1 && break; done; sleep 35; ./key 0.5 Enter; sleep 100; ./shot $1; ./stop.sh
