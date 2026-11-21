#!/usr/bin/env bash
# Runs the host unit tests of the pure firmware modules (no ESP-IDF needed).
# The fw crate builds only for xtensa, so these modules are tested with rustc --test.
set -euo pipefail
cd "$(dirname "$0")/.."
target_dir="${CARGO_TARGET_DIR:-target}"
out="${target_dir}/fw-host-tests"
mkdir -p "$out"
cargo build -q -p e1003-core -p it8951-driver
core_rlib="${target_dir}/debug/libe1003_core.rlib"
driver_rlib="${target_dir}/debug/libit8951_driver.rlib"
[ -f "$core_rlib" ] || { echo "test-fw-host: missing $core_rlib after cargo build -p e1003-core" >&2; exit 1; }
[ -f "$driver_rlib" ] || { echo "test-fw-host: missing $driver_rlib after cargo build -p it8951-driver" >&2; exit 1; }
modules=(fw/e1003-fw/src/ask_audio.rs fw/e1003-fw/src/banner.rs fw/e1003-fw/src/battery.rs fw/e1003-fw/src/boot_log.rs fw/e1003-fw/src/bsp.rs fw/e1003-fw/src/fixture_home_time.rs fw/e1003-fw/src/mic_level.rs fw/e1003-fw/src/mode_table.rs fw/e1003-fw/src/partial_settings.rs fw/e1003-fw/src/stack.rs fw/e1003-fw/src/wifi_config.rs fw/e1003-fw/src/wifi_ready.rs)
for m in "${modules[@]}"; do
  name=$(basename "$m" .rs)
  if [ "$name" = fixture_home_time ]; then
    # This module uses e1003_core types; link the workspace library for host rustc.
    rustc --edition 2024 --test -D warnings \
      --extern e1003_core="$core_rlib" \
      -L "dependency=${target_dir}/debug/deps" \
      "$m" -o "$out/$name"
  elif [ "$name" = partial_settings ]; then
    rustc --edition 2024 --test -D warnings \
      --extern it8951_driver="$driver_rlib" \
      -L "dependency=${target_dir}/debug/deps" \
      "$m" -o "$out/$name"
  else
    rustc --edition 2024 --test -D warnings "$m" -o "$out/$name"
  fi
  "$out/$name"
done
