#!/bin/zsh
# bundle.sh <build folder name under local/play> <output folder under local/>: assembles "<Name>.app", the
# launcher as an app (launcher/src/app.rs), from a build of build.sh and local/toolchain:
#   Contents/MacOS/<Name>            host-launcher
#   Contents/Resources/host          the build folder
#   Contents/Resources/wine-arm64    Wine, copied with ditto, which keeps the signature of its wine.app
#   Contents/Resources/light-packs   the converter of the game's data, with bcpack-tables.bin beside it
#   Contents/Resources/fgng-ps5      the shaders of the frames between (GPL-3.0, with their licence)
#   Contents/MacOS/screen            the program of the app's screens (launcher/screen)
# No file of the game is in it, and the output is never in git. SHIP_SHADER_CONVERTER=1 puts Apple's shader
# converter in as well; whether that may be given on is not decided, so without it the app looks for an
# installed one. CARGO_TARGET_DIR names where cargo builds, as for build.sh: not over a launcher that runs.
set -e
source ${0:A:h}/places.sh
usage="usage: bundle.sh <build folder name under local/play> <output folder under local/>"
build=$play/${1:?$usage}
out=${${2:?$usage}:a}
[[ $out == $repository/local/* ]] || { echo "the output folder must lie under $repository/local, which is never in git"; exit 1 }
[[ -x $build/host-converter && -d $build/system32 ]] || { echo "no build in $build"; exit 1 }
# The app's name is said once, in the launcher.
name=$(sed -n 's/^pub const NAME: &str = "\(.*\)";$/\1/p' $repository/launcher/src/app.rs)
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' $repository/launcher/Cargo.toml)
[[ -n $name && -n $version ]] || { echo "launcher/src/app.rs names no app"; exit 1 }
app=$out/$name.app
resources=$app/Contents/Resources

cd $repository
target=${CARGO_TARGET_DIR:-$repository/target}
cargo build --release -p host-launcher -p asset-converter --features asset-converter/converter

# Only what this script made before is taken away.
[[ -d $app ]] && rm -rf $app
mkdir -p $app/Contents/MacOS $resources/fgng-ps5
install -m 755 $target/release/host-launcher $app/Contents/MacOS/$name
install -m 755 $target/release/light-packs $resources/light-packs
ditto $build $resources/host
ditto ${WINE:h:h} $resources/wine-arm64
cp $BCPACK_TABLES $resources/bcpack-tables.bin
# The app's screens, a program of its own beside the launcher, and the picture behind them where this Mac has
# one (local/app-art/backdrop.jpg): without it the screen shows the loading picture of the user's own game.
xcrun swiftc -O -target arm64-apple-macos14.0 -o $app/Contents/MacOS/screen $repository/launcher/screen/*.swift
[[ -f $repository/local/app-art/backdrop.jpg ]] && cp $repository/local/app-art/backdrop.jpg $resources/backdrop.jpg
# The shaders as they are played with, where this Mac has them; else the repository's.
fgng=$toolchain/fgng-ps5
[[ -n $(print -l $fgng/*.metal(N)) ]] || fgng=$repository/graphics-layer/metal/fgng-ps5/metal
cp $fgng/*.metal $repository/graphics-layer/metal/fgng-ps5/LICENSE $resources/fgng-ps5/
[[ $SHIP_SHADER_CONVERTER == 1 ]] && cp $SHADER_CONVERTER $resources/libmetalirconverter.dylib

icon=$repository/launcher/screen/icon.icns
[[ -f $icon ]] && cp $icon $resources/$name.icns
# The least macOS is lower than what the game needs: the app itself says so, in plain words.
cat > $app/Contents/Info.plist <<END
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>$name</string>
    <key>CFBundleDisplayName</key><string>$name</string>
    <key>CFBundleExecutable</key><string>$name</string>
    <key>CFBundleIdentifier</key><string>local.$name</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    $([[ -f $icon ]] && print "<key>CFBundleIconFile</key><string>$name</string>")
    <key>LSApplicationCategoryType</key><string>public.app-category.games</string>
    <key>LSArchitecturePriority</key><array><string>arm64</string></array>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
END
plutil -lint $app/Contents/Info.plist > /dev/null

# Ad hoc, and without --deep: wine.app keeps the signature it came with, or macOS ends Wine at its start.
codesign -s ${APP_SIGNING_IDENTITY:--} --force $app
codesign --verify ${resources}/wine-arm64/lib/wine/aarch64-unix/wine.app || { echo "wine.app has lost its signature"; exit 1 }
codesign --verify $app
echo "$app: $(du -sh $app | cut -f1)"
