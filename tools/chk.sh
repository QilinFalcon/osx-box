#!/bin/zsh
# chk.sh: the Windows check and the unit tests of seams, no GPU
cd ${0:A:h}/../../seams; unset CARGO_TARGET_DIR; export PATH=/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:$PATH
cargo check --offline --release --lib --target ${1:-arm64ec-pc-windows-msvc} 2>&1 | grep -E '^(error|warning: unused)|-->' -A6 | head -40 &
cargo test --offline --release --lib 2>&1 | grep -E '^error|-->|test result|FAILED|panicked' | head -20; wait
