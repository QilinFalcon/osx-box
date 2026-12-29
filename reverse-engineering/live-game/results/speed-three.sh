#!/bin/zsh
# speed-three.sh <tag> <switches>: the same road three times: the layer, WinMac alone, the layer. Prints frames a second of the
# last 80 s of each. Goes with the profile at the end.
setopt nobgnice; cd ${0:A:h}/..; export WINMAC_METAL_FPS_OVERLAY=0
rate() { sed 's/\x1b\[[0-9;]*m//g' ~/Downloads/winmac-recorder/bench-logs/$1.log | grep -aoE '^2026[^ ]*Z|frame=[0-9]+' | awk -v tag=$1 '/^2026/{split($0,a,/[T:Z]/); t=a[2]*3600+a[3]*60+a[4]; next}{n++; T[n]=t; F[n]=substr($0,7)+0} END{for(i=1;i<=n;i++) if(T[i]>=T[n]-80){printf "%s: %.1f frames/s over the last %.0f s\n",tag,(F[n]-F[i])/(T[n]-T[i]),T[n]-T[i]; exit}}'; }
./data/road.sh $1-a data/$2.txt 90 > data/$1-a.road 2>&1; sleep 20
SEAMS= ARM=1 ./data/road.sh $1-b data/$2.txt 90 > data/$1-b.road 2>&1; sleep 20
./data/road.sh $1-c data/$2.txt 90 > data/$1-c.road 2>&1
for x in a b c; do rate $1-$x; done > data/$1.rates; echo done >> data/$1.rates
