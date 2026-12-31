#!/usr/bin/env bash
# Smoke-test the actual disk image without installing it or touching /Applications.
set -euo pipefail
cd "$(dirname "$0")/.."
version="$(python3 scripts/check-release-version.py)"
arch="${1:?Expected arm64 or x86_64}"
[[ "$arch" == arm64 || "$arch" == x86_64 ]]
artifact="dist/Local-Dictation-$version-macos-$arch.dmg"
hdiutil verify "$artifact"
scratch="$(mktemp -d)"
mountpoint="$scratch/mount"
mkdir "$mountpoint" "$scratch/home"
mounted=0
cleanup() {
  if [[ "$mounted" == 1 ]]; then
    hdiutil detach "$mountpoint" || hdiutil detach -force "$mountpoint"
  fi
  rm -rf "$scratch/home"
  rmdir "$mountpoint" "$scratch"
}
trap cleanup EXIT
hdiutil attach -readonly -nobrowse -mountpoint "$mountpoint" "$artifact"
mounted=1
app="$mountpoint/Local Dictation.app"
binary="$app/Contents/MacOS/local-dictation"
[[ -x "$binary" ]]
[[ "$(readlink "$mountpoint/Applications")" == /Applications ]]
lipo "$binary" -verify_arch "$arch"
codesign --verify --strict --verbose=2 "$app"
plist="$app/Contents/Info.plist"
plutil -lint "$plist"
[[ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$plist")" == "$version" ]]
[[ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleVersion' "$plist")" == "$version" ]]
if [[ "$(uname -m)" == "$arch" ]]; then
  [[ "$(HOME="$scratch/home" "$binary" --version)" == "Local Dictation $version" ]]
fi
echo "Verified $artifact"
