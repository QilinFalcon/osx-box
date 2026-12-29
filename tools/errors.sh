#!/bin/zsh
# errors.sh <run folder>: whether a commit of the run ended in an error, by the layer's own counter; says so when the counter is not there
f=$1/layer.txt; n=$(grep -a -o "A COMMIT ENDED IN AN ERROR ([^)]*) [0-9]*" $f 2>/dev/null | awk '{print $NF}' | sort -n | tail -1)
[[ $n == <-> ]] || { echo "NOT KNOWN: no counter in $f"; exit 1; }
(( n )) && { echo "A COMMIT ENDED IN AN ERROR"; grep -a -h -m1 "A COMMIT ENDED IN AN ERROR:" $1/{layer,log,out}.txt; exit 1; }; echo "no commit ended in an error"
