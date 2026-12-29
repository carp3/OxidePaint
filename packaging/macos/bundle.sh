#!/bin/bash
# Builds target/OxidePaint.app. Usage: packaging/macos/bundle.sh [--universal]
#
# --universal   also build for the other processor family (Intel or Apple silicon)
# SIGN_IDENTITY certificate name for signing. Without one, the app is signed ad hoc.
set -euo pipefail
cd "$(dirname "$0")/../.."

export MACOSX_DEPLOYMENT_TARGET=12.0
if [[ "${1:-}" == --universal ]]; then
  targets=(aarch64-apple-darwin x86_64-apple-darwin)
else
  targets=("$(rustc -vV | sed -n 's/^host: //p')")
fi
files=()
for target in "${targets[@]}"; do
  cargo build --release --locked --target "$target"
  files+=("target/$target/release/oxidepaint")
done

app=target/OxidePaint.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create "${files[@]}" -output "$app/Contents/MacOS/OxidePaint"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
sed -e "s|@VERSION@|$version|" packaging/macos/Info.plist > "$app/Contents/Info.plist"
cp LICENSE "$app/Contents/Resources/"

icons=target/OxidePaint.iconset
rm -rf "$icons"
mkdir -p "$icons"
for n in 16 32 128 256 512; do
  sips -z $n $n assets/logo.png --out "$icons/icon_${n}x${n}.png" > /dev/null
  sips -z $((n * 2)) $((n * 2)) assets/logo.png --out "$icons/icon_${n}x${n}@2x.png" > /dev/null
done
iconutil -c icns "$icons" -o target/OxidePaint.icns
cp target/OxidePaint.icns "$app/Contents/Resources/"

packaging/macos/sign.sh
echo "$app"
