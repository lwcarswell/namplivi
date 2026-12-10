#!/usr/bin/env bash
# macOS: builds the engine, libNampliviEngine.dylib, the plugin as VST3 and Audio Unit, and their
# C++ tests from the root CMakeLists.txt into build/cmake/<configuration>/, with Ninja and Apple's
# clang (Xcode or its Command Line Tools). scripts\build_engine.cmd is its Windows counterpart.
# Usage: build_engine.sh [Release | ReleaseAsserts], Release by default.
# NAMPLIVI_ENGINE_TARGETS, when set, names the only CMake targets built, separated by spaces.
# NAMPLIVI_ARCHITECTURES, when set, names the architectures, as "arm64;x86_64" for a universal build;
# by default the machine's own.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
config="${1:-Release}"
case "$config" in
  Release) type=Release; flags=(-DNAMPLIVI_ASAN=OFF -DNAMPLIVI_ASSERTS=OFF) ;;
  ReleaseAsserts) type=Release; flags=(-DNAMPLIVI_ASAN=OFF -DNAMPLIVI_ASSERTS=ON) ;;
  *) echo "build_engine.sh: unknown configuration $config (Release or ReleaseAsserts)" >&2; exit 1 ;;
esac
command -v ninja >/dev/null || { echo "Ninja not found: brew install ninja" >&2; exit 1; }
command -v cmake >/dev/null || { echo "CMake not found: brew install cmake" >&2; exit 1; }
arch_flags=()
if [ -n "${NAMPLIVI_ARCHITECTURES:-}" ]; then arch_flags=("-DCMAKE_OSX_ARCHITECTURES=$NAMPLIVI_ARCHITECTURES"); fi
cmake -G Ninja -S . -B "build/cmake/$config" -DCMAKE_BUILD_TYPE="$type" -DCMAKE_OSX_DEPLOYMENT_TARGET=11.0 \
  "${flags[@]}" ${arch_flags[@]+"${arch_flags[@]}"}
targets=()
if [ -n "${NAMPLIVI_ENGINE_TARGETS:-}" ]; then
  for t in $NAMPLIVI_ENGINE_TARGETS; do targets+=(--target "$t"); done
fi
cmake --build "build/cmake/$config" --parallel ${targets[@]+"${targets[@]}"}
