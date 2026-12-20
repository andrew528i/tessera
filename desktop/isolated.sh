#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")" && pwd)
base=${TESSERA_ISOLATED_DIR:-$(mktemp -d "${TMPDIR:-/tmp}/tessera-desktop-isolated.XXXXXX")}
mkdir -p "$base/home/.config" "$base/home/.local/share" "$base/home/.local/state" "$base/home/.cache" "$base/run"
chmod 700 "$base/run"
config="$base/dbus.conf"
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
export HOME="$base/home"
export XDG_CONFIG_HOME="$base/home/.config"
export XDG_DATA_HOME="$base/home/.local/share"
export XDG_STATE_HOME="$base/home/.local/state"
export XDG_CACHE_HOME="$base/home/.cache"
export XDG_RUNTIME_DIR="$base/run"
export TESSERA_ISOLATED=1
unset WAYLAND_DISPLAY DISPLAY XAUTHORITY DBUS_SESSION_BUS_ADDRESS XDG_CURRENT_DESKTOP KDE_FULL_SESSION XDG_SESSION_TYPE
status=0
if [ "${TESSERA_ISOLATED_DISPLAY:-offscreen}" = "xvfb" ]; then
  set +e
  dbus-run-session --config-file="$config" -- xvfb-run -a -s "-screen 0 1280x800x24" "$@"
  status=$?
  set -e
else
  export QT_QPA_PLATFORM="${QT_QPA_PLATFORM:-offscreen}"
  set +e
  dbus-run-session --config-file="$config" -- "$@"
  status=$?
  set -e
fi
exit "$status"
