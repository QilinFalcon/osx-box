#!/bin/zsh
# stand.sh <run> [folder of ready-made programs]: starts the game, stands 40 s at road-day with pictures of the window into the run's folder, closes it; ends by itself
cd ${0:A:h:h}/local; D=recordings/$1; W=${WINDOWS:?a program that lists the windows}; [ -n "$2" ] && export READY_MADE=$PWD/$2
for i in {1..90}; do (( $(vm_stat | awk '/wired down/{print int($4*16384/1048576)}') < 6000 )) && break; sleep 1; done
alive(){ pgrep -f 'winmac.ex[e] ru[n]' > /dev/null || { echo "the game has ended"; exit 1; }; }
rest(){ for i in {1..$1}; do alive; sleep 1; done; }
zsh tools/start.sh $1 2>&1 | tail -1; timeout 130 zsh tools/world.sh || { zsh ${0:A:h:h}/reverse-engineering/live-game/stop.sh | tail -1; exit 1; }
gives_up(){ echo "$1"; zsh ${0:A:h:h}/reverse-engineering/live-game/stop.sh | tail -1; exit 1; }
timeout 115 zsh tools/load.sh road-day || gives_up "no scene"
rest 25; echo "at $(timeout 5 zsh tools/ask.sh show | cut -c1-90)"; a=$(tail -1 $D/b.frames | cut -d, -f1)
for n in 1 2 3 4; do w=$(timeout 5 $W | grep '"Height": 753' | head -1 | cut -d' ' -f1); [ -n "$w" ] && timeout 5 screencapture -x -o -l$w $D/stand-$n.png; rest 10; done
b=$(tail -1 $D/b.frames | cut -d, -f1); zsh ${0:A:h:h}/reverse-engineering/live-game/stop.sh | tail -1; cp recordings/layer.txt recordings/log.txt $D/
node -e 'const [f,a,b,n]=process.argv.slice(1);const g=require("fs").readFileSync(f,"utf8").trim().split("\n").slice(1).map(l=>l.split(",").map(Number)).filter(r=>r[0]>+a&&r[0]<=+b).map(r=>r[3]).sort((x,y)=>x-y);console.log(n,g.length,"frames, gpu middle",g[g.length>>1],"10%",g[g.length*.1|0],"90%",g[g.length*.9|0])' $D/b.frames $a $b "$1 ${2:-as usual}"
zsh tools/errors.sh $D
