# Xbox Series on a Mac

Runs your own copy of the Xbox build on Apple silicon: our own replacement for the Xbox's system, and a
graphics layer that goes from the game's own graphics interface (`rage::sga`) straight to Metal 4.
For personal use. No game file, picture or decompiled code is in this repository.

## Play

One app, `osx-box.app`. Open it, show it the folder with your game, and it does the rest: it checks the Mac,
prepares the game's textures and shaders once, and starts the game. The next time it starts the game at once.

**You need**
- A Mac with Apple silicon and macOS 27. Only an M6 with 32 GB has been tried; with less memory the game may
  close itself.
- Your own copy of the game, unpacked: the folder with `game_scarlett_master.exe` and its `.rpf` files. Version
  1.0.2.1 is the one this was made for. This repository has no game file and does not say where to get one.
- About 110 GB of free disk: 80 GB for the game's textures, which are prepared once, and 30 GB that stay
  free. It may be another disk. The rest of the game is read as it is.
- Apple's free [Metal Shader Converter](https://developer.apple.com/metal/shader-converter), installed. The app
  says so if it is missing.

**What to expect the first time**, on an M6 with the game on its own disk: a few minutes for the data and the
shaders, with one bar of progress, then about three more at the game's title while it builds the shaders for this
Mac. Setup may be paused: it goes on where it stopped. Your game's own files are only read.

**Get the app.** Download the zip from [Releases](https://github.com/QilinFalcon/osx-box/releases), unpack it and
move `osx-box.app` to Applications. It is not signed with a developer's name, so macOS will not open a downloaded
copy until you say, once, in Terminal:

    xattr -dr com.apple.quarantine /Applications/osx-box.app

Or build it yourself, which needs Wine and the compilers once ([docs/setup.md](docs/setup.md), steps 1 and 2):

    zsh launcher/scripts/build.sh host
    zsh launcher/scripts/bundle.sh host local/app-out      # makes local/app-out/osx-box.app
    zsh launcher/scripts/release.sh local/app-out local/release    # the copy that is given on, and its zip

The app carries the host, Wine and the converter of the game's data, and never a file of the game. All it writes
is in `~/Library/Application Support/osx-box`: your saves, your settings, and the game's output in `run/out.txt`.

## Benchmark it

    zsh launcher/scripts/metalwatch/bench.sh

The game starts with [MetalWatch VI](https://metalwatch-vi.github.io)'s settings. Drive through the city for 6
minutes, close the game, and the report for their board is made: `bench.sh send` files it under your GitHub name
after asking you, or their form opens with the text filled in. For an agent, "benchmark this and send it to
MetalWatch" is [docs/benchmark.md](docs/benchmark.md).

## How it works

    game (Wine + FEX) -> xbox-host        files, memory, sound, input, saves
                      -> graphics-layer   sga -> Metal 4 -> screen
                                          shaders by way of shader-translator

| Folder | What is in it |
|---|---|
| `xbox-host/` | Answers what the game asks of the Xbox: users, tasks, store and screen, audio, files, graphics, input, memory, saves, shader conversion. Its `README.md` lists the settings and the keys |
| `graphics-layer/` | Takes over the game's graphics interface. `metal/` is the Metal 4 half and knows nothing of the game |
| `shader-translator/` | The console's shaders to Metal's: the shader crate of Hayt, which comes from WinMac (GPL) |
| `asset-converter/` | The game's data as LZ4 packs, and the reader for them |
| `launcher/` | Starts the game in its sandbox. `src/app` and `screen/` are the app; `scripts/` builds, starts and guards |
| `tools/` | Reads recordings: frame times, passes, shaders, the GPU's clock |
| `reverse-engineering/` | What we know of the game's code: `tables`, the scripts that make them again, probes |
| `prototypes/` | Small Metal experiments, and the first version of the layer |
| `docs/` | `setup.md` for working on this; `goal.md`, then `todo.md`; `engine`, `graphics-interface`, `graphics-layer`, `textures` |

## Work on it

[docs/setup.md](docs/setup.md) has the whole setup by hand, the start without the app, the rules that keep the
Mac alive, and how the app is tried. In short:

    zsh launcher/scripts/build.sh host-next     # into local/play/host-next
    zsh launcher/scripts/play.sh <name of the run>
    cargo test --release                        # everything that needs neither Wine nor the GPU
