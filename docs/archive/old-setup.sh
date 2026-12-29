#!/bin/zsh
# setup.sh <bundle.tar.gz>: puts this project, the chat and the recorder in place on another Mac. Never overwrites a file that is already there.
set -eu
B=${1:?usage: ./setup.sh /path/to/gta6-m6-bundle.tar.gz}; B=${B:A}; HERE=${0:A:h}; OLD=/Users/you; ID=f40b767b-a7e6-4003-9e8f-ad3a22615da0
[ "$HERE" = "$HOME/Downloads/gta6-ports/binja" ] || { echo "Clone this repo to ~/Downloads/gta6-ports/binja first (now: $HERE)"; exit 1; }
if [ -f "$B.sha256" ]; then [ "$(shasum -a 256 "$B" | cut -d' ' -f1)" = "$(cut -d' ' -f1 "$B.sha256")" ] || { echo 'Bundle is damaged: copy it again.'; exit 1; }; echo 'bundle OK'; else echo 'no .sha256 file beside the bundle: not checked'; fi
S=$(mktemp -d "$HOME/Downloads/gta6-bundle-unpacked.XXXXXX"); tar -xzf "$B" -C "$S"
rsync -a --ignore-existing "$S/gta6-ports/" "$HOME/Downloads/gta6-ports/"
if [ "$HOME" != "$OLD" ]; then
  echo "changing $OLD to $HOME in the scripts"
  grep -rlF "$OLD" "$HERE" --include='*.js' --include='*.sh' --include='*.luau' --include='*.ini' --include='launch.sh' 2>/dev/null | grep -v '/setup.sh$' | while read -r f; do sed -i '' "s#$OLD#$HOME#g" "$f"; done
  grep -rlF 'Users\you' "$HERE/run" --include='*.sh' 2>/dev/null | while read -r f; do sed -i '' "s#Users\\\\you#Users\\\\$(basename "$HOME")#g" "$f"; done
fi
P="$HOME/.claude/projects/$(echo "$HOME" | sed 's#[/.]#-#g')"; mkdir -p "$P/memory"
rsync -a --ignore-existing "$S/chat/$ID.jsonl" "$P/"; [ -d "$S/chat/$ID" ] && rsync -a --ignore-existing "$S/chat/$ID" "$P/"
rsync -a --ignore-existing "$S/chat/memory/" "$P/memory/"
M="$HOME/Documents/projects/WinMac"; R="$HOME/Documents/projects/WinMac-recorder"; BASE=6a23a94
if [ -d "$R" ]; then echo "recorder folder exists already: left alone"
elif [ -d "$M" ]; then
  git -C "$M" cat-file -e $BASE^{commit} 2>/dev/null || git -C "$M" fetch https://github.com/sahib453/WinMac.git main
  git -C "$M" worktree add -b caller-recorder "$R" $BASE && git -C "$R" apply "$HERE/recorder/winmac-recorder.patch" && echo "recorder ready: $R"
  mkdir -p "$R/bench-logs" "$R/target"; rsync -a --ignore-existing "$S/bench-logs/" "$R/bench-logs/"
  # Share the big pieces with your main build, but never its bridge: ours is changed and must stay separate.
  for x in wine-cx wineprefix-play llvm-mingw metal-speaker-trial; do [ -e "$M/target/$x" ] && [ ! -e "$R/target/$x" ] && ln -s "$M/target/$x" "$R/target/$x"; done
else echo "no WinMac at $M: clone it there, then run this again"; fi
G="$HOME/Downloads/GTA6.Xbox.My Own Personal Dump/game_scarlett_master.exe"; [ -f "$G" ] && echo 'game found' || echo "game not found at: $G"
echo; echo "Unpacked copy left in $S (delete it when all is well)."; echo "Continue the chat:  cd ~ && claude --resume $ID"
