#!/usr/bin/env bash
# macOS: builds Prism, the library that talks to the screen reader (VoiceOver), into
# build/prism/<version>/, where .cargo/config.toml's PRISM_LIB_DIR finds it. scripts\build_prism.cmd
# is its Windows counterpart. The sources are prism-sys's, from Cargo's registry.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
PRISM_VERSION=0.1.7
PRISM_ROOT="$PWD/build/prism/$PRISM_VERSION"
PRISM_SRC=$(cargo metadata --format-version 1 | python3 -I -c '
import json,os,sys
for p in json.load(sys.stdin)["packages"]:
    if p["name"]=="prism-sys" and p["version"]==sys.argv[1]:
        print(os.path.join(os.path.dirname(p["manifest_path"]),"prism"))' "$PRISM_VERSION")
if [ ! -f "$PRISM_SRC/CMakeLists.txt" ]; then
  echo "prism-sys $PRISM_VERSION is not in Cargo.lock, or its sources are missing." >&2; exit 1
fi
arch_flags=()
if [ -n "${NAMPLIVI_ARCHITECTURES:-}" ]; then arch_flags=("-DCMAKE_OSX_ARCHITECTURES=$NAMPLIVI_ARCHITECTURES"); fi
cmake -S "$PRISM_SRC" -B "$PRISM_ROOT/build" -G Ninja -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_INSTALL_PREFIX="$PRISM_ROOT" -DBUILD_SHARED_LIBS=OFF -DCMAKE_OSX_DEPLOYMENT_TARGET=11.0 \
  ${arch_flags[@]+"${arch_flags[@]}"}
cmake --build "$PRISM_ROOT/build" --target install --parallel
