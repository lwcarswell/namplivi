#!/usr/bin/env bash
# macOS: signs the release products scripts/build_release_macos.sh assembled, and packs them for
# distribution: Namplivi.dmg, the application's disk image, which ship-shape updates from, and
# Namplivi-Plugins.pkg, the installer package that puts the VST3 and the Audio Unit in the user's
# plug-in folders. It runs no other code of the repository and builds nothing: the release
# workflow's signing job runs it with the Apple secrets, after the build that had none.
# Usage: sign_macos.sh <release folder> <output folder>
#
# Without the variables below, everything is signed locally (ad hoc) and nothing is notarised:
# the products open on the Mac that made them, and Gatekeeper refuses them elsewhere.
#   NAMPLIVI_DEVELOPER_ID_APPLICATION  the "Developer ID Application" identity the application, its
#                                      engine and the plugins are signed with
#   NAMPLIVI_DEVELOPER_ID_INSTALLER    the "Developer ID Installer" identity the package is signed with
#   NAMPLIVI_KEYCHAIN                  the keychain that holds both, when it is not the default one
#   NAMPLIVI_NOTARY_KEY, NAMPLIVI_NOTARY_KEY_ID, NAMPLIVI_NOTARY_ISSUER
#                                      the App Store Connect API key (.p8 file), its ID and its issuer:
#                                      with them, the application, the disk image and the package
#                                      are notarised, stapled and assessed by Gatekeeper (spctl)
# Both identities go together, and notarisation needs them: a half-signed release is refused.
set -euo pipefail
if [ $# -ne 2 ]; then
  echo "Usage: sign_macos.sh <release folder> <output folder>" >&2
  exit 2
fi
here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
release="$(cd "$1" && pwd)"
mkdir -p "$2"
out="$(cd "$2" && pwd)"
macos="$here/installer/macos"
application="${NAMPLIVI_DEVELOPER_ID_APPLICATION:-}"
installer="${NAMPLIVI_DEVELOPER_ID_INSTALLER:-}"
notarise=no
if [ -n "${NAMPLIVI_NOTARY_KEY:-}${NAMPLIVI_NOTARY_KEY_ID:-}${NAMPLIVI_NOTARY_ISSUER:-}" ]; then
  if [ -z "${NAMPLIVI_NOTARY_KEY:-}" ] || [ -z "${NAMPLIVI_NOTARY_KEY_ID:-}" ] || [ -z "${NAMPLIVI_NOTARY_ISSUER:-}" ]; then
    echo "sign_macos.sh: the notarisation needs NAMPLIVI_NOTARY_KEY, NAMPLIVI_NOTARY_KEY_ID and NAMPLIVI_NOTARY_ISSUER together." >&2
    exit 1
  fi
  notarise=yes
fi
if { [ -n "$application" ] && [ -z "$installer" ]; } || { [ -z "$application" ] && [ -n "$installer" ]; }; then
  echo "sign_macos.sh: NAMPLIVI_DEVELOPER_ID_APPLICATION and NAMPLIVI_DEVELOPER_ID_INSTALLER go together." >&2
  exit 1
fi
if [ "$notarise" = yes ] && [ -z "$application" ]; then
  echo "sign_macos.sh: Apple notarises only what a Developer ID signs: the identities are missing." >&2
  exit 1
fi
for product in Namplivi.app Namplivi.vst3 Namplivi.component; do
  [ -d "$release/$product" ] || { echo "sign_macos.sh: $release/$product is missing." >&2; exit 1; }
done

keychain=()
if [ -n "${NAMPLIVI_KEYCHAIN:-}" ]; then keychain=(--keychain "$NAMPLIVI_KEYCHAIN"); fi
# The hardened runtime, which notarisation requires, also when signed locally: what is tested here
# is what Apple will check. A secure timestamp needs Apple's server and a Developer ID.
signing=(--force --options runtime)
if [ -n "$application" ]; then
  signing+=(--timestamp --sign "$application" ${keychain[@]+"${keychain[@]}"})
else
  signing+=(--timestamp=none --sign -)
fi

work="$(mktemp -d "${TMPDIR:-/tmp}/namplivi-sign.XXXXXX")"
trap 'rm -rf "$work"' EXIT
for product in Namplivi.app Namplivi.vst3 Namplivi.component; do
  ditto "$release/$product" "$work/$product"
done
app="$work/Namplivi.app"
version="$(/usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" "$app/Contents/Info.plist")"

# Inside out: the engine, then the application that loads it, with its one entitlement, the audio
# input, without which macOS gives the hardened application silence instead of the guitar.
# Signed locally, the hardened application refuses its own engine: library validation loads only a
# library of the application's team, and an ad hoc signature has none. That signature alone
# switches the validation off; a Developer ID signature keeps it.
entitlements="$macos/Namplivi.entitlements"
if [ -z "$application" ]; then
  cp "$macos/Namplivi.entitlements" "$work/local.entitlements"
  /usr/libexec/PlistBuddy -c "Add :com.apple.security.cs.disable-library-validation bool true" \
    "$work/local.entitlements"
  entitlements="$work/local.entitlements"
