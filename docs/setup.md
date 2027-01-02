# Setup by hand

For working on this repository, and for building the app. To play, the app does steps 3 to 5 by itself
(`README.md`).

Written so that an agent can follow it. After each step `zsh launcher/scripts/check.sh` says what is still missing.
Nobody has walked through all of it on a second Mac yet: steps 2 and 4 are put together from what made this one.

**What only the owner can do. Ask, do not look for a way around:**
- Give their own copy of the game, unpacked: `game_scarlett_master.exe` with its `.rpf` files beside it. Version
  1.0.2.1 is the only one tried. This repository has no game file and does not say where to get one.
- Sign in at Apple for the Metal Shader Converter, and say yes to installers.

**1. The Mac.** Apple silicon with macOS 27 and Xcode 27. Only an M6 with 32 GB has been tried; the game takes about
22 GB that cannot be swapped out, so less memory will most likely not do. For step 2 about 20 GB of free disk; for
step 4 about 300 GB beside the game, and 30 GB that stay free.

    brew install rustup lld
    export PATH=/opt/homebrew/opt/rustup/bin:$PATH
    rustup target add arm64ec-pc-windows-msvc        # in this folder: rust-toolchain.toml names the version

**2. Wine, the compilers, the converter.** WinMac's public setup makes them all. It compiles Wine and FEX, and stops
with instructions where the owner has to sign in; then run it again. Read it before you run it: it is not ours.

    git clone https://github.com/sahib453/WinMac.git ../WinMac
    git -C ../WinMac checkout a1c33232cd706d63627d2cb363aa3112e57a2f7b
    (cd ../WinMac && tools/macos/setup-arm64.sh)

    mkdir -p local/toolchain
    ditto ../WinMac/target/wine-arm64 local/toolchain/wine-arm64
    ditto ../WinMac/target/llvm-mingw local/toolchain/llvm-mingw
    ditto ~/Library/Caches/winmac-macos-arm64/arm64ec-sdk local/toolchain/arm64ec-sdk
    cp /usr/local/lib/libmetalirconverter.dylib local/toolchain/
    cp ../WinMac/crates/winmac-formats/src/bcpack-tables.bin local/toolchain/

If the setup used a converter from another place, it printed which: copy that one. `ditto` keeps the signature of
`wine.app`; do not rename or sign that bundle again, or macOS ends Wine at its start. Our own Wine is an older build
of the same scripts.

From here the app can be built: `zsh launcher/scripts/build.sh host && zsh launcher/scripts/bundle.sh host local/app-out`.

**3. The game.** By default at `~/Downloads/GTA6 Xbox Own Dump/game_scarlett_master.exe`. Anywhere else: write
`GAME="<path>"` into `local/places.sh`, which is not in git; the other names of `launcher/scripts/places.sh` go
there too.

**4. The light packs.** The game's data as LZ4, which a Mac unpacks fast enough, and its textures in rows, as Metal
copies them. `make` only reads the game's files and may be stopped and started again, but never while the game runs.

    source launcher/scripts/places.sh
    cargo run --release -p asset-converter --bin light-packs -- make "${GAME:h}" "$LIGHT_PACKS" "$BCPACK_TABLES"

Do **not** run `light-packs free` unless the owner asks for it: it empties the packed pieces inside the game's own files,
and texture packs cannot be restored from the light ones.

**5. Build and start.**

    zsh launcher/scripts/check.sh && zsh launcher/scripts/build.sh host && zsh launcher/scripts/play.sh first host

The first start converts the game's shader programs behind a window with a bar (about 2 minutes on the M6), then
builds the pipelines at the title (about 3 more), and some 10,000 again when the story loads: slow frames there are
expected once. After a macOS update the pipelines are built again. The run's output is in
`local/recordings/host-runs/first`, the host's own reports in `local/play/run/own`, the player's settings in
`local/play/run/settings.toml` (`xbox-host/README.md` lists them and the keys).

**Rules that keep the Mac alive:**
- Start only through `play.sh` or the app. Neither starts with over 5 GB wired, and their guard closes the game
  before memory runs out, which once took the whole Mac down.
- End the game by its window or `pkill -TERM`, never `-9`: a game killed while the GPU works keeps its memory until
  the Mac restarts.
- Fans up before long drives; a hot 14-inch loses frames.
- `local/play/run/saves` are the player's saves: never delete or overwrite them.

## Where things lie outside git

`local/` is never in git: the game's program, recordings, dumps, and `play` with the builds and the saves;
`toolchain` has Wine, the compilers and Apple's converter. `launcher/scripts/places.sh` lists what has to lie
there. Build into the name that is not being played. A script of `reverse-engineering/<folder>` is run from
`local/<folder>`, where its data lies.

## The app

    zsh launcher/scripts/bundle.sh host-next local/app-out    # makes local/app-out/osx-box.app from local/play/host-next

It opens full screen with screens of its own (`launcher/screen`, a program in SwiftUI beside the launcher; keys, mouse
or a controller), each a title, a sentence and the buttons:

1. Looks at the Mac: Apple silicon, macOS 27, memory (under 32 GB is a warning), Apple's shader converter. A Mac
   with nothing to say about sees no screen of it. The converter is not in the bundle unless it is made with
   `SHIP_SHADER_CONVERTER=1`; else the app says where to get it.
2. Asks for the folder with `game_scarlett_master.exe`. Another version than 1.0.2.1 is untried, not refused.
3. Says how much disk the converted data needs (about 299 GB, 30 GB stay free), how much is free, and asks. With too
   little room it offers only another disk. The game's own files are only read; `light-packs free` is not part of it.
4. Converts the data and, beside it, the shaders, with one bar of progress. It may be paused: it goes on at the next
   start. On an M6 with the game on its own disk: about 5 minutes for the data (from 30 GB of it, not a whole run),
   2 minutes for the shaders.
5. Starts the game, unless over 5 GB are wired, and closes it before the memory runs out (the rules of `play.sh` and
   `guard.sh`, inside the launcher). It asks for no password: the two `sudo` lines of `play.sh` are left out. At
   its title the game builds the shaders for this Mac, once (about 3 minutes on the M6).

All it writes is in `~/Library/Application Support/osx-box`: `run` as above, with the game's output in `run/out.txt`,
and `places.txt` with what was chosen. The name is said once, `NAME` in `launcher/src/app.rs`.

    osx-box.app/Contents/MacOS/screen --preview --windowed    # the screens with made-up numbers: no game, nothing changed

The picture behind the screens is `local/app-art/backdrop.jpg` where the Mac that makes the bundle has one; without
it, the loading picture of the user's own game. Tried on 2 January 2027 from an empty `~/Library/Application Support`
to the game's world, with data that was converted before and buttons that chose themselves
(`OSX_BOX_SCREEN_WORDS`, `launcher/screen/Main.swift`): a whole conversion through the app has not been run.
