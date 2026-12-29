#!/bin/zsh
# driver.sh: presses F whenever drive.luau asks for it.
cd /Users/you/Downloads/gta6-ports/binja/run; n=0
for i in {1..700}; do c=$(grep -c 'drive: PRESS' vise/vise.log 2>/dev/null); if [ ${c:-0} -gt $n ]; then n=$c; ./key 0.4 F; fi; grep -q 'tour: DONE' vise/vise.log 2>/dev/null && [ $i -gt 60 ] && break; sleep 1; done
