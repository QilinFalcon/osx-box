#!/bin/zsh
# night-pair.sh <tag> <switches a> <switches b>: the same road at night twice, one after the other, to hold the lights against each other.
setopt nobgnice; cd ${0:A:h}/..; export SCENE=street-night
./data/road.sh $1-a data/$2.txt 60 > data/$1-a.road 2>&1; sleep 5
./data/road.sh $1-b data/$3.txt 60 > data/$1-b.road 2>&1; echo done > data/$1.done
