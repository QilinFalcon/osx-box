#!/bin/zsh
# build.sh <host|host-next>: builds what the game starts with into local/play/<name>.
# Two names, so that a build never writes over the one that is being played.
source ${0:A:h}/places.sh
name=${1:?usage: build.sh <host|host-next>}
export LLVM_MINGW WINDOWS_SDK
mkdir -p $play; log=$play/$name.build.txt
timeout 600 $repository/xbox-host/build.sh $play/$name > $log 2>&1; result=$?
grep -E '^(warning|error)' -A9 $log | grep -v generated | head -60
echo "build $name: exit $result"; exit $result
