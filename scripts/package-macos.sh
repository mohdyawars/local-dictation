#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
[[ "$(uname -s)" == Darwin ]] || { echo 'macOS required' >&2; exit 1; }
version="$(sed -nE 's/^version = "([0-9]+\.[0-9]+\.[0-9]+)".*/\1/p' Cargo.toml | head -1)"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
# A macOS host can package either architecture; use the native target by default.
case "${MACOS_TARGET:-}" in
  aarch64-apple-darwin) arch=arm64 ;;
  x86_64-apple-darwin) arch=x86_64 ;;
  "") arch="$(uname -m)" ;;
  *) echo "Unsupported MACOS_TARGET: $MACOS_TARGET" >&2; exit 1 ;;
esac
[[ "$arch" == arm64 || "$arch" == x86_64 ]]
target_args=()
binary="target/release/local-dictation"
if [[ -n "${MACOS_TARGET:-}" ]]; then
  target_args=(--target "$MACOS_TARGET")
  binary="target/$MACOS_TARGET/release/local-dictation"
fi
if [[ "${SKIP_BUILD:-0}" != 1 ]]; then
  if [[ -n "${MACOS_TARGET:-}" ]]; then
    cargo build --release --locked "${target_args[@]}"
  else
    cargo build --release --locked
  fi
fi
# Fail rather than accidentally publish the native executable as the other architecture.
# Xcode lipo requires the input file before -verify_arch and its architecture list.
lipo "$binary" -verify_arch "$arch"
app="dist/Local Dictation.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/local-dictation"
cp assets/Info.plist "$app/Contents/"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $version" "$app/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion $version" "$app/Contents/Info.plist"
cp LICENSE "$app/Contents/Resources/LICENSE"
cp vendor/tinyasr/LICENSE "$app/Contents/Resources/TinyASR-LICENSE"
cp vendor/tinyasr/UPSTREAM.md "$app/Contents/Resources/TinyASR-UPSTREAM.md"
if [[ -n "${SIGN_IDENTITY:-}" ]]; then
  codesign --force --options runtime --timestamp --entitlements assets/entitlements.plist --sign "$SIGN_IDENTITY" "$app"
else
  codesign --force --sign - --entitlements assets/entitlements.plist "$app"
fi
codesign --verify --strict --verbose=2 "$app"
plutil -lint "$app/Contents/Info.plist"
artifact="dist/Local-Dictation-$version-macos-$arch.dmg"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
ditto "$app" "$stage/Local Dictation.app"
ln -s /Applications "$stage/Applications"
if [[ "${ZIP_ONLY:-0}" == 1 ]]; then
  artifact="dist/Local-Dictation-$version-macos-$arch.zip"
  ditto -c -k --sequesterRsrc --keepParent "$app" "$artifact"
else
  hdiutil create -ov -volname "Local Dictation" -srcfolder "$stage" -format UDZO "$artifact"
  if [[ -n "${SIGN_IDENTITY:-}" ]]; then
    codesign --force --timestamp --sign "$SIGN_IDENTITY" "$artifact"
    : "${APPLE_ID:?Notarization requires APPLE_ID}"
    : "${APPLE_APP_PASSWORD:?Notarization requires APPLE_APP_PASSWORD}"
    : "${APPLE_TEAM_ID:?Notarization requires APPLE_TEAM_ID}"
    xcrun notarytool submit "$artifact" --apple-id "$APPLE_ID" --password "$APPLE_APP_PASSWORD" --team-id "$APPLE_TEAM_ID" --wait
    xcrun stapler staple "$artifact"
    xcrun stapler validate "$artifact"
  fi
fi
(cd dist && shasum -a 256 "$(basename "$artifact")" > "$(basename "$artifact").sha256")
printf 'Packaged %s\n' "$artifact"
