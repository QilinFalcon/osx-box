#!/bin/zsh
# whenidle.sh <seconds> <command...>: waits until nobody has used the Mac for that long and no game runs, then runs the command.
setopt nobgnice; n=$1; shift
idle() { ioreg -c IOHIDSystem | awk -F'= ' '/HIDIdleTime/{print int($2/1e9);exit}'; }
game() { ps -axo command | awk '$1 ~ /winmac.exe$|gdk-run.exe$/ || /release\/[w]inmac.exe run/{f=1} END{exit !f}'; }
until [ "$(idle)" -ge $n ] && ! game; do sleep 20; done
echo "idle since $n s, start $(date)"; "$@"
