#!/bin/zsh
# Stops this recorder's game. Asks only once and never forces: a game stuck on the GPU cannot be killed cleanly.
P='winmac-recorder/target/[^ ]*/release/winmac.exe run'
pkill -TERM -f $P; for i in {1..40}; do pgrep -f $P >/dev/null || { echo stopped; exit 0; }; sleep 1; done
echo "still running: not forced"; exit 1
