#!/usr/bin/env bash
# Long Desktop budgets (scenario chains + real-binary UI walks).
# Wired into `make soak`; runs under the shared heavy lock, nice/ionice and stops by a set time.
set -euo pipefail
if [ "${TESSERA_ISOLATED:-}" != "1" ]; then
  echo "desktop soak: run it through make -C desktop soak (an isolated session is required)" >&2
  exit 2
fi
root=$(cd "$(dirname "$0")/.." && pwd)
scenario_seconds=${SOAK_SECONDS:-3600}
walk_seconds=${UI_WALK_SECONDS:-1800}
state=${HOME}/.local/state/tessera-scenarios
mkdir -p "$state"
log=${SOAK_LOG:-"$state/desktop-soak.log"}
if [ -z "${SOAK_LOCKED:-}" ]; then
  exec flock -o /tmp/tessera-heavy.lock nice -n 19 ionice -c3 \
    env SOAK_LOCKED=1 SOAK_SECONDS="$scenario_seconds" UI_WALK_SECONDS="$walk_seconds" \
    STOP="${STOP:-}" SOAK_LOG="$log" "$0" "$@"
fi
if [ "${SOAK_BUILD:-1}" != "0" ]; then
  (
    cd "$root/desktop"
    env CARGO_BUILD_JOBS=4 cargo test --bin tessera-desktop --no-run
  ) >> "$log" 2>&1 || { echo "desktop soak: prebuild failed" >> "$log"; exit 2; }
fi
start=$(date +%s)
if [ -n "${STOP:-}" ]; then
  deadline=$STOP
else
  deadline=$((start + scenario_seconds + walk_seconds))
fi
remaining() {
  local left=$((deadline - $(date +%s)))
  if [ "$left" -lt 0 ]; then echo 0; else echo "$left"; fi
}
if [ "$(remaining)" -le 0 ]; then
  echo "desktop soak: nothing to do, STOP is in the past" >> "$log"
  exit 0
fi
daemon=${TESSERAD_BIN:-${TESSERAD:-$root/target/debug/tesserad}}
desktop=${TESSERA_DESKTOP_BIN:-}
if [ -z "$desktop" ]; then
  for candidate in "$root/desktop/target/release/tessera-desktop" "$root/desktop/target/debug/tessera-desktop"; do
    if [ -x "$candidate" ]; then desktop=$candidate; break; fi
  done
fi
if [ ! -x "$daemon" ] || [ -z "$desktop" ] || [ ! -x "$desktop" ]; then
  echo "desktop soak: missing binaries (daemon=$daemon desktop=${desktop:-none}); build them or set TESSERAD_BIN and TESSERA_DESKTOP_BIN" >> "$log"
  exit 2
fi
echo "desktop soak start: scenario_seconds=$scenario_seconds walk_seconds=$walk_seconds deadline=$deadline log=$log" >> "$log"
scenario_budget=$(( $(remaining) < scenario_seconds ? $(remaining) : scenario_seconds ))
status=0
if [ "$scenario_budget" -gt 1 ]; then
  scenario_deadline=$(( $(date +%s) + scenario_budget ))
  echo "desktop scenario soak start: budget=$scenario_budget deadline=$scenario_deadline" >> "$log"
  (
    cd "$root/desktop"
    env CARGO_BUILD_JOBS=4 TESSERAD="$daemon" \
      SOAK_SECONDS="$scenario_budget" SOAK_DEADLINE="$scenario_deadline" \
      SOAK_START_SEED="${SOAK_START_SEED:-1}" SOAK_SHRINK="${SOAK_SHRINK:-1}" \
      cargo test --bin tessera-desktop scenario_desktop_soak -- --ignored --nocapture
  ) >> "$log" 2>&1 || { echo "desktop soak: scenario layer exited non-zero" >> "$log"; status=1; }
fi
left=$(( $(remaining) < walk_seconds ? $(remaining) : walk_seconds ))
if [ "$left" -gt 10 ]; then
  walk_deadline=$(( $(date +%s) + left ))
  echo "desktop UI walk start: budget=$left deadline=$walk_deadline" >> "$log"
  config=$(mktemp)
  trap 'rm -f "$config"' EXIT
  cat > "$config" <<'EOF'
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
EOF
  xdg=$(mktemp -d)
  trap 'rm -f "$config"; rm -rf "$xdg"' EXIT
  python=${PYTHON:-python3}
  (
    cd "$root"
    env XDG_DATA_DIRS="$xdg" QT_QUICK_BACKEND=software \
      xvfb-run -a -s "-screen 0 1280x800x24" \
      dbus-run-session --config-file="$config" -- \
      "$python" -u desktop/tests/walk.py "$desktop" "$daemon" core/tests/fixtures/backup.tessera \
      --seconds "$left" --deadline "$walk_deadline" --seed "${WALK_SEED:-0}"
  ) >> "$log" 2>&1 || { echo "desktop soak: UI walk layer exited non-zero" >> "$log"; status=1; }
fi
echo "desktop soak finished: elapsed=$(($(date +%s) - start))s status=$status deadline=$deadline" >> "$log"
exit "$status"
