#!/bin/zsh
# front.sh: brings the game window to the front.
P=$(pgrep -f 'winmac-recorder/target/[^ ]*/release/winmac.exe run' | tail -1)
osascript -e "tell application \"System Events\" to set frontmost of (first process whose unix id is $P) to true"
