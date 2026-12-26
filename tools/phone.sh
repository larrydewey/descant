#!/bin/bash
# Builds the Rust library for Android, for 64-bit phones and for the emulator.
# Needs ANDROID_HOME with an NDK in it, and: rustup target add aarch64-linux-android x86_64-linux-android
set -eu
cd "$(dirname "$0")/.."
ndk=${ANDROID_NDK_HOME:-$(find "$ANDROID_HOME/ndk" -mindepth 1 -maxdepth 1 | sort -V | tail -1)}
bin=$(echo "$ndk"/toolchains/llvm/prebuilt/*/bin)
export ANDROID_NDK_HOME=$ndk
# New phones use memory pages of 16 KB.
export RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
if command -v rustup >/dev/null; then
    RUSTC=$(rustup which --toolchain stable rustc)
    cargo=$(rustup which --toolchain stable cargo)
    export RUSTC
fi
for chip in aarch64 x86_64; do
    name=${chip}_linux_android
    export "CC_$name=$bin/$chip-linux-android29-clang" "AR_$name=$bin/llvm-ar"
    export "CARGO_TARGET_${name^^}_LINKER=$bin/$chip-linux-android29-clang"
    "${cargo:-cargo}" build --release --locked -p descant-bridge --target "$chip-linux-android"
done