fi
codesign "${signing[@]}" "$app/Contents/MacOS/libNampliviEngine.dylib"
codesign "${signing[@]}" --entitlements "$entitlements" "$app"
codesign "${signing[@]}" "$work/Namplivi.vst3"
codesign "${signing[@]}" "$work/Namplivi.component"
for product in Namplivi.app Namplivi.vst3 Namplivi.component; do
  codesign --verify --deep --strict "$work/$product"
done
codesign -d --entitlements - --xml "$app" 2>/dev/null | grep -q "com.apple.security.device.audio-input" || {
  echo "sign_macos.sh: the application lacks the audio-input entitlement." >&2
  exit 1
}

# Sends a file to Apple's notary service and waits for its verdict; its log is printed on refusal.
notarise_file() {
  local file="$1" result id status
  result="$(xcrun notarytool submit "$file" --key "$NAMPLIVI_NOTARY_KEY" --key-id "$NAMPLIVI_NOTARY_KEY_ID" \
    --issuer "$NAMPLIVI_NOTARY_ISSUER" --wait --output-format json)"
  id="$(/usr/bin/plutil -extract id raw -o - - <<<"$result")"
  status="$(/usr/bin/plutil -extract status raw -o - - <<<"$result")"
  echo "Notarisation of $(basename "$file"): $status ($id)"
  if [ "$status" != Accepted ]; then
    xcrun notarytool log "$id" --key "$NAMPLIVI_NOTARY_KEY" --key-id "$NAMPLIVI_NOTARY_KEY_ID" \
      --issuer "$NAMPLIVI_NOTARY_ISSUER" >&2 || true
    exit 1
  fi
}

# The application is notarised and stapled on its own, so that a copy taken out of the disk image
# opens without asking Apple's servers.
if [ "$notarise" = yes ]; then
  ditto -c -k --keepParent "$app" "$work/Namplivi.zip"
  notarise_file "$work/Namplivi.zip"
  xcrun stapler staple "$app"
fi

# The disk image: the application, alone of its kind as ship-shape requires, beside a link to the
# Applications folder.
image="$work/image"
mkdir "$image"
ditto "$app" "$image/Namplivi.app"
ln -s /Applications "$image/Applications"
rm -f "$out/Namplivi.dmg"
hdiutil create -quiet -volname Namplivi -srcfolder "$image" -fs HFS+ -format UDZO -ov "$out/Namplivi.dmg"
if [ -n "$application" ]; then
  codesign --force --timestamp --sign "$application" ${keychain[@]+"${keychain[@]}"} "$out/Namplivi.dmg"
fi
if [ "$notarise" = yes ]; then
  notarise_file "$out/Namplivi.dmg"
  xcrun stapler staple "$out/Namplivi.dmg"
fi

# The package: one component package per plugin, installed where they are, in the user's own
# plug-in folders (the distribution allows the user's home only), never moved to another copy of
# the same bundle that Installer would otherwise look for and replace.
packages="$work/packages"
mkdir "$packages"
pack() {
  local name="$1" bundle="$2" location="$3" identifier="$4"
  shift 4
  local root="$work/root-$name"
  mkdir "$root"
  ditto "$work/$bundle" "$root/$bundle"
  pkgbuild --analyze --root "$root" "$work/$name.plist" >/dev/null
  /usr/bin/plutil -replace 0.BundleIsRelocatable -bool NO "$work/$name.plist"
  pkgbuild --quiet --root "$root" --component-plist "$work/$name.plist" --identifier "$identifier" \
    --version "$version" --install-location "$location" "$@" "$packages/$name.pkg"
}
pack vst3 Namplivi.vst3 /Library/Audio/Plug-Ins/VST3 com.namplivi.plugin.vst3
pack au Namplivi.component /Library/Audio/Plug-Ins/Components com.namplivi.plugin.au --scripts "$macos/scripts"
product=(--distribution "$macos/plugins.dist.xml" --package-path "$packages" --version "$version")
if [ -n "$installer" ]; then
  product+=(--timestamp --sign "$installer" ${keychain[@]+"${keychain[@]}"})
fi
rm -f "$out/Namplivi-Plugins.pkg"
productbuild --quiet "${product[@]}" "$out/Namplivi-Plugins.pkg"
if [ "$notarise" = yes ]; then
  notarise_file "$out/Namplivi-Plugins.pkg"
  xcrun stapler staple "$out/Namplivi-Plugins.pkg"
fi

# Gatekeeper's own verdict, which only a notarised product can pass.
if [ "$notarise" = yes ]; then
  spctl --assess --type execute -vv "$app"
  spctl --assess --type open --context context:primary-signature -vv "$out/Namplivi.dmg"
  spctl --assess --type install -vv "$out/Namplivi-Plugins.pkg"
  echo "Signed with a Developer ID, notarised and stapled: $out/Namplivi.dmg, $out/Namplivi-Plugins.pkg"
elif [ -n "$application" ]; then
  echo "Signed with a Developer ID, not notarised: $out/Namplivi.dmg, $out/Namplivi-Plugins.pkg"
else
  echo "Signed locally (ad hoc), not notarised: $out/Namplivi.dmg, $out/Namplivi-Plugins.pkg"
fi
