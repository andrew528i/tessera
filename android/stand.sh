#!/usr/bin/env bash
set -euo pipefail

directory=$1
binaries=$2
port=${STAND_PORT:?STAND_PORT is required}
password="correct horse battery"
tessera() { printf '%s\n' "$password" | TESSERA_SOCKET="$directory/hub.sock" "$binaries/tessera" "$@"; }
links() {
  for name in link link2; do
    tessera device add | grep -o "tessera://[^']*" >"$directory/$name"
  done
}

if [ "${3:-}" = links ]; then
  links
  exit 0
fi

mkdir -p "$directory"
"$binaries/tesserad" --state "$directory/state" --socket "$directory/hub.sock" --owner "$(id -u)" \
  --listen "127.0.0.1:$port" --advertise 10.0.2.2 >"$directory/hub.log" 2>&1 &
echo $! >"$directory/hub.pid"
for _ in $(seq 100); do TESSERA_SOCKET="$directory/hub.sock" "$binaries/tessera" status >/dev/null 2>&1 && break; sleep 0.1; done
printf '%s\n%s\n' "$password" "$password" | TESSERA_SOCKET="$directory/hub.sock" "$binaries/tessera" init >/dev/null 2>&1
tessera group add Work >/dev/null
printf '%s\nhunter22\nhunter22\n' "$password" | TESSERA_SOCKET="$directory/hub.sock" "$binaries/tessera" \
  add --title GitHub --username octocat --url https://github.com --totp JBSWY3DPEHPK3PXP --group Work >/dev/null
tessera add --title Proton --username me@proton.me --url https://account.proton.me --generate >/dev/null
tessera add --kind note --title Wi-Fi --notes "ASUS: correct-horse" >/dev/null
