#!/bin/zsh
# bench.sh <name> [build] [x|s]: MetalWatch VI's standard benchmark as their form wants it, and the report for it.
# Rush Hour in the test game (local/tools/drive/rush.sh: a warm-up, then one measured run), with frame generation off,
# 1280x720 to 1920x1080, all people and cars, full draw distance; Series S unless x is said. Only on AC power: their
# score leaves battery runs out. Prints the MW_BENCH_V22 line and the text of every box of their issue form, and keeps
# both in local/recordings/benchmark/<name>-1/report.txt. Nothing is sent.
here=${0:A:h}; root=${here:h:h:h}; kept=$root/local/recordings/benchmark
name=${1:?usage: bench.sh <name> [build] [x|s]}; build=${2:-host-film-1}; console=${3:-s}
pmset -g batt | grep -q "AC Power" || { print "the Mac runs on its battery: plug it in (their score leaves battery runs out)"; exit 1 }
mkdir -p $kept; settings=$kept/settings-watch-gold-$console.toml
print -l 'everything_ahead = false' 'people = 1.0' 'cars = 1.0' 'draw_distance = 1.0' 'shown = "1920x1080"' 'drawn = "1280x720"' \
    'frames_between = false' 'hdr = false' 'least_anisotropy = 16' 'panel = true' "trainer = \"$root/local/trainer/menu\"" \
    "console = \"$console\"" > $settings
SETTINGS=$settings zsh $root/local/tools/drive/rush.sh $name $build 1 || exit 1
# The commit of the public copy, where one lies beside this repository: what a tester can get.
commit=$(git -C ${root:h}/osx-box rev-parse --short HEAD 2>/dev/null)
python3 -I $here/report.py $kept/$name-1 --commit ${commit:-FILL-IN}
