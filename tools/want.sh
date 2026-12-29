#!/bin/zsh
# want.sh <run folder> <words ...>: a request to the frame book of a running game
B=${0:A:h:h}/${1#$PWD/}; B=${B%/}/b.wanted; shift; echo "$*" > $B.part; mv $B.part $B
