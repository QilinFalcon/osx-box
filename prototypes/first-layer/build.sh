#!/bin/zsh
# build.sh [out folder]: builds standin.dll (x86, so the title's own code can jump into it) with WinMac's linker script.
set -e; D=${0:A:h}; O=${${1:-$D/out}:A}; mkdir -p $O; W=$HOME/Downloads/winmac-recorder; cd $W
PATH=$(ls -d ~/.rustup/toolchains/1.98*/bin | head -1):$PATH rustc --crate-type cdylib --edition 2024 -O --target x86_64-pc-windows-gnullvm -C linker=$W/tools/macos/gnullvm-cc.sh -o $O/standin.dll $D/standin.rs; ls -la $O/standin.dll
