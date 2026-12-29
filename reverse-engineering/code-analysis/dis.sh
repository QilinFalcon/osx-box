#!/bin/zsh
# dis.sh <address> [bytes]: disassembles the game exe at an address with the real addresses shown.
T=$(mktemp -d); D=${0:A:h}; node -e 'const fs=require("fs");const a=parseInt(process.argv[1],16),n=+process.argv[2];const f=fs.openSync(process.argv[3]);const b=Buffer.alloc(n);fs.readSync(f,b,0,n,a-0x140001000+0x400);fs.writeFileSync(process.argv[4],b)' $1 ${2:-256} $D/../game_scarlett_master.original.exe $T/f.bin
B=$HOME/Downloads/winmac-arm64/target/llvm-mingw/bin; $B/llvm-objcopy -I binary -O elf64-x86-64 --rename-section .data=.text,code $T/f.bin $T/f.o && $B/aarch64-w64-mingw32-objdump -d --no-show-raw-insn --adjust-vma=0x$1 $T/f.o | sed -e 's/<_binary[^>]*>//' | grep -E '^ +[0-9a-f]+:'; rm -r $T
