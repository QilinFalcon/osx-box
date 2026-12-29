#!/bin/zsh
# Launches the recorder build of WinMac on a copy of the saves.
set -eu
W='Z:\private\tmp\claude-501\s\612034076056\scratchpad'
export WINMAC_TRACE_CALLERS="$W\\callers.txt"
export WINMAC_DATA_DIR="$W\\testdata"
export WINMAC_CONTROLS_FILE="$W\\testdata\\controls.ini"
export WINMAC_GAME_DIR='Z:\Users\you\Downloads\GTA6.Xbox.My Own Personal Dump'
export WINMAC_GAME_EXE="$HOME/Downloads/GTA6.Xbox.My Own Personal Dump/game_scarlett_master.exe"
export WINMAC_OUTPUT=1280x720
export WINMAC_FRAME_GRAPH="$W\\frames\\frame" WINMAC_FRAME_GRAPH_EVERY=300
export WINMAC_PROGRAM_NAMES=1 WINMAC_HOST_KEYS=0
export WINMAC_KEYS_FILE="$W\\keys.txt"
# Fast compiles: no whole-program optimization, reuse previous work.
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=256 CARGO_PROFILE_RELEASE_OPT_LEVEL=1 CARGO_PROFILE_RELEASE_INCREMENTAL=true
export RAYS=1 WINMAC_METAL_GPU_TIMES=1 WINMAC_METAL_GPU_TIMES_ROWS=100
exec "$HOME/Documents/projects/WinMac-recorder/tools/macos/play-logged.sh" ${1:-drive}
