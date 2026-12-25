#!/usr/bin/env bash
set -euo pipefail

CERTIFICATE=8571d85f5303d6952b519546103a2231fa5496baa7614be9dced6e6c9f36608f
SUMS='## SHA-256'

fail() {
  echo "::error::$*"
  exit 1
}

release() {
  gh release view "$tag" --json "$1" --jq ".$1"
}

drafts() {
  gh release list --limit 200 --json tagName,isDraft --jq ".[] | select(.tagName == \"$tag\") | .isDraft"
}

add_sums() {
  printf '\n%s\n\n```\n%s\n```\n' "$SUMS" "$(cat SHA256SUMS.txt)" >> notes.md
}

take_back() {
  all=$(mktemp -d)
  gh release download "$tag" --pattern 'Tessera-*' --dir "$all"
}

check_apk() {
  local apk=$1 version=$2 tools certificates about
  tools=$(find "$ANDROID_HOME/build-tools" -mindepth 1 -maxdepth 1 | sort -V | tail -1)
  certificates=$("$tools/apksigner" verify --print-certs "$apk" | sed -n 's/.*certificate SHA-256 digest: //p' | sort -u)
  [ "$certificates" = "$CERTIFICATE" ] || fail "$apk is signed by ${certificates:-nobody}"
  about=$("$tools/aapt2" dump badging "$apk")
  grep -q "^package: name='dev.panzer.tessera' versionCode='[0-9]*' versionName='$version' " <<< "$about" || fail "$apk is another program or version: $(head -1 <<< "$about")"
  if grep -q '^application-debuggable' <<< "$about"; then fail "$apk is a debug build"; fi
  grep -q "'android.permission.RECEIVE_SMS'" <<< "$about" || fail "$apk is not the full build"
}

draft() {
  local built=$1 version files=() name found state
  version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' Cargo.toml)
  [ -n "$version" ] || fail 'Cargo.toml has no version'
  tag=v$version
  [ -s "docs/releases/$version.md" ] || fail "docs/releases/$version.md is missing"
  mkdir release
  for name in "Tessera-$version-x64.exe" "Tessera-$version-arm64.exe" "Tessera-$version.dmg"; do
    found=$(find "$built" -name "$name")
    [ "$(grep -c . <<< "$found")" = 1 ] || fail "expected one $name, found: ${found:-none}"
    cp "$found" "release/$name"
    files+=("release/$name")
  done
  state=$(drafts)
  if grep -q false <<< "$state"; then fail "$tag is already published"; fi
  [ -z "$(gh api "repos/$GH_REPO/git/matching-refs/tags/$tag" --jq ".[] | select(.ref == \"refs/tags/$tag\") | .ref")" ] || fail "the tag $tag already exists"
  for _ in $state; do gh release delete "$tag" --yes; done
  (cd release && sha256sum -- *) > SHA256SUMS.txt
  cp "docs/releases/$version.md" notes.md
  add_sums
  gh release create "$tag" --draft --target "$GITHUB_SHA" --title "Tessera $version (not complete, the Android file is missing)" --notes-file notes.md "${files[@]}" SHA256SUMS.txt
  take_back
  (cd "$all" && sha256sum -c) < SHA256SUMS.txt
}

apk() {
  local found version commit
  found=$(ls Tessera-*.apk)
  [ "$(grep -c . <<< "$found")" = 1 ] || fail "expected one APK, found: $found"
  version=${found#Tessera-}
  version=${version%.apk}
  tag=v$version
  commit=$(cat commit)
  sha256sum -c "$found.sha256" || fail "$found is damaged"
  grep -q "  $found\$" "$found.sha256" || fail "the sum is of another file"
  check_apk "$found" "$version"
  [ "$(drafts)" = true ] || fail "there is no single draft of $tag, build the release first"
  [ "$(release targetCommitish)" = "$commit" ] || fail "the draft is built from $(release targetCommitish), the APK from $commit"
  gh release upload "$tag" "$found" --clobber
  take_back
  cmp "$found" "$all/$found"
  [ "$(cd "$all" && printf '%s\n' * | sort)" = "$(printf '%s\n' "Tessera-$version-x64.exe" "Tessera-$version-arm64.exe" "Tessera-$version.dmg" "$found" | sort)" ] || fail "the draft holds other files: $(ls "$all")"
  gh release download "$tag" --pattern SHA256SUMS.txt --output before.txt
  (cd "$all" && sha256sum -c) < before.txt || fail 'a file of the draft has changed'
  (cd "$all" && sha256sum -- *) > SHA256SUMS.txt
  printf '%s\n' "$(release body | tr -d '\r' | sed "/^$SUMS\$/,\$d")" > notes.md
  add_sums
  gh release upload "$tag" SHA256SUMS.txt --clobber
  gh release edit "$tag" --draft --title "Tessera $version" --notes-file notes.md
}

"$@"
