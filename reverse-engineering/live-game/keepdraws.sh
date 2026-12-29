#!/bin/zsh
# keepdraws.sh <tag>: a short day run that keeps one draw of each pair of programs, with its targets before and after, in work/$FOLDER (default: the tag).
setopt nobgnice nullglob; cd ${0:A:h}; unset STANDIN SGA_STANDIN_AB WINMAC_AB WINMAC_METAL_KEEP; B='Z:\Users\you\Downloads\gta6-ports\binja\work'
export PLAIN=1 OPT=3 UNITS=16 TIMES=off ARM=1 "WINMAC_METAL_KEEP_DRAWS=$B\\${FOLDER:-$1}" SPOTS=${SPOTS:-downtown-day:street-day} SECS=${SECS:-60}
./spot.sh $1 > data/$1.out 2>&1; echo rc=$?; tail -3 data/$1.out
sed 's/\x1b\[[0-9;]*m//g' ~/Downloads/winmac-recorder/bench-logs/$1.log | grep -a METAL_KEEP | grep -oE 'why=.*|written out|ok=(true|false)' | sort | uniq -c
