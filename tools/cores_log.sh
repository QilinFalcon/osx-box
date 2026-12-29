#!/bin/zsh
# cores_log.sh <run folder>: tools/cores every five seconds with the speed beside it, until the game ends
cd ${0:A:h:h}; P=$(pgrep -f 'arm64ec-pc-windows-msvc/release/winmac.ex[e]' | head -1)
while kill -0 $P 2>/dev/null; do echo "== $(date +%T) $(tail -1 scenemod/waits.log | cut -c1-24)"; tools/cores $P 3; sleep 2; done > $1/cores.txt
