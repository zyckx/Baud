#!/usr/bin/env bash
set -eu

target/release/serial-gpui &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
timeout 30s xdotool search --sync --onlyvisible --name '^Serial GPUI$'
kill -0 "$pid"
