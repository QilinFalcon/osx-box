# Benchmark it, and send the result to MetalWatch VI

One command, then you drive, then their form is filled in for you.

    zsh launcher/scripts/metalwatch/bench.sh

1. The game starts with MetalWatch's settings, for this one run: frame generation off, 1280x720 shown at 1920x1080,
   all people and cars, full draw distance. Your own settings come back when the game closes.
2. Load your game, get into a car in the city and drive for 6 minutes or more. No pause menu, no cutscene.
3. Close the game. The report is made, and then one of two:
   - `zsh launcher/scripts/metalwatch/bench.sh send` shows what goes out and asks; on your yes it files the report
     at MetalWatch under your own GitHub name (needs `gh`, signed in). Not tried against their site yet: if their
     board does not pick it up, use the form.
   - Their form, which opens in your browser with the text boxes filled in. GitHub does not fill the six menus from
     a link: choose them as the report lists them, tick the two boxes at the end, send it.

   Nothing is sent without you.

Before: the app is set up and has started the game once (`README.md`), the Mac is plugged in, Low Power Mode is off,
and the Mac has rested for ten minutes. `zsh launcher/scripts/metalwatch/bench.sh report` prints the last report
again; all of them are kept in `~/Library/Application Support/osx-box/benchmarks`.

## For an agent

"Benchmark this and send it to MetalWatch" is: run the command above (it comes back at once), tell your user the
three steps, and when the game has closed run `bench.sh report`. A report that is too short says so: then the drive
was under 3 minutes after the 2 of warm-up. Sending is your user's word, under their own name: show them the
report, and only when they say yes run `SEND=yes zsh launcher/scripts/metalwatch/bench.sh send`; or give them the
form's link at the end of the report. Never close the game for them; a game that is killed while
the GPU works keeps its memory until the Mac restarts.

## What is measured

The graphics layer writes one line for every frame the game made (`run/own/frames/book.txt.frames`); frames the layer
generates between them are never in it. `report.py` takes the longest stretch in the world (frames with 1000 draws or
more, no pause of 5 s), leaves its first 2 minutes out as warm-up, and counts: frames a second on average and at the
median, the mean of the slowest 1 % of frames, the 10th percentile, and frames over 100 ms. Peak wired memory is the
launcher's guard's. The scene is reported as "Open World - Free Roam": a drive by hand is not the same for everybody.

WinMac's scripted Rush Hour scene is played too (`launcher/benchmark/winmac-scene`, `bench.sh rush`), but its player
still needs a trainer menu that is not in this repository.
