# WinMac's benchmark scenes, played here

WinMac has scripted benchmark scenes: a small file of numbers (where to start, the clock, the weather, a path on foot, a
vehicle, a drive as timed points, junctions that turn green) that its loader plays the same way every time
(`docs/scenes.md` and `crates/winmac-loader/src/scene` in https://github.com/sahib453/WinMac). This folder plays the same
scene files in this port, so that one scene is the same work for both.

| File | What it is |
|---|---|
| `rush.cpp` | The player: a port of WinMac's (`scene.rs`, `player.rs`, `route.rs`, `traffic.rs`, `vehicle.rs`, `world.rs`), by sahib453 and the WinMac contributors, GPL-3.0-or-later. The same script calls with the same numbers and times |
| `scene_header.js` | Makes `rush_scene.hpp` from a scene file. No scene is kept here: they are WinMac's, served by its own server |
| `rush.sh` | The run as it was made: starts the game, loads a save, runs the player, counts, and asks the layer for a film |

## What is ours and not WinMac's

- The scene file is not changed: route, times, vehicle, densities, lights and the 60 measured seconds are its own.
- One thing in how the stick is held on foot (marked in `rush.cpp`): a runner who has reached the place the path asks for
  is not turned round to it. Ours reached it 0.3 s before the door opens for boarding, turned, and missed the seat.
- The controller: the player writes buttons, sticks and triggers into shared memory, and the host shows them to the game
  in place of the player's own (`xbox-host/src/input/scripted.rs`).
- The count: the engine's own frame number over the measured seconds, so frames the layer generates are never counted.
- The film: the layer hands each picture it shows to the Mac's video encoder (`graphics-layer/metal/native/metal4_film.h`),
  so no window is captured.

## What it needs that is not in this repository

The player is a script of a trainer menu (a library the host loads each turn of the game's scripts, `trainer` in
`settings.toml`); the one used is built on VISE and is not part of this repository. `rush.sh` also uses small helpers of
ours for keys and windows that live beside the game. So this folder shows exactly what was run; it does not run by itself.

## Results, 1 January 2027

MacBook Pro, M6 (12 GPU cores), 32 GB. "Rush Hour, short" version 1, 60 s measured, ray tracing on, no frames between,
1344x756 drawn and shown at 2560x1440 by MetalFX, people and cars 0.5, draw distance 1. One run each, first run of its
session, filmed by the layer while measured.

| Console | Frames | Frames a second |
|---|---|---|
| Series X | 1647 | 27.45 |
| Series S | 1753 | 29.20 |

Not filmed, first runs of three sessions: Series X 28.16, 28.20, 28.35; Series S 29.61, 29.68. The game itself makes no
more than 30.
