#!/bin/zsh
# queue-native.sh: the same downtown street on the native ARM64 build and then on Rosetta, same tool, no tracing, no GPU timing.
cd ${0:A:h}; export PLAIN=1 OPT=3 UNITS=16 TIMES=off WINMAC_METAL_CPU_TIMES=1 WINMAC_AB=none:20 WINMAC_AB_AFTER=1
for t in ${@:-nat1:1 ros1:}; do pgrep -f 'release/winmac.exe run' >/dev/null && { echo "a game is still running"; exit 1; }
  ARM=${t#*:} ./spot.sh ${t%:*} > data/${t%:*}.out 2>&1; echo "== ${t%:*}"; tail -2 data/${t%:*}.out; node abdry.js ${t%:*}; sleep 10; done
