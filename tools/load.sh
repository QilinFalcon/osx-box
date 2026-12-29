#!/bin/zsh
# load.sh <scene>: loads a scene of the scene tool and waits until the player stands there, 60 s at most (the tool answers only once the world has settled, later than ask.sh waits)
cd ${0:A:h}/..; F=$(find scenemod -name "$1*" -type f | head -1); [ -n "$F" ] || { echo "no scene $1"; exit 1; }; want=($(cat $F)); SECONDS=0
until [[ "$(timeout 5 zsh tools/ask.sh show)" == position* ]]; do (( SECONDS > 40 )) && { echo "no player"; exit 1; }; sleep 1; done
zsh tools/ask.sh load $1 quiet > /dev/null; SECONDS=0
while (( SECONDS < 60 )); do at=($(timeout 9 zsh tools/ask.sh show | tr -d '[],')); [ "$at[1]" = position ] && (( ($at[2] - $want[1])**2 + ($at[3] - $want[2])**2 < 100 )) && { echo "at $1 after $SECONDS s"; exit 0; }; sleep 1; done
echo "not at $1 after 60 s: $at[1,4]"; exit 1
