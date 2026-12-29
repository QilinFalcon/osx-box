#!/bin/zsh
# listings.sh <run folder>: while the car moves, one timed frame every five seconds into <run folder>/listed/, until the game ends or 60 are there
cd ${0:A:h:h}; D=$1; mkdir -p $D/listed; n=0; old=
while pgrep -f 'arm64ec-pc-windows-msvc/release/winmac.ex[e]' > /dev/null && (( n < 60 )); do
  l=$(tail -1 scenemod/waits.log); s=${${l#*speed }%% *}
  # A paused game repeats its line but for the clock.
  if [[ $s == <->* && ${s%.*} -ge 2 && "${l#* }" != "$old" && -s $D/b ]]; then n=$((n+1)); mv $D/b $D/listed/$(printf %02d $n)-speed${s%.*}; fi
  old=${l#* }; sleep 5
done
