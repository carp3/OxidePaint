#!/bin/bash
# Packs target/OxidePaint.app into dist/OxidePaint-VERSION-macos.dmg. Needs uv or dmgbuild.
set -euo pipefail
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
mkdir -p dist
out=dist/OxidePaint-$version-macos.dmg
rm -f "$out"
tool=(dmgbuild)
command -v dmgbuild > /dev/null || tool=(uvx --from dmgbuild==1.6.5 dmgbuild)
"${tool[@]}" -s packaging/macos/dmg.py -D app=target/OxidePaint.app OxidePaint "$out"
echo "$out"
