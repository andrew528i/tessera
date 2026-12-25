#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
out=${OUT:-$root/desktop/target/macos}
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/desktop/Cargo.toml" | head -1)
image=$out/Tessera-$version.dmg

folder=$(mktemp -d)
ditto "$out/Tessera.app" "$folder/Tessera.app"
ln -s /Applications "$folder/Applications"
hdiutil create -quiet -volname Tessera -srcfolder "$folder" -fs APFS -format ULMO -ov "$image"
hdiutil verify -quiet "$image"
echo "$image"
