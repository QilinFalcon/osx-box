#!/bin/zsh
# world.sh: waits until the player stands in the world, at most 120 s
cd ${0:A:h:h}; SECONDS=0; until [[ "$(timeout 5 zsh tools/ask.sh show)" == position* ]]; do (( SECONDS > 120 )) && { echo "GIVEN UP: no world after 120 s"; exit 1; }; sleep 2; done; echo "world after $SECONDS s"
