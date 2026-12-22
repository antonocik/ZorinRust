#!/usr/bin/env bash
# Build every component, using gtk4-layer-shell when the system has it.
set -eu

cd "$(dirname "$0")/.."

features=()
if pkg-config --exists gtk4-layer-shell-0 2>/dev/null; then
    features=(--features zr-panel/layer-shell)
    echo "building with layer-shell support"
else
    echo "building without layer-shell (bar will be a plain window)"
fi

exec cargo build --release "${features[@]}" "$@"
