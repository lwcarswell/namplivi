#!/usr/bin/env bash
# macOS: development install of the plugin, outside the installer: copies the VST3 bundle and the
# Audio Unit that scripts/build_engine.sh built into the user's plug-in folders, and records the
# given application where the plugin looks for it first (the ApplicationPath preference of the
# com.namplivi.app domain). It builds nothing and copies no engine: Namplivi.app carries its own,
# which scripts/bundle_macos.sh put there. scripts\install_plugin_dev.cmd is its Windows counterpart.
# Usage: install_plugin_dev.sh path/to/Namplivi.app
# NAMPLIVI_VST3_DIR and NAMPLIVI_COMPONENTS_DIR, when set, replace the user's VST3 and Components
# folders.
set -euo pipefail
if [ $# -ne 1 ] || [ -z "$1" ]; then
  echo "Usage: install_plugin_dev.sh path/to/Namplivi.app"
  echo "Installs the plugin as VST3 and Audio Unit and records that application's path for the plugin."
  exit 2
fi
if [ ! -d "$1" ] || [ ! -d "$1/Contents/MacOS" ]; then
  echo "No application bundle at $1: give the path of Namplivi.app."
  exit 2
fi
app="$(cd "$1" && pwd -P)"
cd "$(dirname "${BASH_SOURCE[0]}")/.."
built="build/cmake/Release/NampliviPlugin_artefacts/Release"
vst3_bundle="$built/VST3/Namplivi.vst3"
component="$built/AU/Namplivi.component"
for bundle in "$vst3_bundle" "$component"; do
  [ -d "$bundle" ] || { echo "$bundle not found: run scripts/build_engine.sh first."; exit 1; }
done
vst3="${NAMPLIVI_VST3_DIR:-$HOME/Library/Audio/Plug-Ins/VST3}"
components="${NAMPLIVI_COMPONENTS_DIR:-$HOME/Library/Audio/Plug-Ins/Components}"
mkdir -p "$vst3" "$components"
rm -rf "$vst3/Namplivi.vst3" "$components/Namplivi.component"
cp -R "$vst3_bundle" "$vst3/Namplivi.vst3"
cp -R "$component" "$components/Namplivi.component"
defaults write com.namplivi.app ApplicationPath -string "$app"
echo "Plugin installed in $vst3/Namplivi.vst3 and $components/Namplivi.component, application path $app recorded."
