#!/bin/zsh
# size.sh <run>: standing 40 s, then the route; ends by itself
cd ${0:A:h:h}/local; D=recordings/$1; SECONDS=0
alive(){ pgrep -f 'winmac.ex[e] ru[n]' > /dev/null || { echo "the game has ended after $SECONDS s"; exit 1; }; }
rest(){ for i in {1..$1}; do alive; sleep 1; done; }
timeout 130 zsh tools/world.sh || exit 1
timeout 8 zsh tools/ask.sh load road-day quiet; rest 30; a=$(tail -1 $D/b.frames | cut -d, -f1); rest 40; b=$(tail -1 $D/b.frames | cut -d, -f1)
timeout 215 zsh tools/route.sh $PWD/$D; c=($(cat $D/flight.txt))
node -e 'const [f,...n]=process.argv.slice(1);const r=require("fs").readFileSync(f,"utf8").trim().split("\n").slice(1).map(l=>l.split(",").map(Number));const s=(a,b,t)=>{const q=r.filter(x=>x[0]>a&&x[0]<=b);for(const [k,i] of [["gap",2],["gpu",3]]){const v=q.map(x=>x[i]).sort((x,y)=>x-y);console.log(t,k,"mean",(v.reduce((x,y)=>x+y,0)/v.length).toFixed(2),"middle",v[v.length>>1].toFixed(2),"worst 5%",v[Math.floor(v.length*.95)].toFixed(1),v.length,"frames")}};s(+n[0],+n[1],"standing");s(+n[2],+n[3],"moving")' $D/b.frames $a $b $c[1] $c[2]
