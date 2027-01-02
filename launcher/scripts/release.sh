#!/bin/zsh
# release.sh <folder under local/ with the app of bundle.sh> <output folder under local/>: the app as it is given
# on, and a zip of it. The app of bundle.sh is left as it is; this works on a copy.
#
# Taken out of the copy: Apple's shader converter (not ours to give on: the app says where to get it), the picture
# behind the screens (the app then shows the loading picture of the user's own game), and what of Wine only a
# developer needs (headers, import libraries, its compilers).
# Wine and cargo write the folder they were built in into what they build, and with it the name of whoever built
# it. That name is written over with letters of the same length, in every file, and the programs of macOS among them
# are signed again ad hoc. wine.app keeps the signature it came with, or macOS ends Wine at its start; it is not
# built here and has no such name in it. The script ends with an error while the name is still found.
set -e
source ${0:A:h}/places.sh
usage="usage: release.sh <folder with the app> <output folder under local/>"
from=${${1:?$usage}:a}; out=${${2:?$usage}:a}
[[ $out == $repository/local/* && $out != $from ]] || { echo "the output folder must lie under $repository/local, and not be the app's"; exit 1 }
name=$(sed -n 's/^pub const NAME: &str = "\(.*\)";$/\1/p' $repository/launcher/src/app.rs)
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' $repository/launcher/Cargo.toml)
[[ -d $from/$name.app ]] || { echo "no $name.app in $from"; exit 1 }
app=$out/$name.app; resources=$app/Contents/Resources; wine=$resources/wine-arm64
loader=$wine/lib/wine/aarch64-unix/wine.app

mkdir -p $out
[[ -d $app ]] && rm -rf $app
ditto $from/$name.app $app
rm -f $resources/libmetalirconverter.dylib $resources/backdrop.jpg
rm -rf $wine/include
rm -f $wine/bin/{widl,winebuild,winecpp,winedump,wineg++,winegcc,winemaker,wmc,wrc,function_grep.pl}
find $wine/lib -name '*.a' -delete

# The builder's name, and as many letters in its place.
builder=${HOME:t}; other=${(l:${#builder}::x:)${:-builder}}
[[ ${#other} == ${#builder} ]] || { echo "no stand-in of the length of the builder's name"; exit 1 }
in_two_bytes='BEGIN { ($wide, $other) = map { join("\0", split(//, $_)) } @ENV{"BUILDER", "OTHER"} }'
find $app -type f -not -path "$loader/*" -print0 | BUILDER=$builder xargs -0 perl -0777 -ne \
    "$in_two_bytes"' print "$ARGV\n" if /\Q$ENV{BUILDER}\E/ || /\Q$wide\E/' 2> /dev/null | while read -r file; do
    # As it is, and in the two-byte letters of Windows.
    BUILDER=$builder OTHER=$other perl -0777 -pi -e "$in_two_bytes"' s/\Q$ENV{BUILDER}\E/$ENV{OTHER}/g; s/\Q$wide\E/$other/g' $file
    [[ $(file -b $file) == Mach-O* ]] && codesign -s - --force $file 2> /dev/null
done
# Ad hoc, and without --deep, as in bundle.sh.
codesign -s ${APP_SIGNING_IDENTITY:--} --force $app
codesign --verify $loader || { echo "wine.app has lost its signature"; exit 1 }
codesign --verify $app

# Nothing of whoever built it may be left: the name as it is and in the two-byte letters of Windows, the Mac's name.
mac=$(scutil --get LocalHostName 2> /dev/null)
left=$(find $app -type f -print0 | xargs -0 grep -l -a -i -e "$builder" ${mac:+-e "$mac"} 2> /dev/null | head -5)
left+=$(find $app -type f -print0 | BUILDER=$builder xargs -0 perl -0777 -ne \
    'BEGIN { $wide = join("\0", split(//, $ENV{BUILDER})) } print "$ARGV\n" if /\Q$wide\E/i' 2> /dev/null | head -5)
[[ -z $left ]] || { echo "the builder's name is still in:"; echo $left; exit 1 }
[[ -z $(find $app \( -iname '*.rpf' -o -iname '*.save' -o -iname 'game_scarlett*' \) | head -1) ]] || { echo "a file of the game is in the app"; exit 1 }

cat > $out/READ-ME-FIRST.txt <<END
$name $version

1. Move $name.app to Applications.
2. The app is not signed with a developer's name, so macOS will not open a downloaded copy. Once, in Terminal:
       xattr -dr com.apple.quarantine /Applications/$name.app
3. Install Apple's Metal Shader Converter: https://developer.apple.com/metal/shader-converter
4. Open the app and show it the folder with your own copy of the game.

No file of the game is in this download. Source, and what is in the app: https://github.com/QilinFalcon/osx-box
Wine (LGPL-2.1-or-later, https://www.winehq.org) and FEX (MIT) are in it as WinMac's setup builds them
(https://github.com/sahib453/WinMac); the shaders in Resources/fgng-ps5 are GPL-3.0, their licence is beside them.
END
zip=$out/$name-$version-macos-arm64.zip
rm -f $zip
(cd $out && zip -q -r -y -9 $zip:t $name.app READ-ME-FIRST.txt)
echo "$zip: $(du -h $zip | cut -f1), $(shasum -a 256 $zip | cut -c1-64)"
