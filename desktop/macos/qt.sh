#!/usr/bin/env bash
set -euo pipefail

target=${1:?pass the folder for Qt}
source=https://download.qt.io/online/qtsdkrepository/mac_x64/desktop/qt6_6113/qt6_6113/qt.qt6.6113.clang_64
version=6.11.3-0-202610220312
system=-MacOS-MacOS_15-Clang-MacOS-MacOS_15-X86_64-ARM64.7z
archives=(
	"qtbase fb9e4a68f2d217dcea330208a79b087b3f729cc7118ff2ca40be193cf80c7606"
	"qtdeclarative fc5b473993cc148e05209de888df35b217175a3d08e2dfac856d0bb70394bb2e"
	"qtsvg ba1e3941d01b00413fa424650191324c42e989719a6ed4f41ce43de7e8fb87a7"
	"qttools 95a53ddafffcaea6f01f2ea1e4b1aed62b6c868188ce06d4edf15c5233dfb2a4"
)

mkdir -p "$target"
downloads=$(mktemp -d)
for archive in "${archives[@]}"; do
	read -r name expected <<< "$archive"
	curl --fail --silent --show-error --location --retry 5 --retry-all-errors --output "$downloads/$name.7z" "$source/$version$name$system"
	echo "$expected  $downloads/$name.7z" | shasum -a 256 --check --quiet
	tar -xf "$downloads/$name.7z" -C "$target"
done

printf '[Paths]\nPrefix=..\n' > "$target/bin/qt.conf"
sed -i '' -e 's/^QT_EDITION = .*/QT_EDITION = OpenSource/' -e 's/^QT_LICHECK = .*/QT_LICHECK =/' "$target/mkspecs/qconfig.pri"
"$target/bin/qmake" -query QT_VERSION
