#!/bin/zsh
# cut.sh <tag> <switch file> [GiB at most] [seconds in the scene]: a run cut short, with the game's own streaming of
# textures (WINMAC_MIPS_ON_CARD=0). Closes the game the ordinary way, asked once, as soon as the graphics memory the
# whole system has allocated is more than the limit above what it was before the game, read twice a second; else when the seconds are up. Never a drive: a
# whole one runs out of graphics memory (seams141). Goes with step 4 of TEXTURE-LOADING.md, part 9.
setopt nobgnice; cd ${0:A:h}/..; T=$1; W=$2; LIMIT=${3:-18}; Q=data/$T.quick; S=data/$T.seams
P='winmac-recorder/target/[^ ]*/release/winmac.exe run'
pgrep -f 'release/winmac.exe run|quick.sh seams' >/dev/null && { echo "a game is still running"; exit 1; }
mib() { ioreg -r -d 1 -c IOAccelerator | /usr/bin/grep -oE '"Alloc system memory"=[0-9]+' | head -1 | awk -F= '{print int($2/1048576)}'; }
[ -n "$(mib)" ] || { echo "graphics memory cannot be read: nothing started"; exit 1; }
before=$(mib); echo "before the game: $before MiB"; most=0
WINMAC_MIPS_ON_CARD=0 WINMAC_METALFX_FG=0 WINMAC_NO_DEPTH_WRITE= SEAMS=1 SEAMS_ANSWER="$(cat $W)" PAST_DIFFERENCES=1 ENOUGH=20000000 MAX=${4:-5} nohup ./quick.sh $T > $Q 2>&1 & J=$!
while kill -0 $J 2>/dev/null; do
  now=$(mib); [ ${now:-0} -gt $most ] && most=$now
  [ -f $S ] && cp $S data/$T.final.seams
  if pgrep -f $P >/dev/null && { [ -z "$now" ] || [ $now -gt $((before+LIMIT*1024)) ]; }; then echo "limit: ${now:-unreadable} MiB at $(date +%T)"; ./stop.sh; break; fi
  sleep 0.5
done
wait $J; echo "most: $most MiB"; pgrep -f $P >/dev/null && echo "STILL RUNNING"; cut -c1-160 $Q | /usr/bin/grep -vE '^(answered|watched|first difference)'
