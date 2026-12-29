#!/bin/zsh
# twinrun.sh <tag>: one run for three jobs: the shared ray query A/B, kept skinning dispatches (work/keep), our texture view rules against WinMac's.
setopt nobgnice; cd ${0:A:h}; unset STANDIN SGA_STANDIN_AB; H=$(cat ../work/keep/hashes); B='Z:\Users\you\Downloads\gta6-ports\binja\work'
export PLAIN=1 OPT=3 UNITS=16 WINMAC_METAL_CPU_TIMES=1 WINMAC_AB_AFTER=1 TIMES=off ARM=1 WINMAC_AB=WINMAC_METAL_TWIN:20 "WINMAC_METAL_TWIN_DIR=$B\\twin" "WINMAC_METAL_KEEP=$B\\keep?$H" "WINMAC_METAL_DUMP_COMPUTE=$B\\keep:$H" WINMAC_CHECK_ENTRIES=1
./spot.sh $1 > data/$1.out 2>&1; echo rc=$?; node abdry.js $1 | tail -20
sed 's/\x1b\[[0-9;]*m//g' ~/Downloads/winmac-recorder/bench-logs/$1.log | grep -aE 'TWIN_DIR|METAL_KEEP|own entries' | cut -c1-330 | sort -k5 | tail -80; ls ../work/keep | wc -l
