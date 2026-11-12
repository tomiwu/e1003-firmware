#!/usr/bin/env bash
# Runs the host unit tests of the pure firmware modules (no ESP-IDF needed).
# The fw crate builds only for xtensa, so these modules are tested with rustc --test.
set -euo pipefail
cd "$(dirname "$0")/.."
out=target/fw-host-tests
mkdir -p "$out"
cargo build -q -p e1003-core
modules=(fw/e1003-fw/src/banner.rs fw/e1003-fw/src/battery.rs fw/e1003-fw/src/boot_log.rs fw/e1003-fw/src/bsp.rs fw/e1003-fw/src/fixture_home_time.rs fw/e1003-fw/src/mode_table.rs fw/e1003-fw/src/stack.rs fw/e1003-fw/src/wifi_config.rs fw/e1003-fw/src/wifi_ready.rs)
for m in "${modules[@]}"; do
  name=$(basename "$m" .rs)
  if [ "$name" = fixture_home_time ]; then
    # This module uses e1003_core types; link the workspace library for host rustc.
    rustc --edition 2024 --test -D warnings \
      --extern e1003_core="target/debug/libe1003_core.rlib" \
      -L dependency=target/debug/deps \
      "$m" -o "$out/$name"
  else
    rustc --edition 2024 --test -D warnings "$m" -o "$out/$name"
  fi
  "$out/$name"
done
