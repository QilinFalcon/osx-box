# The profiler of a whole GPU frame

One run of the test game measures everything of a scene that stands still and makes a page of it. No Metal capture is
taken, so a whole frame at full size fits. `local/tools/profiler/profile.sh <name> [build] [scene]` does all of it; the
page is `local/recordings/profiler/<name>/index.html` and holds pictures of the game, so it stays on this Mac.
`page.js <folder> <other folder>` makes the page again with the change of every pass against another run.

| Shown | Where it comes from |
|---|---|
| The engine's name of each program | `xbox-host/ahead/examples/names_by_the_engine.rs`: the containers in `shaders.rpf` keep it; matched to our 16 digits through the kept parts. Once after each change of the shader translator |
| Time of each pass | the frame book's timed frames, mean of 24, and 24 more at the end of the run |
| Time inside a compute pass | request `commands timed`: a clock at every barrier of the pass. What runs side by side between two barriers is one step and one number. (A clock for each dispatch kept them apart and gave 61.6 ms where the frame took 18.2; steps gave 24.3 for 20.9) |
| Standing still, and the commit that shows the frame | `GRAPHICS_LAYER_COMMITS=<file>`: a row for every commit, with and without timed frames |
| Cost of each kind of draw | request `trial without <programs> ... every 12 frames`: its draws are left out in turns with whole frames, four times, and the pass's own clock is compared. A tile GPU has no clock between two draws of a pass. Later draws then cover what was hidden, so a row is a lower bound |
| Geometry or pixels | request `trial of the parts of <place> every 6 frames` (`parts.js`): the pass whole, with one pixel a draw, and with no draw. Culling reads the depth of the frame, so only passes before the next culling compare cleanly |
| What a kind of draw is in the picture | request `leave out <programs>`, a picture of the window, `trial off` |
| Vehicles, people, plants, ... | from the names in a program's shader file, not from the engine's objects |

The same place is measured again without the game's cars (`<name>/without-cars`), and the page shows the change of each pass.

Requests are written into `<run>/own/frames/book.txt.wanted` (`frame_book/trial.rs`).

Not covered: a single draw or a single object (all draws of one pair of programs are one row), and the kinds of draw of passes
under 0.3 ms or with so many kinds that each would be lost in the scatter: their pass's time says what they cost.
