#!/bin/bash
# Installs the app from a disk image into a temporary folder and starts it: try.sh IMAGE [signed]
# With "signed", macOS must also accept it like a download, without a warning.
set -euo pipefail
fail() {
  echo "::error title=DMG::$1"
  exit 1
}
work=$(mktemp -d)
volume=$work/volume
hdiutil attach "$1" -nobrowse -readonly -mountpoint "$volume" > /dev/null
trap 'hdiutil detach "$volume" > /dev/null || true; rm -rf "$work"' EXIT
[[ $(readlink "$volume/Applications") == /Applications ]] || fail "no link to Applications"
cp -R "$volume/OxidePaint.app" "$work/"
app=$work/OxidePaint.app
codesign --verify --deep --strict "$app" || fail "the signature is broken"
kinds=" $(lipo -archs "$app/Contents/MacOS/OxidePaint") "
[[ $kinds == *" arm64 "* && $kinds == *" x86_64 "* ]] || fail "the app is not universal"
signed=
if [[ "${2:-}" == signed ]]; then
  xcrun stapler validate -q "$1" || fail "the approval from Apple is missing"
  spctl --assess --type open --context context:primary-signature "$1" || fail "macOS refuses the disk image"
  verdict=$(spctl --assess --type execute --verbose=2 "$app" 2>&1) || fail "macOS refuses the app: $verdict"
  [[ $verdict == *"Notarized Developer ID"* ]] || fail "the app is not notarised: $verdict"
  signed=", signed and notarised"
fi
mkdir "$work/home"
HOME=$work/home "$app/Contents/MacOS/OxidePaint" > "$work/log" 2>&1 &
process=$!
sleep 6
cat "$work/log"
kill -0 $process || fail "the app does not run: $(tail -3 "$work/log" | tr '\n' ' ')"
kill $process
echo "::notice title=DMG::$(du -h "$1" | cut -f1), starts$signed"
