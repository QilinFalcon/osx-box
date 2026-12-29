#!/bin/zsh
# Launches the recorder build of WinMac on a copy of the saves.
set -eu
setopt nobgnice
export PATH=/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:$PATH
if pgrep -f 'winmac-recorder/target/[^ ]*/release/winmac.exe run' >/dev/null; then echo 'already running: use stop.sh first' >&2; exit 1; fi
W='Z:\Users\you\Downloads\gta6-ports\binja\run'
export WINMAC_TRACE_CALLERS="$W\\callers.txt"
export WINMAC_DATA_DIR="$W\\data"
export WINMAC_CONTROLS_FILE="$W\\data\\controls.ini"
export WINMAC_GAME_DIR='Z:\Users\you\Downloads\GTA6 Xbox Own Dump'
export WINMAC_GAME_EXE="$HOME/Downloads/GTA6 Xbox Own Dump/game_scarlett_master.exe"
# As the user plays (play-up-arm64-x.sh, 22 Dec): Series X, 2304x1440 output, 1344x840 render, WinMac default crowds and draw distance.
export WINMAC_CONSOLE=${CONSOLE:-series-x} WINMAC_OUTPUT=${OUT:-2304x1440} WINMAC_WIRE_OVERLAY=0
export WINMAC_FRAME_GRAPH="$W\\frames\\frame" WINMAC_FRAME_GRAPH_EVERY=${EVERY:-300}
export WINMAC_PROGRAM_NAMES=1 WINMAC_HOST_KEYS=${HOST_KEYS:-0} WINMAC_HOST_PADS=${HOST_PADS:-0} WINMAC_PAD_REARM=0
export WINMAC_KEYS_FILE="$W\\keys.txt"
export WINMAC_PROBE="$W\\probe"
# Fast compiles: no whole-program optimization, reuse previous work.
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=${UNITS:-256} CARGO_PROFILE_RELEASE_OPT_LEVEL=${OPT:-1} CARGO_PROFILE_RELEASE_INCREMENTAL=true
export WINMAC_MODS_DIR="${VISE:+$W\\vise}${SCENEMOD:+$W\\scenemod}"
# STANDIN=1: the scene mod plus layer/standin.rs (hooks sga, forwards, counts into data/<tag>.counts).
if [ -n "${STANDIN:-}" ]; then export WINMAC_MODS_DIR="$W\\standin" SGA_STANDIN_OUT="$W\\data\\$1.counts" SGA_STANDIN_EXE="$WINMAC_GAME_DIR\\game_scarlett_master.exe"; fi
# SEAMS=1: the sga layer of seams/ inside winmac.exe (finds sga by itself, forwards and counts; report in data/<tag>.seams).
# SEAMS_ANSWER=name=mode,...: the functions its own code answers (pass | compare | answer); without it all forward.
# A seams run is always the native ARM64 build: only its bridge is built with the layer's encoders (an x86 run
# refused every stream that held a list of ours, runs seams35 and 36).
[ -n "${SEAMS:-}" ] && ARM=1
if [ -n "${SEAMS:-}" ]; then export WINMAC_SGA_SEAMS="$W\\data\\$1.seams" WINMAC_SGA_ANSWER="${SEAMS_ANSWER:-}"; fi
export WINMAC_MENU_FOCUS=1 RAYS=${RAYS:-0} WINMAC_METAL_GPU_TIMES=${TIMES:-1} WINMAC_METAL_GPU_TIMES_ROWS=600
# TIMES=off: no GPU timing at all (its presence alone changes the path).
[ "${TIMES:-}" = off ] && unset WINMAC_METAL_GPU_TIMES WINMAC_METAL_GPU_TIMES_ROWS
# ARM=1: native ARM64 Wine with FEX, as the user plays (play-up-arm64-x.sh), with this recorder's own copy of the prefix.
if [ -n "${ARM:-}" ]; then export WINMAC_WINE_ARM64=1 WINMAC_ARM64_TRANSLATOR=fex WINEPREFIX="$HOME/Downloads/winmac-recorder/target/wineprefix-arm64-rec" WINMAC_MSC_LIB="$HOME/Downloads/winmac-arm64/target/msc/libmetalirconverter.dylib"; [ -d "$WINEPREFIX" ] || { echo 'no recorder prefix: clone it first' >&2; exit 1; }; fi
# PLAIN=1: no call tracing and no captures, for CPU numbers. Use with OPT=3 UNITS=16.
if [ -n "${PLAIN:-}" ]; then unset WINMAC_TRACE_CALLERS WINMAC_FRAME_GRAPH WINMAC_FRAME_GRAPH_EVERY WINMAC_PROGRAM_NAMES WINMAC_PROBE; fi
# NAMES=1: program names in the log also with PLAIN (needed to read GPU times per program).
[ -n "${NAMES:-}" ] && export WINMAC_PROGRAM_NAMES=1
exec "$HOME/Downloads/winmac-recorder/tools/macos/play-logged.sh" ${1:-drive}
