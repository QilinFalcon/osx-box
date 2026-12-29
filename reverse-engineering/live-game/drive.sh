#!/bin/zsh
# drive.sh <tag> [model]: driving tour. Runs tour.sh and hands the car name to the spawner plugin when the script asks.
setopt nobgnice; cd ${0:A:h}; rm -f vise/spawn.txt
./tour.sh $1 taxi.luau & J=$!
for i in {1..600}; do kill -0 $J 2>/dev/null || exit 1; grep -aq 'READY FOR CAR' vise/vise.log 2>/dev/null && [ vise/vise.log -nt drive.sh ] && break; sleep 1; done
print -r -- ${2:-nearest} > vise/spawn.txt; wait $J
