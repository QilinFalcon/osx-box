#!/bin/zsh
# check.sh: whether all that README.md's "Set up a new Mac" asks for is there. Changes nothing; exits with 1
# where something is missing.
source ${0:A:h}/places.sh
missing=0
look() { # what it is, whether it is there, what to do where it is not
    if eval $2 > /dev/null 2>&1; then echo "ok       $1"; else echo "MISSING  $1: $3"; missing=1; fi
}
look "Apple silicon" '[[ $(uname -m) == arm64 ]]' "nothing else runs this"
look "macOS 27 or newer" '(( ${$(sw_vers -productVersion)%%.*} >= 27 ))' "update macOS"
look "Xcode's compiler and macOS SDK 27" '(( ${$(xcrun --sdk macosx --show-sdk-version)%%.*} >= 27 ))' "install Xcode 27"
look "Homebrew's lld" '[[ -x ${LLD_LINK:-/opt/homebrew/opt/lld/bin/lld-link} ]]' "brew install lld"
look "Rust for arm64ec Windows" 'cd $repository && rustup target list --installed | grep -qx arm64ec-pc-windows-msvc' \
    "brew install rustup; rustup target add arm64ec-pc-windows-msvc, in the repository"
look "Wine" '$WINE --version' "step 2; $WINE"
look "Wine's loader is signed" 'codesign --verify ${WINE:h:h}/lib/wine/aarch64-unix/wine.app' "step 2; macOS ends an unsigned one"
look "the arm64ec compiler" '[[ -x $LLVM_MINGW/bin/arm64ec-w64-mingw32-clang ]]' "step 2; $LLVM_MINGW"
look "the arm64ec libraries" '[[ -f $WINDOWS_SDK/crt/lib/arm64ec/msvcrt.lib && -f $WINDOWS_SDK/sdk/lib/um/arm64/kernel32.lib ]]' \
    "step 2; $WINDOWS_SDK"
look "Apple's shader converter for arm64" 'lipo -archs $SHADER_CONVERTER | grep -qw arm64' "step 2; $SHADER_CONVERTER"
look "BCPack's tables" '[[ -s $BCPACK_TABLES ]]' "step 2; $BCPACK_TABLES"
look "the game" '[[ -s $GAME ]]' "step 3; $GAME"
look "the game is the build this was made for" \
    '[[ $(shasum -a 256 $GAME) == e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993* ]]' "version 1.0.2.1; others are not tried"
look "the light packs" '[[ -n $(ls $LIGHT_PACKS) ]]' "step 4; $LIGHT_PACKS"
exit $missing
