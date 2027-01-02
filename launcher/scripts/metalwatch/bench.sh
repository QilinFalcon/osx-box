#!/bin/zsh
# bench.sh [x|s]: a MetalWatch VI benchmark of the app, and their form filled in. See docs/benchmark.md.
#
# Puts their settings into the app's run folder (no frames between, 1280x720 shown at 1920x1080, all people and cars,
# full draw distance), starts the app and comes back at once. The player drives through the city for 6 minutes or
# more and closes the game. A watcher started here then puts the player's settings back, writes the report
# (report.py: the MW_BENCH_V22 line and every box of their form) and opens their form in the browser with the boxes
# filled in. Nothing is sent from here: the player reads the form and sends it under their own name.
#
#   bench.sh [x|s]          start; x or s is the console the game plays as (as the app chooses, if left out)
#   bench.sh report         the last report again; with a game still open: what is missing
#   bench.sh send           the last report as an issue at MetalWatch, by gh under your own name, after it asks you
#   bench.sh rush <name> [build] [x|s]    WinMac's Rush Hour scene, where this Mac has the scene's player (local/tools/drive)
#
# APP=<osx-box.app> where the app is not in /Applications, ~/Applications or local/app-out of this repository.
# ON_BATTERY=1 to measure on the battery all the same: their score leaves such runs out.
here=${0:A:h}; root=${here:h:h:h}
kept="$HOME/Library/Application Support/osx-box"; run="$kept/run"; results="$kept/benchmarks"
home_of_the_project=https://github.com/QilinFalcon/osx-box
their_issues=metalwatch-vi/metalwatch-vi.github.io
# No game is closed from here; after this long the watcher only gives up waiting.
longest_seconds=$((3 * 3600))
setopt nobgnice nullglob

running() { pgrep -f 'game_scarlett_maste[r]' > /dev/null }
on_ac() { pmset -g batt | grep -q "AC Power" }
# The commit a tester can get: this clone's where it is one of the public project, else the public copy's beside it.
commit() {
    local at=$root
    [[ $(git -C $at remote get-url origin 2> /dev/null) == *osx-box* ]] || at=${root:h}/osx-box
    git -C $at rev-parse --short HEAD 2> /dev/null || print FILL-IN
}
put_back() {
    [[ -e "$run/settings.before-benchmark" ]] && mv -f "$run/settings.before-benchmark" "$run/settings.toml"
    [[ -e "$run/settings.none-before-benchmark" ]] && rm -f "$run/settings.none-before-benchmark" "$run/settings.toml"
    return 0
}

case $1 in
rush)
    shift; name=${1:?usage: bench.sh rush <name> [build] [x|s]}; build=${2:-host-film-1}; console=${3:-s}
    [[ -e $root/local/tools/drive/rush.sh ]] || { print "this Mac has no player for the scene (local/tools/drive/rush.sh)"; exit 1 }
    on_ac || { print "the Mac runs on its battery: plug it in (their score leaves battery runs out)"; exit 1 }
    film=$root/local/recordings/benchmark; mkdir -p $film; settings=$film/settings-watch-gold-$console.toml
    print -l 'everything_ahead = false' 'people = 1.0' 'cars = 1.0' 'draw_distance = 1.0' 'shown = "1920x1080"' \
        'drawn = "1280x720"' 'frames_between = false' 'hdr = false' 'least_anisotropy = 16' 'panel = true' \
        "trainer = \"$root/local/trainer/menu\"" "console = \"$console\"" > $settings
    SETTINGS=$settings zsh $root/local/tools/drive/rush.sh $name $build 1 || exit 1
    exec python3 -I $here/report.py $film/$name-1 --url $home_of_the_project --commit $(commit)
    ;;
