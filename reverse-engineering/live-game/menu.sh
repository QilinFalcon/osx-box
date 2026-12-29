#!/bin/zsh
# menu.sh <action> [row]: drives the VISE menu through its local control port. menu.sh state prints the menu. Actions: open close up down left right select back run.
V=/Users/you/Downloads/gta6-ports/binja/run/vise; H="Authorization: Bearer $(cat $V/token.txt)"; U=http://127.0.0.1:19660/v1/menu
if [ $1 = state ]; then curl -s -m 5 -H @- $U <<<"$H"; else curl -s -m 5 -H @- -H 'Content-Type: application/json' -X POST $U/action --data-raw "{\"action\":\"$1\",\"key\":\"${2:-}\"}" <<<"$H"; fi; echo
