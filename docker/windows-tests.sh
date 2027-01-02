#!/bin/sh
# Builds the core's tests for Windows and puts them in windows-tests/, to be run there by hand.
# See spec/packaging.md. Nothing is run here.
set -eu

TARGET=x86_64-pc-windows-gnu
OUT="$PWD/windows-tests"

mkdir -p dist "$OUT"
cd src-tauri
cargo test --no-run --target "$TARGET"
# Built by now, so this only tells where it is.
EXE="$(cargo test --no-run --target "$TARGET" 2>&1 | sed -n 's/.*Executable unittests.*(\(.*\.exe\)).*/\1/p')"
x86_64-w64-mingw32-strip -g -o "$OUT/rust-via-tests.exe" "$EXE"
# Windows looks for it beside the program.
cp "${CARGO_TARGET_DIR:-target}/$TARGET/debug/WebView2Loader.dll" "$OUT/"
ls -l "$OUT"
