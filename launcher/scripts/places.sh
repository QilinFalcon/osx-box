# places.sh, read by the other scripts: where everything outside the repository lies.
# Each may be set before the start, or for one Mac in local/places.sh, which is not in git.
# SAVES_FROM may name a folder with saves of WinMac: they are copied where the run has none yet.
repository=${0:A:h:h:h}
play=$repository/local/play
toolchain=$repository/local/toolchain
[[ -f $repository/local/places.sh ]] && source $repository/local/places.sh
# The folder for all a run writes, the saves among it: another one for a test beside a story that is played.
: ${RUN_FOLDER:=$play/run}
: ${WINE:=$toolchain/wine-arm64/bin/wine}
: ${LLVM_MINGW:=$toolchain/llvm-mingw}
: ${WINDOWS_SDK:=$toolchain/arm64ec-sdk}
: ${SHADER_CONVERTER:=$toolchain/libmetalirconverter.dylib}
: ${BCPACK_TABLES:=$toolchain/bcpack-tables.bin}
: ${GAME:=$HOME/Downloads/GTA6 Xbox Own Dump/game_scarlett_master.exe}
: ${LIGHT_PACKS:=${GAME:h}/light-packs}
export PATH=/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:$PATH
wired_megabytes() { vm_stat | awk '/Pages wired down/{printf "%d", $4*16384/1048576}' }
game_runs() { pgrep -f 'game_scarlett_maste[r]' > /dev/null }
