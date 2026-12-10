#!/usr/bin/env bash
# macOS: builds the Prism C++ library once, into the folder .cargo/config.toml hands to prism-sys
# through PRISM_LIB_DIR: build/prism/<version>/ in this clone, or the folder scripts/build_folders.sh
# names when several clones share one. prism-sys then links that library instead of compiling Prism
# in target/. Run it once, before the first cargo build that needs it, and never two at once.
# Running it again rebuilds nothing that is up to date. scripts\build_prism.cmd is its Windows
# counterpart.
#
# It builds the sources prism-sys ships with as prism-sys's build script does for the static
# library: Release, and the oldest macOS that prism-sys builds for, whose libc++ has std::jthread.
# A prismer bump changes PRISM_VERSION here and the folder every Cargo configuration names.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
PRISM_VERSION=0.1.7
NAMPLIVI_PRISM_ROOT="$PWD/build/prism"
if [ -f scripts/build_folders.sh ]; then . scripts/build_folders.sh; fi
PRISM_ROOT="$NAMPLIVI_PRISM_ROOT/$PRISM_VERSION"
PRISM_SRC=$(cargo metadata --format-version 1 | python3 -I -c '
import json, os, sys
for p in json.load(sys.stdin)["packages"]:
    if p["name"] == "prism-sys" and p["version"] == sys.argv[1]:
        print(os.path.join(os.path.dirname(p["manifest_path"]), "prism"))' "$PRISM_VERSION")
if [ ! -f "$PRISM_SRC/CMakeLists.txt" ]; then
  echo "prism-sys $PRISM_VERSION is not in Cargo.lock, or its sources are missing." >&2
  exit 1
fi
cmake -S "$PRISM_SRC" -B "$PRISM_ROOT/build" -G Ninja -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_INSTALL_PREFIX="$PRISM_ROOT" -DBUILD_SHARED_LIBS=OFF -DCMAKE_OSX_DEPLOYMENT_TARGET=11.0
cmake --build "$PRISM_ROOT/build" --target install --parallel
