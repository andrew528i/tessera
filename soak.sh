#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")" && pwd)
seconds=${SOAK_SECONDS:-7200}
state=${HOME}/.local/state/tessera-scenarios
mkdir -p "$state"
log=${SOAK_LOG:-"$state/soak.log"}
if [ -z "${SOAK_LOCKED:-}" ]; then
  exec flock -o /tmp/tessera-heavy.lock nice -n 19 ionice -c3 env SOAK_LOCKED=1 SOAK_SECONDS="$seconds" SOAK_DEADLINE="${SOAK_DEADLINE:-}" SOAK_LOG="$log" "$0"
fi
start=$(date +%s)
deadline=${SOAK_DEADLINE:-$((start + seconds))}
remaining() { local left=$((deadline - $(date +%s))); if [ "$left" -lt 0 ]; then echo 0; else echo "$left"; fi; }
if [ "$(remaining)" -le 0 ]; then
  echo "soak: nothing to do, deadline is in the past" >> "$log"
  exit 0
fi
core_budget=$(( $(remaining) * 60 / 100 ))
if [ "$core_budget" -lt 1 ]; then core_budget=1; fi
core_deadline=$(( $(date +%s) + core_budget ))
echo "soak start: seconds=$seconds deadline=$deadline core_budget=$core_budget log=$log" >> "$log"
cd "$root"
nix develop -c env CARGO_BUILD_JOBS=4 \
  SOAK_SECONDS="$core_budget" SOAK_DEADLINE="$core_deadline" \
  SOAK_START_SEED="${SOAK_START_SEED:-1}" SOAK_SHRINK="${SOAK_SHRINK:-1}" \
  cargo test -p tessera-core --test scenario scenario_core_soak -- --ignored --nocapture >> "$log" 2>&1 || echo "soak: core layer exited non-zero" >> "$log"
left=$(remaining)
if [ "$left" -gt 0 ]; then
  echo "soak android start: budget=$left" >> "$log"
  nix develop "$root/android" -c env CARGO_BUILD_JOBS=4 \
    SOAK_SECONDS="$left" SOAK_DEADLINE="$deadline" \
    make -C "$root/android" soak >> "$log" 2>&1 || echo "soak: android layer exited non-zero" >> "$log"
fi
echo "soak finished: elapsed=$(($(date +%s) - start))s deadline=$deadline" >> "$log"
