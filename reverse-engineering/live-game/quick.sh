#!/bin/zsh
# quick.sh <tag>: a short live run for correctness checks of the seams layer (not for frame times: use spot.sh).
# Starts the game as spot.sh does, loads one scene, and ends as soon as the seams report shows enough, a difference,
# or the time is up. Every wait is a 1 s check for the state wanted. Prints the report's result lines, takes one
# picture, and always closes the game.
#   SCENE=street-day   the scene to load
#   ENOUGH=20000       (0: no such check) every "answered"/"watched" line of the report must show at least this many equal calls
#   LOG_DONE=<regex>   also needed, if set: a line of the game's log
#   LOG_FAIL=<regex>   ends the run at once: a line of the game's log (besides an unhandled exception)
# Always ends as FAILED at once: a stream the bridge refused ("did not decode", "seams ... was refused"), a host that
# cannot encode the layer's lists, and a bridge whose last GPU line in the scene shows no dispatch and no draw. A run
# in which nothing is drawn must not look good.
#   REPORT_DONE=<regex>  also needed, if set: a line of the seams report (with ENOUGH=0: ends the run by itself)
#   MAX=90             seconds in the scene at most
#   PAST_DIFFERENCES=1  do not end at the first difference (a run that collects findings)
#   BUILT=1            use the winmac.exe that is there; do not build (so the tree may be edited while this waits)
setopt nobgnice nullglob
R=${0:A:h}; cd $R; M=$R/scenemod; T=$1; L=$HOME/Downloads/winmac-recorder/bench-logs/$T.log; S=data/$T.seams
rm -f $M/{cmd,out,status} $L $S
results() { /usr/bin/grep -E '^(answered|watched|first difference) | routed|not installed|nothing installed' $S 2>/dev/null; }
finish() { echo "$1 $(date +%T)"; results; [ -n "${LOG_DONE:-}${LOG_FAIL:-}" ] && /usr/bin/grep -aE "${LOG_DONE:-$LOG_FAIL}|${LOG_FAIL:-$LOG_DONE}" $L | tail -3 | cut -c1-220; ./stop.sh; exit $2; }
fail() { tail -3 $L | cut -c1-200; finish "FAILED: $1" 1; }
alive() { kill -0 $J 2>/dev/null && ! /usr/bin/grep -qa 'WinMac: unhandled exception' $L; }
ask() { rm -f $M/out; echo "$*" > $M/cmd.part; mv $M/cmd.part $M/cmd; for i in {1..${ASK_TENTHS:-250}}; do [ -f $M/out ] && { cat $M/out; return 0; }; sleep 0.1; done; rm -f $M/cmd; echo "no answer"; return 1; }
different() { [ -n "${PAST_DIFFERENCES:-}" ] && return 1; results | /usr/bin/grep -qE 'different [1-9]|^first difference '; }
enough() { results | awk -v need=${ENOUGH:-20000} '/^(answered|watched) /{n++; ok=0; for(i=1;i<NF;i++) if($i=="equal" && $(i+1)+0>=need) ok=1; if(!ok) bad=1} END{exit !(n>0 && !bad)}'; }
log_done() { [ -z "${LOG_DONE:-}" ] || /usr/bin/grep -qaE "$LOG_DONE" $L; }
report_done() { [ -z "${REPORT_DONE:-}" ] || /usr/bin/grep -qE "$REPORT_DONE" $S 2>/dev/null; }
log_fail() { [ -n "${LOG_FAIL:-}" ] && /usr/bin/grep -qaE "$LOG_FAIL" $L; }
NOTHING_RUNS='did not decode|seams [a-z ]*was refused|stream refused|cannot encode the lists of the sga layer'
nothing_runs() { /usr/bin/grep -qaE "$NOTHING_RUNS" $L || /usr/bin/grep -a 'winmac_metal: gpu times' $L | tail -1 | /usr/bin/grep -qE '\(0 dispatches\).*\(0 draws\)'; }
[ -n "${BUILT:-}" ] && export _WINMAC_WIN_BUILT=1
VISE= SCENEMOD=1 nohup ./launch.sh $T > data/$T.txt 2>&1 & J=$!
for i in {1..900}; do sleep 1; alive || fail 'game ended while starting'; [ -n "$(./winid | awk '($2=="wine" || $2=="winmac") && $3>1000')" ] && break; done; echo "window up $(date +%T)"
for i in {1..240}; do alive || fail 'game ended before the save loaded'; ASK_TENTHS=10 ask show | /usr/bin/grep -q '^position' && break; ./key 0.5 Enter; done
ask show | /usr/bin/grep -q '^position' || fail 'save did not load'; echo "in the world $(date +%T)"
for i in {1..60}; do alive || fail 'game ended before the scene loaded'; ask load ${SCENE:-street-day} > data/$T.load && break; sleep 1; done; echo "scene $(date +%T): $(head -1 data/$T.load | cut -c1-120)"
for i in {1..${MAX:-90}}; do
  sleep 1; alive || fail 'game ended in the scene'
  log_fail && fail 'the log shows a failure'
  /usr/bin/grep -qs '^nothing installed' $S && fail 'the seams layer is not in the game'
  nothing_runs && { /usr/bin/grep -aE "$NOTHING_RUNS|winmac_metal: gpu times" $L | tail -2 | cut -c1-220; ./shot $T-quick; fail 'the GPU is given nothing, or a stream was refused'; }
  different && { ./shot $T-quick; finish 'DIFFERENT' 1; }
  [ ${ENOUGH:-20000} -gt 0 ] && ! enough && continue
  report_done && log_done && { ./shot $T-quick; finish 'enough' 0; }
done
./shot $T-quick; finish 'time is up' 2
