#!/bin/zsh
# keepboth.sh <n> [seconds]: the draws, then the dispatches, each in a run of its own (work/draws<n>, work/keep<n>).
cd ${0:A:h}; FOLDER=draws$1 SECS=${2:-90} ./keepdraws.sh draws$1; sleep 5; FOLDER=keep$1 SECS=${2:-40} ./keeprun.sh keep$1
