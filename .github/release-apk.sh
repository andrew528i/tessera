#!/usr/bin/env bash
set -euo pipefail

[ $# = 2 ] || { echo "usage: $0 APK COMMIT"; exit 2; }
apk=$(realpath "$1")
cd "$(dirname "$0")/.."
commit=$(git rev-parse --verify "$2^{commit}")
version=$(git show "$commit:Cargo.toml" | sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p')
name=Tessera-$version.apk
sum=$(sha256sum < "$apk" | cut -d' ' -f1)

entry() {
  printf '%s %s %s\t%s\n' "$@"
}

workflows=$(entry 100644 blob "$(git rev-parse "$commit:.github/workflows/release-apk.yml")" release-apk.yml | git mktree)
github=$({
  entry 100755 blob "$(git rev-parse "$commit:.github/release.sh")" release.sh
  entry 040000 tree "$workflows" workflows
} | git mktree)
tree=$({
  entry 040000 tree "$github" .github
  entry 100644 blob "$(git hash-object -w --no-filters "$apk")" "$name"
  entry 100644 blob "$(git hash-object -w --stdin <<< "$sum  $name")" "$name.sha256"
  entry 100644 blob "$(git hash-object -w --stdin <<< "$commit")" commit
} | git mktree)
made=$(git commit-tree "$tree" -m "chore(release): the Android file of $version")

echo "$name, SHA-256 $sum, for the draft built from $commit"
echo "git push origin $made:refs/heads/build/release-apk"
echo "git push origin :refs/heads/build/release-apk    # once it is attached"
