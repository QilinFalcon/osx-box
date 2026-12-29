#!/bin/zsh
# play-layer.sh [tag]: the game on the sga layer, to play: full optimization, no checks, no tracing, keyboard and pads on, ray
# tracing on (RAYS=0 turns it off), the frame-rate counter on. Plays on the recorder's own copy of the saves.
setopt nobgnice; cd ${0:A:h}
export WINMAC_METALFX_FG=${WINMAC_METALFX_FG:-1}
export PLAIN=1 OPT=3 UNITS=16 TIMES=off HOST_KEYS=1 HOST_PADS=1 RAYS=${RAYS:-1} WINMAC_METAL_FPS_OVERLAY=1 SEAMS=1 SEAMS_ANSWER="$(cat data/switches-play.txt)"
T=${1:-play}; nohup ./launch.sh $T > data/$T.txt 2>&1 &
