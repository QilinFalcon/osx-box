#!/bin/zsh
# After the running set: own-copy formats on a quiet machine, then two flights with WinMac's disk store (fill, use).
R=/Users/you/Downloads/gta6-ports/binja/run; cd $R; while pgrep -f 'fly-p 4' >/dev/null; do sleep 3; done
sleep 5; (cd ../work/untile && cargo build --release --target aarch64-apple-darwin && COPY=1 ./target/aarch64-apple-darwin/release/untile list.tsv out) > data/copy.out 2>&1
export WINMAC_DSTORAGE_STORE=1; ./fly.sh fly-q 8 > data/fly-q.out 2>&1; ./fly.sh fly-r 8 > data/fly-r.out 2>&1
