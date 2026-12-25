#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
qt=${QT_ROOT:?set QT_ROOT to the macos folder of the official Qt}
out=${OUT:-$root/desktop/target/macos}
profile=${PROFILE:-release}
archs=${ARCHS:-arm64 x86_64}
identity=${IDENTITY:--}
identifier=dev.panzer.tessera.Desktop
[ "$profile" = release ] || identifier=dev.panzer.tessera.Development
cargo=${CARGO:-cargo}
app=$out/Tessera.app
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/desktop/Cargo.toml" | head -1)

export QMAKE=$qt/bin/qmake MACOSX_DEPLOYMENT_TARGET=13.0
flags=()
if [ "$profile" = release ]; then
	flags=(--release)
	export CARGO_PROFILE_RELEASE_DEBUG=line-tables-only CARGO_PROFILE_RELEASE_STRIP=none
fi

declare -a tools=(tesserad tessera tessera-browser-host)
for arch in $archs; do
	target=${arch/arm64/aarch64}-apple-darwin
	(cd "$root" && $cargo build ${flags[@]+"${flags[@]}"} --target "$target" --bin tesserad --bin tessera --bin tessera-browser-host)
	(cd "$root/desktop" && $cargo build ${flags[@]+"${flags[@]}"} --target "$target" --bin tessera-desktop)
done

mkdir -p "$out/symbols"
if [ -e "$app" ]; then
	mkdir -p "$out/old"
	mv "$app" "$out/old/Tessera-$(date +%s).app"
fi
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
join() {
	local parts=()
	for arch in $archs; do parts+=("$1/target/${arch/arm64/aarch64}-apple-darwin/$profile/$2"); done
	lipo -create "${parts[@]}" -output "$app/Contents/MacOS/$2"
	if [ "$profile" = release ]; then
		dsymutil "$app/Contents/MacOS/$2" -o "$out/symbols/$2.dSYM"
		strip "$app/Contents/MacOS/$2"
	fi
}
join "$root/desktop" tessera-desktop
for tool in "${tools[@]}"; do join "$root" "$tool"; done
sed "s/@VERSION@/$version/g; s/@IDENTIFIER@/$identifier/" "$root/desktop/macos/Info.plist" > "$app/Contents/Info.plist"
python3 "$root/extension/tests/signed.py" --release
cp "$root/desktop/macos/Tessera.icns" "$root/extension/signed/tessera-firefox.xpi" "$app/Contents/Resources/"
cp "$root/desktop/LICENSE" "$app/Contents/Resources/LICENSE"
for language in en de es fr it ja pl pt-BR ru; do
	mkdir -p "$app/Contents/Resources/$language.lproj"
	cp "$root/desktop/macos/strings/$language.strings" "$app/Contents/Resources/$language.lproj/InfoPlist.strings"
done

"$qt/bin/macdeployqt" "$app" -qmldir="$root/desktop/qml" -always-overwrite -verbose=1
for unused in sqldrivers; do
	[ -d "$app/Contents/PlugIns/$unused" ] && mv "$app/Contents/PlugIns/$unused" "$out/old-$unused-$(date +%s)"
done

sign() { codesign --force --timestamp=none --options runtime --sign "$identity" "$@"; }
find "$app/Contents" -type f \( -name '*.dylib' -o -name '*.so' \) -print0 | while IFS= read -r -d '' file; do sign "$file"; done
for framework in "$app"/Contents/Frameworks/*.framework; do sign "$framework"; done
for tool in "${tools[@]}"; do sign --identifier "dev.panzer.tessera.$tool" "$app/Contents/MacOS/$tool"; done
requirement=()
[ "$profile" = release ] || requirement=(-r="designated => identifier \"$identifier\"")
sign --entitlements "$root/desktop/macos/entitlements.plist" ${requirement[@]+"${requirement[@]}"} "$app"
codesign --verify --deep --strict "$app"
echo "$app"