report)
    found=("$results"/*(/om[1])); last=$found[1]
    [[ -n $last ]] || { print "no benchmark yet: zsh launcher/scripts/metalwatch/bench.sh"; exit 1 }
    if [[ -e "$last/report.txt" ]]; then cat "$last/report.txt"; exit 0; fi
    running && { print "the game is still open: drive for 6 minutes or more, then close it"; exit 1 }
    cat "$last/watcher.txt" 2> /dev/null; exit 1
    ;;
send)
    # The last report as an issue at MetalWatch, under the sender's own GitHub name (gh). Only on their yes.
    found=("$results"/*(/om[1])); last=$found[1]
    [[ -e "$last/issue.md" ]] || { print "no report to send yet: zsh $0, then drive"; exit 1 }
    who=$(gh api user --jq .login 2> /dev/null) || { print "gh is not signed in (brew install gh; gh auth login), or use the form: zsh $0 report"; exit 1 }
    print -l "To $their_issues, in public, as $who:" "" "  $(< "$last/issue-title.txt")" "" "and you confirm:" \
        ${(f)"$(grep '^- \[x\]' "$last/issue.md" | sed 's/^- \[x\]/  -/')"} ""
    if [[ $SEND != yes ]]; then
        [[ -t 0 ]] || { print "not sent: this asks the one who sends it. Say SEND=yes once they have agreed."; exit 1 }
        read -q "?Send it? [y/N] " || { print "\nnot sent"; exit 1 }; print
    fi
    gh issue create -R $their_issues --title "$(< "$last/issue-title.txt")" --body-file "$last/issue.md" --label benchmark 2> /dev/null \
        || gh issue create -R $their_issues --title "$(< "$last/issue-title.txt")" --body-file "$last/issue.md"
    exit $?
    ;;
watch)
    # Started by this script, detached: bench.sh watch <folder of the results> <commit>
    into=$2
    end=$((SECONDS + 900)); until running || (( SECONDS > end )); do sleep 2; done
    running || { put_back; print "the game did not start: look at $run/out.txt" > "$into/watcher.txt"; exit 1 }
    end=$((SECONDS + longest_seconds)); while running && (( SECONDS < end )); do sleep 3; done
    cp "$run/own/frames/book.txt.frames" "$into/frames.csv" 2> /dev/null
    cp "$run/guard.txt" "$run/settings.toml" "$into/" 2> /dev/null
    running || put_back
    python3 -I $here/report.py "$into" --url $home_of_the_project --commit $3 --open > "$into/watcher.txt" 2>&1 \
        || osascript -e "display notification \"$(tail -1 "$into/watcher.txt" | tr -d '"\\')\" with title \"osx-box benchmark\"" 2> /dev/null
    exit 0
    ;;
esac

console=$1
[[ -z $console || $console == [xs] ]] || { print "usage: bench.sh [x|s]"; exit 1 }
app=$APP
for place in /Applications/osx-box.app ~/Applications/osx-box.app $root/local/app-out/osx-box.app; do
    [[ -z $app && -x $place/Contents/MacOS/osx-box ]] && app=$place
done
[[ -n $app ]] || { print "no osx-box.app: make it (README.md, \"Get the app\") or say APP=<path to osx-box.app>"; exit 1 }
grep -q "^converted yes" "$kept/places.txt" 2> /dev/null \
    || { print "the app is not set up yet: open it once and let it finish ($app)"; exit 1 }
running && { print "a game is open: close it first"; exit 1 }
xcrun -f python3 > /dev/null 2>&1 || { print "no python3: xcode-select --install"; exit 1 }
if ! on_ac && [[ -z $ON_BATTERY ]]; then
    print "the Mac runs on its battery: plug it in (their score leaves battery runs out), or say ON_BATTERY=1"; exit 1
fi
pmset -g | grep -q "lowpowermode *1" && { print "Low Power Mode is on: turn it off (System Settings, Battery)"; exit 1 }

# A benchmark that was cut off left the player's settings aside: they come back first.
put_back
if [[ -e "$run/settings.toml" ]]; then cp "$run/settings.toml" "$run/settings.before-benchmark"; else : > "$run/settings.none-before-benchmark"; fi
# The player's own lines stay, but for what the benchmark sets.
ours='^ *(people|cars|draw_distance|shown|drawn|upscaler|frames_between|hdr|console) *='
{
    grep -Ev "$ours" "$run/settings.before-benchmark" 2> /dev/null
    print -l 'people = 1.0' 'cars = 1.0' 'draw_distance = 1.0' 'shown = "1920x1080"' 'drawn = "1280x720"' \
        'upscaler = true' 'frames_between = false' 'hdr = false'
    # Written down, so that the report knows it: as the app chooses by the Mac's memory.
    (( $(sysctl -n hw.memsize) < 24 * 1073741824 )) && chosen=s || chosen=x
    print "console = \"${console:-$chosen}\""
} > "$run/settings.toml.new" && mv -f "$run/settings.toml.new" "$run/settings.toml"

into="$results/$(date +%Y%m%d-%H%M%S)"; mkdir -p "$into"
{ pmset -g therm; pmset -g batt | head -1 } > "$into/mac.txt"
nohup "$app/Contents/MacOS/osx-box" > "$into/app.txt" 2>&1 &!
nohup zsh $0 watch "$into" $(commit) > /dev/null 2>&1 &!

print -l "The game is starting, with MetalWatch's settings for this one run." "" \
    "  1. Load your game and get into a car in the city." \
    "  2. Drive for 6 minutes or more. No pause menu, no cutscene." \
    "  3. Close the game." "" \
    "Then the report is made and their form opens in your browser. To send it without the form: zsh $0 send" \
    "The report again: zsh $0 report" "Your own settings come back when the game closes."
