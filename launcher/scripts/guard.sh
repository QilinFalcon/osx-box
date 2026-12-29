#!/bin/zsh
# guard.sh <process> <record>: closes the game above 26 GB wired for 8 s, or above 27.5 GB at once.
# Ends with the game, after two hours at most.
source ${0:A:h}/places.sh
over=0; most=0
for i in {1..7200}; do
    kill -0 $1 2> /dev/null || break
    wired=$(wired_megabytes); (( wired > most )) && most=$wired
    (( i % 5 == 1 )) && echo "$(date +%T) wired $wired MB" >> $2/guard.txt
    (( wired > 26624 )) && (( ++over )) || over=0
    (( over >= 8 || wired > 28160 )) && {
        echo "$(date +%T) CLOSED at $wired MB" >> $2/guard.txt
        pkill -TERM -f 'game_scarlett_maste[r]'
    }
    sleep 1
done
echo "$(date +%T) ended, most $most MB" >> $2/guard.txt
# The next run writes over them.
cp $RUN_FOLDER/own/frames/book.txt.frames $2/frames.csv
