#!/bin/zsh
# queue-prio.sh: after the running run: prio1 (native, encoding thread's importance 0 against 31), standin1 (native, layer/standin.rs hooks and counts), ros1 (Rosetta twin of nat1).
cd ${0:A:h}; export PLAIN=1 OPT=3 UNITS=16 WINMAC_METAL_CPU_TIMES=1 WINMAC_AB_AFTER=1 TIMES=off
idle() { for i in {1..150}; do pgrep -f 'release/winmac.exe run' >/dev/null || pgrep -f 'binja/run/spot.sh|\./spot.sh' >/dev/null || break; sleep 5; done; for i in {1..150}; do pgrep -f 'release/winmac.exe run' >/dev/null || break; sleep 5; done; sleep 12; ! pgrep -f 'release/winmac.exe run' >/dev/null || { echo "a game is still running"; exit 1; } }
idle; ARM=1 WINMAC_AB=WINMAC_METAL_SUBMIT_IMPORTANCE=31:20 ./spot.sh prio1 > data/prio1.out 2>&1; tail -1 data/prio1.out; node abdry.js prio1
idle; ARM=1 STANDIN=1 WINMAC_AB=none:20 ./spot.sh standin1 > data/standin1.out 2>&1; tail -1 data/standin1.out; node abdry.js standin1
idle; ARM= WINMAC_AB=none:20 ./spot.sh ros1 > data/ros1.out 2>&1; tail -1 data/ros1.out; node abdry.js ros1
