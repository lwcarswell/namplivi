#!/usr/bin/env bash
# macOS: signs the release products scripts/build_release_macos.sh assembled, and packs them for
# distribution in Namplivi.dmg, the application's disk image, which ship-shape updates from. The
# application carries the VST3 and the Audio Unit in Contents/PlugIns and installs them itself. It
# runs no other code of the repository and builds nothing: the release workflow's signing job runs
# it with the Apple secrets, after the build that had none.
# Usage: sign_macos.sh <release folder> <output folder>
#
# Without the variables below, everything is signed locally (ad hoc) and nothing is notarised:
# the products open on the Mac that made them, and Gatekeeper refuses them elsewhere.
#   NAMPLIVI_DEVELOPER_ID_APPLICATION  the "Developer ID Application" identity the application, its
#                                      engine, its plugins and the disk image are signed with
#   NAMPLIVI_KEYCHAIN                  the keychain that holds it, when it is not the default one
#   NAMPLIVI_NOTARY_KEY, NAMPLIVI_NOTARY_KEY_ID, NAMPLIVI_NOTARY_ISSUER
#                                      the App Store Connect API key (.p8 file), its ID and its issuer:
#                                      with them, the application and the disk image are notarised,
#                                      stapled and assessed by Gatekeeper (spctl)
# Notarisation needs the identity: a release notarised but signed locally is refused.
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
notarise=no
if [ -n "${NAMPLIVI_NOTARY_KEY:-}${NAMPLIVI_NOTARY_KEY_ID:-}${NAMPLIVI_NOTARY_ISSUER:-}" ]; then
  if [ -z "${NAMPLIVI_NOTARY_KEY:-}" ] || [ -z "${NAMPLIVI_NOTARY_KEY_ID:-}" ] || [ -z "${NAMPLIVI_NOTARY_ISSUER:-}" ]; then
    echo "sign_macos.sh: the notarisation needs NAMPLIVI_NOTARY_KEY, NAMPLIVI_NOTARY_KEY_ID and NAMPLIVI_NOTARY_ISSUER together." >&2
    exit 1
  fi
  notarise=yes
fi
if [ "$notarise" = yes ] && [ -z "$application" ]; then
  echo "sign_macos.sh: Apple notarises only what a Developer ID signs: the identity is missing." >&2
  exit 1
fi
plugins=(Namplivi.app/Contents/PlugIns/Namplivi.vst3 Namplivi.app/Contents/PlugIns/Namplivi.component)
for product in Namplivi.app "${plugins[@]}"; do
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
ditto "$release/Namplivi.app" "$work/Namplivi.app"
app="$work/Namplivi.app"

# Inside out: the engine and the plugins, nested code the application's signature seals, then the
# application, with its one entitlement, the audio input, without which macOS gives the hardened
# application silence instead of the guitar. The plugins run in a host's process, whose own
# entitlements apply: they get none.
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
for plugin in "${plugins[@]}"; do
  codesign "${signing[@]}" "$work/$plugin"
done
codesign "${signing[@]}" --entitlements "$entitlements" "$app"
codesign --verify --deep --strict "$app"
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
# opens without asking Apple's servers. Its notarisation covers the plugins it carries; stapling
# them would change what the application's signature seals.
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

# Gatekeeper's own verdict, which only a notarised product can pass.
if [ "$notarise" = yes ]; then
  spctl --assess --type execute -vv "$app"
  spctl --assess --type open --context context:primary-signature -vv "$out/Namplivi.dmg"
  echo "Signed with a Developer ID, notarised and stapled: $out/Namplivi.dmg"
elif [ -n "$application" ]; then
  echo "Signed with a Developer ID, not notarised: $out/Namplivi.dmg"
else
  echo "Signed locally (ad hoc), not notarised: $out/Namplivi.dmg"
fi
