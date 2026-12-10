#!/usr/bin/env bash
# Fetches Eigen, JUCE, NAM Core and AudioDSPTools into third_party/ (not versioned).
# Idempotent: what is already in place is not downloaded again.
# Each archive is fetched by a commit and refused, before anything of it is extracted, unless its
# SHA-256 is the one written here: a commit names the sources, not the bytes of the archive a
# server makes of them.
# Archives are extracted with -m: files dated from the archive could be older than objects already
# built from the copy they replace, and the engine build would then not recompile them.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TP="$ROOT/third_party"
mkdir -p "$TP"

# fetch <url> <sha256> <folder>: downloads the archive into <folder>, a new temporary folder,
# checks its SHA-256 and extracts it there. On another SHA-256 the folder is deleted and the script
# stops, third_party/ untouched.
fetch() {
  local url=$1 expected=$2 into=$3 actual
  curl -fsSL -o "$into/archive.tar.gz" "$url"
  # macOS has no sha256sum; its shasum gives the same line.
  if command -v sha256sum >/dev/null; then
    actual=$(sha256sum "$into/archive.tar.gz" | cut -d' ' -f1)
  else
    actual=$(shasum -a 256 "$into/archive.tar.gz" | cut -d' ' -f1)
  fi
  if [ "$actual" != "$expected" ]; then
    echo "fetch_deps: $url has the SHA-256 $actual, not $expected: refused" >&2
    rm -rf "$into"
    exit 1
  fi
  tar -xzmf "$into/archive.tar.gz" -C "$into"
  rm -f "$into/archive.tar.gz"
}

# --- Eigen (MPL 2.0) ---
# Fetched by the commit of the official tag 5.0.1, not by the tag, which could be moved.
EIGEN_VER=5.0.1
EIGEN_COMMIT=bc3b39870ecb690a623a3f49149a358b95c5781d
EIGEN_SHA256=5f6557d1aca6e959a4b955c55f2935261fd30de59c0c79e35bc6d5cbe1de22d1
if [ ! -f "$TP/eigen/.version-$EIGEN_VER" ]; then
  echo "==> Eigen $EIGEN_VER"
  tmp=$(mktemp -d)
  fetch "https://gitlab.com/libeigen/eigen/-/archive/$EIGEN_COMMIT/eigen-$EIGEN_COMMIT.tar.gz" \
    "$EIGEN_SHA256" "$tmp"
  rm -rf "$TP/eigen"
  mv "$tmp/eigen-$EIGEN_COMMIT" "$TP/eigen"
  touch "$TP/eigen/.version-$EIGEN_VER"
  rm -rf "$tmp"
else
  echo "==> Eigen already present"
fi

# --- JUCE (AGPLv3 or commercial licence) ---
# Fetched by the commit of the official tag 9.0.7, not by the tag, which could be moved.
# A copy of another version already in place is replaced.
JUCE_VER=9.0.7
JUCE_COMMIT=ae9ad0d7bc5f7a96d11c69b23c1560132aadb99a
JUCE_SHA256=3c9aff1431b167a504db8d1723a535eb6a8179058505eaa619f6043a715a3235
if ! grep -q "project(JUCE VERSION $JUCE_VER" "$TP/JUCE/CMakeLists.txt" 2>/dev/null; then
  echo "==> JUCE $JUCE_VER"
  tmp=$(mktemp -d)
  fetch "https://github.com/juce-framework/JUCE/archive/$JUCE_COMMIT.tar.gz" "$JUCE_SHA256" "$tmp"
  rm -rf "$TP/JUCE"; mv "$tmp/JUCE-$JUCE_COMMIT" "$TP/JUCE"; rm -rf "$tmp"
else
  echo "==> JUCE already present"
fi
# The HarfBuzz JUCE bundles initialises a constexpr float with the UCRT's NAN macro, which
# clang-cl refuses as a constant expression (it computes INFINITY * 0). This replaces it with
# std::numeric_limits<float>::quiet_NaN(), the constant of HarfBuzz's own fix, which is in no
# HarfBuzz release yet, so the copy compiles. The file is rewritten only while it holds the line:
# rewriting it on every run would make the engine build recompile it.
HB_COMMON="$TP/JUCE/modules/juce_graphics/fonts/harfbuzz/hb-ot-layout-common.hh"
# It is rewritten on every machine, so that the copy of JUCE is the same everywhere. `-i.orig`, its
# copy then removed: macOS's sed refuses `-i` without a suffix.
if grep -q 'static constexpr float INVALID = NAN;' "$HB_COMMON"; then
  sed -i.orig 's/static constexpr float INVALID = NAN;/static constexpr float INVALID = std::numeric_limits<float>::quiet_NaN ();/' "$HB_COMMON"
  rm -f "$HB_COMMON.orig"
fi

# --- NAM Core (MIT), example models included ---
# Fetched by the commit of the official tag v0.6.1, not by the tag, which could be moved.
# Its submodules are not fetched: the engine uses the Eigen above and the json.hpp NAM Core ships.
NAM_VER=0.6.1
NAM_COMMIT=91d7a1391d01f7081c055560393658828ba825ce
NAM_SHA256=ac8dbaa7613cc450e2a9537070ffe0aefb6834da4275758099cb7b80e8636e49
NAM_DIR="$TP/NeuralAmpModelerCore-$NAM_VER"
if [ ! -f "$NAM_DIR/.version-v$NAM_VER" ]; then
  echo "==> NAM Core $NAM_VER"
  tmp=$(mktemp -d)
  fetch "https://github.com/sdatkinson/NeuralAmpModelerCore/archive/$NAM_COMMIT.tar.gz" "$NAM_SHA256" "$tmp"
  rm -rf "$NAM_DIR"
  mv "$tmp/NeuralAmpModelerCore-$NAM_COMMIT" "$NAM_DIR"
  touch "$NAM_DIR/.version-v$NAM_VER"
  rm -rf "$tmp"
else
  echo "==> NAM Core already present"
fi

# --- AudioDSPTools (MIT; its resampler headers carry the iPlug2 zlib-style licence) ---
# Fetched by commit: the repository has no release tag. Only its header-only Lanczos resampling
# container is compiled, unmodified.
ADT_COMMIT=95cd88d5fbb31e5470298659b10e6948c46ff001
ADT_SHA256=632213a9c07f4e66fec2c2cc669661dce2e473e084da57a08c06dfbb44092f19
ADT_DIR="$TP/AudioDSPTools"
if [ ! -f "$ADT_DIR/.commit-$ADT_COMMIT" ]; then
  echo "==> AudioDSPTools $ADT_COMMIT"
  tmp=$(mktemp -d)
  fetch "https://github.com/sdatkinson/AudioDSPTools/archive/$ADT_COMMIT.tar.gz" "$ADT_SHA256" "$tmp"
  rm -rf "$ADT_DIR"
  mv "$tmp/AudioDSPTools-$ADT_COMMIT" "$ADT_DIR"
  touch "$ADT_DIR/.commit-$ADT_COMMIT"
  rm -rf "$tmp"
else
  echo "==> AudioDSPTools already present"
fi

# Archives extracted on Windows can leave ADS streams materialised as files.
find "$TP" -name '*:Zone.Identifier' -delete 2>/dev/null || true
echo "==> OK"
