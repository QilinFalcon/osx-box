#!/bin/zsh
# keeprun.sh <tag>: a short day run that keeps two dispatches of every table-only compute program in work/keep, then runs them again through our own code (layer/replay.sh).
setopt nobgnice nullglob; cd ${0:A:h}; unset STANDIN SGA_STANDIN_AB WINMAC_AB; B='Z:\Users\you\Downloads\gta6-ports\binja\work'
export PLAIN=1 OPT=3 UNITS=16 TIMES=off ARM=1 "WINMAC_METAL_KEEP=$B\\${FOLDER:-keep}?${HASHES:-*}" "WINMAC_METAL_DUMP_COMPUTE=$B\\${FOLDER:-keep}" SPOTS=downtown-day:street-day SECS=${SECS:-20}
mkdir -p ../work/${FOLDER:-keep}; export WINMAC_METAL_KEEP_WAIT=1 KEEPGO=${0:A:h:h}/work/${FOLDER:-keep}; rm -f $KEEPGO/go
./spot.sh $1 > data/$1.out 2>&1; echo rc=$?; tail -3 data/$1.out
sed 's/\x1b\[[0-9;]*m//g' ~/Downloads/winmac-recorder/bench-logs/$1.log | grep -a METAL_KEEP | grep -oE 'why=.*|written out|ok=(true|false)' | sort | uniq -c
