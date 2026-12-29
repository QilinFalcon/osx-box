#!/bin/zsh
# twice.sh <book> <folder for pictures> [speed]: once the car is that fast, small pictures of every step of two frames some seconds apart, and the window at each
B=$1; O=$2; V=${3:-18}; H=${0:A:h}; mkdir -p $O
for i in {1..500}; do s=$(zsh $H/ask.sh tex | sed -nE 's/.*speed ([0-9]+).*/\1/p'); [ "${s:-0}" -ge $V ] && break; sleep 1; done
[ "${s:-0}" -ge $V ] || { echo "never that fast"; exit 0; }
W=$(swift $O/../win.swift 2>/dev/null | grep -oE '^[0-9]+' | head -1)
for n in 1 2; do
  screencapture -x -o -l$W $O/at$n.png; zsh $H/ask.sh show
  echo "every target of 1 frames after 1200 draws" > $B.wanted.tmp; mv $B.wanted.tmp $B.wanted; sleep 3
done
ls -d $B.frame*.pictures
