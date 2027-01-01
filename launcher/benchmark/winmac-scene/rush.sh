#!/bin/zsh
# rush.sh <name> [build] [times]: WinMac's benchmark scene (local/trainer/menu/scripts/rush.cpp) in the test game, once
# unmeasured and then `times` measured and filmed. SETTINGS=<file> (default: Series S, no frames between).
# Writes local/recordings/benchmark/<name>-<n>/. Never closes a game it finds; closes its own and puts settings and
# saves back.
here=${0:A:h}; root=${here:h:h:h}; export RUN_FOLDER=$root/local/play/swap-test; own=$RUN_FOLDER/own
name=${1:?usage: rush.sh <name> [build] [times]}; build=${2:-host-rush-1}; times=${3:-1}
kept=$root/local/recordings/benchmark; trainer=$RUN_FOLDER/trainer; log=$trainer/menu.log; before=$kept/$name-before
cd $root; setopt nobgnice nullglob
running() { pgrep -f 'game_scarlett_maste[r]' > /dev/null }
draws() { local n=$(tail -1 $own/frames/book.txt.frames 2>/dev/null | cut -d, -f9); print ${n:-0} }
until_seconds() { local end=$((SECONDS + $1)); shift; while (( SECONDS < end )); do eval "$@" && return 0; sleep 1; done; return 1 }
back() { cp $before/settings.toml $RUN_FOLDER/settings.toml && [[ -d $before/saves ]] && rm -rf "${RUN_FOLDER:?}/saves" && cp -Rp $before/saves $RUN_FOLDER/saves }
close() { pkill -TERM -f 'game_scarlett_maste[r]'; until_seconds 40 '! running' }
fail() { print "FAILED: $1"; close && back; exit 1 }
said() { tail -n +$((old + 1)) $log | grep "rush:" }
window() { $kept/windows $(pgrep -f 'game_scarlett_maste[r]') | awk '$3 > 1000 && $4 > 600 {print $1; exit}' }
running && { print "a game runs already: not started"; exit 1 }
[[ -e $before ]] && { print "$before is there already"; exit 1 }
pmset -g | grep -q 'lowpowermode *1' && { print "low power mode is on: not started"; exit 1 }
caffeinate -d -i -w $$ &
mkdir -p $before; cp $RUN_FOLDER/settings.toml $before/ && cp -Rp $RUN_FOLDER/saves $before/saves || exit 1
cp ${SETTINGS:-$kept/settings-watch-s.toml} $RUN_FOLDER/settings.toml
cp -p $root/local/play/swap-test-saves-for-the-route/* $RUN_FOLDER/saves/
save=${SAVE:-SARC0000}; mkdir -p $before/set-aside
for file in $RUN_FOLDER/saves/SARC*.save; do [[ ${file:t:r} == $save ]] || mv $file $before/set-aside/; done
rm -f $trainer/commands.txt $trainer/commands.tmp   # a command a closed game never took would run in this one
zsh $root/launcher/scripts/play.sh $name $build 2>&1 | grep -E 'not started|no build|too much'
sleep 15
until_seconds ${STARTS:-120} '(( $(draws) > 8 && $(draws) < 60 )) || ! running' || fail "no start screen"; running || fail "the game has ended before its start screen"
$here/front > /dev/null; sleep 4; zsh $here/key.sh 0d > /dev/null
for press in {1..${PRESSES:-3}}; do until_seconds 25 '(( $(draws) > 60 ))' && break; $here/front > /dev/null; zsh $here/key.sh 0d > /dev/null; done
until_seconds ${LOADS:-90} '(( $(draws) > 2500 )) || ! running' || fail "the save does not load"
running || fail "the game has ended while it loaded"
[[ -n $FILM ]] && PROGRAM=whole_screen.exe zsh $here/key.sh
sleep 20
for n in {${FIRST:-0}..$times}; do   # FIRST=1: no unmeasured run before the measured ones (less heat)
    out=$kept/$name-$n; mkdir -p $out; cp $RUN_FOLDER/settings.toml $out/
    { date; pmset -g therm; pmset -g batt | head -1; uptime } > $out/mac.txt
    $here/front > /dev/null; old=$(wc -l < $log)
    WAIT=1 zsh $root/local/trainer/menu/script.sh rush 2>&1 | grep -E 'error|FAILED'
    until_seconds 180 'said | grep -qE "warm-up begins|FAILED"'; said | grep -q "warm-up begins" || { said | tail -4; fail "the scene does not begin" }
    films=0; [[ -n $FILM ]] && (( n >= ${FILM_FROM:-1} )) && films=1   # FILM_FROM=2: the first measured run is not filmed
    # FILM=layer: the layer films its own pictures (no capture of the window); anything else: the window is captured.
    if (( films )) && [[ $FILM == layer ]]; then print "74 ${out:A}/film.mp4" > $own/film.wanted.new; mv $own/film.wanted.new $own/film.wanted
    elif (( films )); then { LIGHT=${LIGHT:-2} $here/record $(window) 74 $out/film.mp4 > $out/film.txt 2>&1 & }; fi
    # What the filming costs the processors: every 2 s, the share of a core of whoever takes part in it.
    { for look in {1..36}; do ps -Axo %cpu=,comm= | grep -E 'tools/drive/record|WindowServer|replayd|VTEncoderXPCService|ScreenCaptureKit|VTDecoderXPCService' | awk '{n=split($2,p,"/"); printf "%s=%s ", p[n], $1} END {print ""}'; sleep 2; done > $out/cpu.txt } &
    sleep 20; (( films )) || screencapture -x -o -l $(window) $out/picture.png
    until_seconds 90 'said | grep -qE "ENDED|FAILED"' || fail "the scene does not end"
    said > $out/said.txt
    said | grep -q ENDED || { said | tail -5; fail "the scene failed" }
    if (( films )) && [[ $FILM == layer ]]; then until_seconds 25 'grep -a "film" $root/local/recordings/host-runs/$name/out.txt | grep -qE "is written.*$out:t|NOT WRITTEN"'; grep -a "layer: .*film" $root/local/recordings/host-runs/$name/out.txt | tail -2
    elif (( films )); then until_seconds 25 'grep -qE "written|FAILED" $out/film.txt'; cat $out/film.txt; fi
    sleep 1; mv $trainer/rush-*.csv $out/ 2>/dev/null
    print "$( (( n )) && print "run $n" || print "warm-up, not counted"): $(said | grep ENDED | grep -oE '[0-9]+ frames in [0-9.]+ s, [0-9.]+ frames a second, disturbed [01]')"
    print "in front at the end: $($here/front)"
    sleep 8
done
cp $own/frames/book.txt.frames $kept/$name-$times/book.csv; cp $own/layer.txt $kept/$name-$times/
close || fail "the game does not end by itself"
back
