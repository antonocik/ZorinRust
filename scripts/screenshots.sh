#!/usr/bin/env bash
# Regenerate docs/screenshots by running each window on a virtual display.
# Requires xvfb and imagemagick.
set -eu

BIN_DIR="${1:-target/debug}"
OUT="docs/screenshots"
mkdir -p "$OUT"

for app in panel launcher explorer taskmgr du clean; do
    binary="$BIN_DIR/zr-$app"
    [ -x "$binary" ] || { echo "missing $binary"; exit 1; }
    disp=":$((90 + RANDOM % 60))"
    Xvfb "$disp" -screen 0 1280x800x24 >/dev/null 2>&1 &
    xpid=$!
    for _ in $(seq 1 25); do [ -e "/tmp/.X11-unix/X${disp#:}" ] && break; sleep 0.2; done
    DISPLAY=$disp "$binary" >/dev/null 2>&1 &
    apid=$!
    sleep 5
    DISPLAY=$disp import -window root "$OUT/$app.png"
    kill $apid 2>/dev/null || true
    wait $apid 2>/dev/null || true
    kill $xpid 2>/dev/null || true
    wait $xpid 2>/dev/null || true
    echo "captured $OUT/$app.png"
done
