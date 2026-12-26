#!/usr/bin/env bash
# Runs the clipboard test on a Wayland desktop without a screen. Needs sway.
set -euo pipefail
cd "$(dirname "$0")/.."

folder=$(mktemp -d)
export XDG_RUNTIME_DIR=$folder
chmod 700 "$folder"
unset DISPLAY WAYLAND_DISPLAY SWAYSOCK
echo 'xwayland disable' >"$folder/config"
WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 \
  sway --config "$folder/config" >"$folder/log" 2>&1 &
sway=$!
trap 'kill "$sway" 2>/dev/null || true; wait || true; rm -rf "$folder"' EXIT

for _ in {1..100}; do
  for socket in "$folder"/wayland-*; do
    if [[ -S $socket ]]; then
      export WAYLAND_DISPLAY=${socket##*/}
      break 2
    fi
  done
  sleep 0.1
done
if [[ -z ${WAYLAND_DISPLAY:-} ]]; then
  echo "sway did not start:"
  cat "$folder/log"
  exit 1
fi
MURMUR_TEST_WAYLAND=1 CARGO_TARGET_DIR=target/test \
  cargo test --locked -p murmur-desktop --test wayland -- --nocapture
