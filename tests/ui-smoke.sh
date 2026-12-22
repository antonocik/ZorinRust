#!/usr/bin/env bash
# Launch every window on a virtual display and fail if one dies or complains
# about its stylesheet. Unit tests cannot catch that; this can.
#
# usage: tests/ui-smoke.sh [path-to-binaries]
set -u

BIN_DIR="${1:-target/debug}"
APPS=(zr-panel zr-launcher zr-explorer zr-taskmgr zr-du zr-clean)

if ! command -v Xvfb >/dev/null 2>&1; then
    echo "skipped: Xvfb is not installed (sudo apt install xvfb)"
    exit 0
fi

DISP=":$((90 + RANDOM % 60))"
Xvfb "$DISP" -screen 0 1280x800x24 >/dev/null 2>&1 &
XPID=$!
trap 'kill $XPID 2>/dev/null' EXIT
for _ in $(seq 1 25); do
    [ -e "/tmp/.X11-unix/X${DISP#:}" ] && break
    sleep 0.2
done
export DISPLAY=$DISP

failures=0
for app in "${APPS[@]}"; do
    binary="$BIN_DIR/$app"
    if [ ! -x "$binary" ]; then
        echo "FAIL $app: $binary not built"
        failures=$((failures + 1))
        continue
    fi
    log=$(mktemp)
    "$binary" >"$log" 2>&1 &
    pid=$!
    sleep 3
    if ! kill -0 $pid 2>/dev/null; then
        echo "FAIL $app: exited before being asked to stop"
        sed 's/^/    /' "$log"
        failures=$((failures + 1))
    elif grep -q "Theme parser error" "$log"; then
        echo "FAIL $app: stylesheet did not parse"
        grep "Theme parser error" "$log" | sed 's/^/    /'
        failures=$((failures + 1))
    else
        echo "ok   $app"
    fi
    kill $pid 2>/dev/null
    wait $pid 2>/dev/null
    rm -f "$log"
done

if [ $failures -ne 0 ]; then
    echo "$failures window(s) failed"
    exit 1
fi
echo "all windows started cleanly"
