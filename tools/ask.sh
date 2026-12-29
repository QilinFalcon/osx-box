#!/bin/zsh
# ask.sh <command ...>: a word to the scene tool in the game (show | load street-day | time 13 0 | quiet on|off | menu | tex)
M=${0:A:h:h}/scenemod; rm -f $M/out; echo "$*" > $M/cmd.part; mv $M/cmd.part $M/cmd; for i in {1..80}; do [ -f $M/out ] && { cat $M/out; exit 0; }; sleep 0.1; done; rm -f $M/cmd; echo "no answer"; exit 1
