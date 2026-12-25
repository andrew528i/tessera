#!/usr/bin/env bash
set -euo pipefail

target=${1:?pass the folder or application to scan}
rules=/var/protected/xprotect/XProtect.bundle/Contents/Resources/XProtect.yara
[ -r "$rules" ] || rules=/Library/Apple/System/Library/CoreServices/XProtect.bundle/Contents/Resources/XProtect.yara
[ -r "$rules" ] || { echo "this Mac has no XProtect rules, the scan did not run" >&2; exit 2; }
[ -n "$(find "$target" -type f -print -quit)" ] || { echo "nothing to scan in $target" >&2; exit 2; }

errors=$(mktemp)
found=$(yara -s -r "$rules" "$target" 2> "$errors") || { cat "$errors" >&2; exit 2; }
if [ -n "$found" ]; then
	echo "XProtect would remove this build:" >&2
	echo "$found" >&2
	exit 1
fi
echo "XProtect finds nothing in $target"
