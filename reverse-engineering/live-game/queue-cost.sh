#!/bin/zsh
# queue-cost.sh: waits for the running native run, then natcost (native, GPU time per program) and ros1 (Rosetta, same tool as nat1).
cd ${0:A:h}; export PLAIN=1 OPT=3 UNITS=16 WINMAC_METAL_CPU_TIMES=1
for i in {1..150}; do pgrep -f 'release/winmac.exe run|spot.sh' >/dev/null || break; sleep 5; done; sleep 10
pgrep -f 'release/winmac.exe run' >/dev/null && { echo "a game is still running"; exit 1; }
ARM=1 NAMES=1 TIMES=2 ./spot.sh natcost > data/natcost.out 2>&1; tail -1 data/natcost.out; sleep 10
ARM= TIMES=off WINMAC_AB=none:20 WINMAC_AB_AFTER=1 ./spot.sh ros1 > data/ros1.out 2>&1; tail -1 data/ros1.out; node abdry.js ros1
