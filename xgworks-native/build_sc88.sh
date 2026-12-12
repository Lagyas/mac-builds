#!/bin/sh
# XGWorks NextGen with the Sound Canvas module (88emu, GPLv3) - macOS / Linux.
# Needs: a C++20 compiler, CMake, Ninja, Rust, git (Linux: also libasound2-dev).
#   sh build_sc88.sh
set -e
here=$(cd "$(dirname "$0")" && pwd)
root="$here/../_sc88"
src="$root/gearmulator"
bld="$root/build"

if [ ! -d "$src" ]; then
    mkdir -p "$root"
    git clone --depth 1 https://github.com/dsp56300/gearmulator.git "$src"
    git -C "$src" submodule update --init --depth 1 source/cpu/dsp56300
fi

off=""
for s in OSIRUS OSTIRUS VAVRA XENIA NODALRED2X JE8086; do off="$off -Dgearmulator_SYNTH_$s=OFF"; done
# one architecture on macOS (gearmulator defaults to a universal build)
arch=""
[ "$(uname)" = Darwin ] && arch="-DCMAKE_OSX_ARCHITECTURES=$(uname -m)"
cmake -S "$src" -B "$bld" -G Ninja -DCMAKE_BUILD_TYPE=Release $arch \
    -Dgearmulator_BUILD_JUCEPLUGIN=OFF -Dgearmulator_BUILD_JUCEPLUGIN_CLAP=OFF \
    -Dgearmulator_SYNTH_88EMU=ON -Dgearmulator_COMPONENT_DSPBRIDGE=OFF \
    -Dgearmulator_BUILD_INSTALLER=OFF -DBUILD_TESTING=OFF $off
cmake --build "$bld" --target 88emu_bundle

cd "$here"
EMU88_LIB_DIR="$bld" cargo build --release --features sc88
echo "Done: $here/target/release/xgworks-native"
