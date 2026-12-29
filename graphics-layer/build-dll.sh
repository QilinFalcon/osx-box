#!/bin/zsh
# build-dll.sh <folder>: builds seams.dll for the game's process (x86-64, linked with WinMac's
# linker script) and puts it in <folder>, which WinMac loads when WINMAC_MODS_DIR names it.
set -e
here=${0:A:h}
out_folder=${1:?usage: build-dll.sh <folder>}
recorder=$HOME/Downloads/winmac-recorder
export PATH=/opt/homebrew/opt/rustup/bin:$PATH
export CARGO_TARGET_DIR=$recorder/target
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=$recorder/tools/macos/gnullvm-cc.sh
cd $here
cargo build --offline --release --lib --target x86_64-pc-windows-gnullvm
mkdir -p $out_folder
cp $CARGO_TARGET_DIR/x86_64-pc-windows-gnullvm/release/seams.dll $out_folder/seams.dll
ls -la $out_folder/seams.dll
