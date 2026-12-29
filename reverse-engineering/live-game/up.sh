#!/bin/zsh
# up.sh <log>: waits (under two minutes) for the game window or a build error.
R=/Users/you/Downloads/gta6-ports/binja/run; L=/Users/you/Downloads/winmac-recorder/bench-logs/$1.log
for i in {1..21}; do
  if grep -qE '^error' $L; then grep -A8 -E '^error' $L | head -30; exit 1; fi
  if [ -n "$($R/winid | awk '($2=="wine" || $2=="winmac") && $3>1000')" ]; then echo "window up"; exit 0; fi
  sleep 5
done
echo "not yet"; pgrep -fl 'rustc|cargo' | cut -c1-90 | head -3; tail -2 $L | cut -c1-160
