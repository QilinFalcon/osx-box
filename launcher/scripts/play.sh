#!/bin/zsh
# play.sh <run> [host|host-next]: closes a running game, waits until its memory is back and starts it,
# with a copy of the saves, the guard of the memory and the record of the GPU's clock. All it writes
# about the run lies in local/recordings/host-runs/<run>.
setopt nobgnice
source ${0:A:h}/places.sh
record=$repository/local/recordings/host-runs/${1:?usage: play.sh <run> [host|host-next]}
build=$play/${2:-host-next}
[[ -x $build/host-converter ]] || { echo "no build in $build"; exit 1 }
pgrep -f 'winmac.ex[e] ru[n]' > /dev/null && { echo "the game runs under WinMac"; exit 1 }
pkill -TERM -f 'game_scarlett_maste[r]'
for i in {1..15}; do game_runs || break; sleep 1; done
game_runs && { echo "the old game does not end; not started"; exit 1 }
for i in {1..12}; do wired=$(wired_megabytes); (( wired < ${START_WIRED_LIMIT:-5120} )) && break; sleep 1; done
echo "wired $wired MB"
# 30 of 32 GB once took the Mac down.
(( wired > ${START_WIRED_LIMIT:-5120} )) && { echo "too much is wired: not started"; exit 1 }

# What the GPU may keep in memory, forgotten at every reboot: macOS' own limit is lower. The same as
# guard.sh closes the game at. Asks for Touch ID, and only where it is not set yet.
gpu_megabytes=26624
if (( $(sysctl -n iogpu.wired_limit_mb) != gpu_megabytes )); then
    sudo sysctl iogpu.wired_limit_mb=$gpu_megabytes < /dev/null || echo "the GPU's memory limit stays macOS' own"
fi
# Apple's telemetry once took 85 % of a core for a whole drive. A reboot turned it on again.
telemetry=com.apple.signpost.signpost_reporter
launchctl print-disabled system | grep -q "$telemetry\" => disabled" || sudo launchctl disable system/$telemetry < /dev/null


mkdir -p $record; cd $repository
# The user's saves as they were before this start.
[[ -d $RUN_FOLDER/saves ]] && cp -Rp $RUN_FOLDER/saves $record/saves-before-$(date +%m%d-%H%M%S)
# With another body for Lucia, the menu's script that keeps that body's own look on.
look=$repository/local/trainer/menu/her_look.dll
if grep -qs '^lucia_as' $RUN_FOLDER/settings.toml && [[ -f $look ]]; then
    cp $look $RUN_FOLDER/trainer/her_look.dll; print 'run her_look.dll' > $RUN_FOLDER/trainer/commands.txt
fi
export GRAPHICS_LAYER_READY_MADE=Z:$repository/local/live-game/ready-made
# A film of what the layer shows is asked for by this file: "<seconds> <file.mp4>" (graphics-layer/metal/native/metal4_film.h).
export GRAPHICS_LAYER_FILM_REQUEST=$RUN_FOLDER/own/film.wanted
export GRAPHICS_LAYER_FGNG_ROOT=${GRAPHICS_LAYER_FGNG_ROOT:-$repository/graphics-layer/metal/fgng-ps5/metal}
nohup cargo run --release -p host-launcher -- --wine $WINE --host $build --run $RUN_FOLDER \
    --converter $SHADER_CONVERTER --light-packs $LIGHT_PACKS \
    ${SAVES_FROM:+--saves-from} ${SAVES_FROM:+$SAVES_FROM} $GAME > $record/out.txt 2>&1 < /dev/null &
echo $! > $record/pid
nohup zsh ${0:A:h}/guard.sh $! $record > /dev/null 2>&1 < /dev/null &
clocks=$repository/local/tools/clocks
[[ -x $clocks ]] && { pkill -f 'tools/clock[s] 5 '; nohup $clocks 5 720 > $record/clocks.txt 2>&1 < /dev/null & }
disown -a; date +%T
