# The host, as it stands

What it is and why it is built so: `DESIGN.md`.

    LLVM_MINGW=<folder> WINDOWS_SDK=<folder> ./build.sh <folder>
                                                   the host with the layer, as a Wine prefix takes it
    cargo test --workspace                         the rules, on the Mac
    WINE=... LLVM_MINGW=... WINDOWS_SDK=... trial/run.sh [game's executable]
                                                   the trial program under Wine: no window, no GPU
    WINMAC_MSC_LIB=... HOST_CONVERTER_PROGRAM=target/release/host-converter \
        cargo run --example programs -- <file>...
                                                   the shader programs in the files, translated and converted

The game is started from the folder it lies in, with everything written into the run folder:

    cargo run --release -p host-launcher -- --wine <wine> --host <folder of build.sh> \
        --run <run folder> --converter <libmetalirconverter.dylib> \
        --light-packs <folder> --saves-from <folder> <game's executable>

`--light-packs` names the folder with what the game's own files have given back. `--saves-from`
names the folder of the user in the host before this one; its saves are only read, and copied
into `<run folder>/saves` when that does not exist yet. The layer's own variables (`SEAMS_...`)
pass through; `SEAMS_READY_MADE` takes a path as Wine has it, `Z:/...`.

`<run folder>/settings.toml` may say, each as here when it is left out:

    converters = 3          # programs converted at once; half the performance cores
    shown = "2560x1440"     # the size of the picture, one of the game's modes
    drawn = "1344x756"      # the size the game draws, enlarged by Apple's upscaler
    upscaler = true         # false: two thirds of the shown size a side, by the game's own
    people = 0.5            # how many of the people the game wants are there
    cars = 0.5              # the same for cars, driving and parked
    console = "x"           # "x": the Series X; "s": the Series S, the game's own smaller pools, about 3 GB less memory.
                            # Left out: "x" on a Mac with 24 GB or more, else "s"
    least_anisotropy = 1    # 1 to 16: road and pavement stay sharp further away, for some GPU time; 1: the game's own
    rays = true             # false, and always before the M3: without ray tracing, so with less light from all around
    frames_between = true   # a frame made up between each two of the game's
    interpolator = "ours"   # who makes it: "ours" (the layer's own, made for this game) or "metal" (Apple's MetalFX
                            # frame interpolator); F10 in the game goes from this one to Metal's, to none, and back
    hdr = false             # true: light above the desktop's white, on a screen that has it (docs/engine/hdr.md)
    panel = true            # the counter of frames a second is there from the start; F3 turns it
    lucia_as = "0123456789abcdef"   # the hash of the model Lucia is made with; none: her own

The game's drives are links in the prefix: `G:` is its folder, `P:` its local folder
(`<run folder>/local`), `T:` what it may lose (`<run folder>/temporary`).

It leaves in `<run folder>/own`: `layer.txt` (the layer's report), `refusals.txt` (what the host
did not do, counted), `files_not_there.txt`, `calls.txt` (every function of the host that was
called, with how often), `stops/<address>.txt` (for each fault or `int3`: registers, the stack in
the game's addresses, the last calls with their answers), `refused_writes.txt` (files the game may
not write, at the end), `programs/` (converted programs), `drawn_before`, `sound.txt` (what the
packets of speech took, and where the threads of the sound call `Sleep(0)`)
and `frames/` (the layer's book of frames: a row for each, and one whole frame). The first three
are written every 3 seconds, so a killed game leaves them too. What the host says at
once goes to the error output, each line with `host:`. The launcher waits for the game and gives
its exit code; closing the window ends the game, ending the launcher alone does not.

## Steering

The game sees one controller that is always there: the Mac's controllers, which may come and go,
and the keys and the mouse while the game's window has the keyboard. A click into the window
gives the mouse to the game, Option+Escape or another window takes it back. On foot:

| Key | Does | Key | Does |
|---|---|---|---|
| W A S D | move | mouse, I J K L | look |
| G | walk slowly | left button | shoot |
| Space | sprint | right button, Z | aim |
| Enter | confirm | B | jump |
| Backspace | cancel | Shift | crouch |
| C, Control | reload | F, E | enter a vehicle |
| Tab | wheel of weapons, the mouse points | 1 to 8 | a weapon of the wheel |
| Q, middle button | cover | N | look behind |
| X, Caps Lock | focus | M | map |
| Escape | menu; in a menu or on the map: back | P | pause |
| arrows, or T U O Y | the cross: up, down, left, right | wheel | weapon before or after; nearer while aiming |
| fourth button | drags the left stick | R, fifth button | drags the right stick |
| F3 | the counter of frames a second | F4 | the trainer menu |
| Option | the mouse is a stick and not the camera | V | at the wheel: starts a car without its key; on foot, with the mouse: as R, a lock |

Driving: W S or up and down gas and brake, A D or left and right steer, Space handbrake, G horn,
Z or Q radio, H lights, Shift and Control lean, left button shoots. Flying: W S or the mouse's
buttons throttle, A D turn, the mouse or I K J L or the number keys 8 5 4 6 the stick, Space
fires, G gear. On the map: the left button drags and clicks, the right one confirms, the middle
one is X, the wheel zooms.

`<run folder>/controls.toml` changes keys, a list for each action; the names of the actions are
in `src/input/bindings.rs`:

    [mouse]
    sensitivity = 1.0
    sensitivity_while_aiming = 1.0
    invert_y = false
    map_drag_speed = 1.0
    wheel_zooms = true
    invert_wheel = false
    [on_foot]                 # also [driving] and [flying]
    jump = ["B", "NUM0"]
    interact = ["RIGHT"]

A key that writes something is named by what an American keyboard has in its place, so W A S D lie
under the same fingers on every keyboard; the prompts name what the player's own has written there.
They are drawn when the game opens them: another keyboard chosen later is not followed. `[` and `]`
make the mouse slower and faster (`mouse_slower`, `mouse_faster`) until the run ends; the
sensitivity it has is in `input.txt`, for `controls.toml`.

Where the player drives, flies or has the map open is read from the game's memory, at the places
in `src/input/places.rs`, which hold for one build of the game (SHA-256 e95020b2...a08993).

The game's prompts name these keys, also those of `controls.toml`, as key caps and pictures of
the mouse; where several do the same, the first in the list. On foot, at the wheel, in a plane, in
a menu and on the map they are other ones. A press on a controller brings the Xbox's pictures
back at once, a key or the mouse the others (`src/prompts`, `src/start/prompts.rs`). What has no
key in a place, such as looking in a plane or on the map, keeps the Xbox's picture. A car that is
started without its key asks for both sticks, and the prompt names their keys, not V, which does
both: the host does not know when the game asks for that.

WinMac has these for the keyboard and the mouse, and the host does not: a key that presses the
triggers halfway (O), the camera brought back behind a car, other lengths for a dragged stick and a slow walk. For
controllers: rumble, other buttons for buttons, PlayStation's pictures. Its wheel that turns the
pages of the weapons is left out: it presses the button that already holds the wheel open.

## State

**Tested** means shown by one of the commands above. The last trial, with the game's files: 54
checks, none failed; all 587 imports of the game have an answer. The game was started eight times
on this host, on 25 December; no start since the last of these was dealt with:

1. It stopped itself after 7 seconds: it had no drive `G:`.
2. It read its first pack and stopped at 1416f71fb: it asked `XGCreateTextureComputer` about a
   volume of one texel, was refused, and does not look at the answer.
3. 224 programs were converted and the first present was reached, with no commit to the GPU. Two
   threads stopped, each for a reason of its own. The present waits with `monitorx` and `mwaitx`
   (144fb0bd7), which the emulator does not know: the four in the game are replaced when it
   starts. And 140f2cc3e maps pages and empties addresses in one call, with 0 in the place of a
   page: that was refused as a page never given, and is done now.
4. It drew its first screen, 30 frames a second, and took no key: it leaves out a device whose
   information does not name gamepads among its input (1402990ee), and ours named none.
5. A was taken and a film played; after 13 seconds it stopped at 14027d954. 19 reads had been
   refused for pages never given. The game puts reads into a queue, then shows the pages they go
   to, then submits (1400e88f0); the host looked at the pages when a read came into the queue, so
   it found none, or those of before. It looks when the queue is submitted now.
6. No read was refused, and it stopped at the same place, which had another cause: it reads a
   small texture on the processor, three frames after the GPU has copied it (14012381a), and asks
   the texture computer where a texel lies (its method +0x30). The host had no such method and
   answered with the code of a refusal, 80070032, which the game added to the address of the
   texture. It has the method now, and +0x48, which copies a level out. Where the game calls a
   method the host does not have, the run ends with its record: no answer is safe there.
7. It loaded for half a minute behind its drawn picture, 820 frames, and stopped where the layer
   reads a streamed texture: at 7de7170800 no pages were shown. On the console such addresses are
   zeros and can be used, and so they are here now. Whether pages should have been there is not
   known: `used_without_pages.txt` says which were used and show none at the end.
8. It hung at the first mapping of pages. The host asked macOS there which pages were used, for a
   report, with room for a byte for each 16 KiB; to a process of Wine macOS gives a byte for each
   4 KiB. The rest went over the way back on the stack. Nothing is measured on that path any more,
   and a call that does not come back for five seconds leaves a record with its thread's stack.

What a refusal does to the game was looked up in its code [read]: 63 of the 64 methods of the
runtime that are refused, at every call of them; the 64th is not called. No refusal leads to a stop
or to a variable nobody set. The same holds for the calls of memory, files, sound and the upscaler,
but for memory that runs out: there the game stops itself. Not looked up: Media Foundation, which
is Wine's. The game does not ask how a read went, nor whether pages were shown by
`XMemMapPhysicalPagesScatter` [read]: where one of these fails, the host ends the run and says why.

| Module | State |
|---|---|
| launcher | tested with the trial program: makes the prefix and the drives, starts the copy at its base, reads the settings, refuses and names writes into the game's folder, closes the network |
| start | tested: detour of the entry point, import slots replaced, the record of a stop, the end by the window's last message. Ran with the game |
| memory | tested: allocations, reservations, physical pages at two addresses, the rules. Not tested: the statistics, the allocator the game exports, several threads, the layer as listener |
| refusals | tested |
| instructions | tested: the trial runs what is replaced, and `clzero`, `clwb` and `insertq`, which the emulator knows; in the game's executable the four are found and nothing else |
| runtime | tested: task queues, asynchronous calls, a user, the local folder. Refused: two interfaces nobody knows; the game goes on without both [read] |
| files | tested: plain and packed pieces, into memory and into physical pages; a pack of the game's read over its holes. BCPack is the converter's alone |
| graphics | tested: the root signature, the texture layouts, the upscaler's questions. volumes are put to their places and read back by the layer's rules, no volume of the game was compared. Ran with the game: the making of the device. Never run: the ray builder. Refused: layouts with several samples, which no call was seen to ask for [read] |
| shader_conversion | tested: both descriptions, the order, the threads, the file of what was drawn, the arguments, the converted programs on the disk, several converters with the same outcome; the 10 programs in the game's executable and the 52 in its ray builder are translated and converted, on the Mac and under Wine. Seen by hand with programs of a capture: mesh programs and rectangles. Never run: a converted program on the GPU, a pipeline of the game |
| audio | tested: the hardware's memory, a packet of speech; waves (XMA): ten streams of the game give FFmpeg's samples to 2.4e-7, a stream through the record, from its middle, with repeats and handed on to a second record (by hand), and one through the game's calls (trial). [guess]: that the last quarter of a repeat is played too. Refused: rooms |
| input | tested: keys and mouse as sticks, buttons and camera, each state of the player from memory made up for the test, a message of a key that comes out as a button (trial). Read only: the places in the game's memory, from WinMac. Not run: the pointer held, the mouse in a real window, a real controller. Refused: rumble. The game does not hear that a controller was taken away |
| prompts | tested: a movie made up for the test is redrawn and read again, each picture from the bindings (Mac); the game's search for a class is answered with the look that holds (trial). Read only: the places in the game, from WinMac. Not run: the game's own movie, a real controller |
| saves | tested: written, listed, read, deleted; six saves copied from the host before. Not tested: the game reading one |

Lines without empty ones, comments apart:

| Module | Code | Tests | Comments |
|---|---|---|---|
| `shader_conversion` | 1416 | 498 | 206 |
| `runtime` | 1689 | 185 | 355 |
| `files` | 701 | 137 | 109 |
| `memory` | 630 | 122 | 128 |
| `audio` | 921 | 188 | 182 |
| `graphics` | 670 | 142 | 106 |
| `start` | 1777 | 0 | 406 |
| `input` | 1567 | 402 | 212 |
| `prompts` | 1580 | 248 | 180 |
| `saves` | 118 | 56 | 18 |
| `calls` | 276 | 65 | 46 |
| `refusals, settings, instructions, patterns, native, lib` | 206 | 26 | 62 |
| `native/ (macOS)` | 607 | 52 | 124 |
| `launcher` | 444 | 49 | 73 |
| `ahead` | 316 | 56 | 27 |
| `build.sh, trial/run.sh` | 42 | 14 | 23 |
| `trial, examples` | 43 | 1170 | 143 |
| `xma/ (not ours, but for lib.rs)` | 3172 | 199 | 468 |
