#!/bin/zsh
# route.sh <run folder>: the same way for every build. Loads road-day without traffic, takes 4 timed frames standing, flies user1.route at 18 m/s and takes a timed frame every 120 m into <run folder>/listed/
# Ends by itself: after 200 s in all, when the game is gone, when the flight has not moved for 6 s, or when the camera is not with the character.
cd ${0:A:h:h}; D=$1; mkdir -p $D/listed; SECONDS=0; MOST=200
ask(){ timeout 5 zsh tools/ask.sh "$@"; }
taken(){ [ -s $D/b ] && mv $D/b $D/listed/$1; }
frame(){ tail -1 $D/b.frames | cut -d, -f1; }
gives_up(){ echo "GIVEN UP after $SECONDS s: $1"; ask fly stop; exit 1; }
runs(){ pgrep -f 'winmac.ex[e] ru[n]' > /dev/null || { echo "GIVEN UP: the game has ended"; exit 1; }; }
until [[ "$(ask show)" == position* ]]; do runs; (( SECONDS > 40 )) && gives_up "no player"; sleep 1; done
ask load road-day quiet > /dev/null; sleep 20
for i in 1 2 3 4; do taken standing-0$i; sleep 2; done
begins=$(frame); [[ "$(ask fly user1 18)" == "flying at"* ]] || gives_up "the flight did not begin"
next=60; last=-1; moved=$SECONDS
while true; do
  runs; a=$(ask fly); [[ $a == "not flying"* ]] && break
  m=${${a#*flown }%% m*}
  if [[ $m == <-> ]]; then
    (( m > last )) && { last=$m; moved=$SECONDS; }
    (( m >= next )) && { taken $(printf 'at-%04d' $next); next=$((next+120)); }
  fi
  (( SECONDS - moved > 6 )) && gives_up "no movement since $last m"
  (( SECONDS > MOST )) && gives_up "$MOST s are over at $last m"
  if (( m >= 40 && SECONDS % 5 == 0 )); then
    c=$(ask fly seen); c=${${c#*at \[}%%,*}; p=${${a#*position \[}%%,*}
    [[ $c == (-|)<->* && $p == (-|)<->* ]] && (( c - p > 60 || p - c > 60 )) && gives_up "the camera is at $c, the character at $p"
  fi
  sleep 0.4
done
echo "$begins $(frame)" | tee $D/flight.txt; echo "flown $last m in all, $SECONDS s"
awk -F, 'NR>1&&$3>0{k++} END{if(!k)print "NO PICTURE REACHED THE SCREEN: another window covers the game, frame times are not those of play"}' $1/screen.csv
