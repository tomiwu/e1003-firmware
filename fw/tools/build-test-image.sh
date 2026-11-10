#!/usr/bin/env bash
# Builds the test-pattern firmware and writes a merged flash image (from 0x0) with its sha256.
# Output: out/e1003-fw-test-pattern.bin and out/e1003-fw-test-pattern.bin.sha256
# Needs the esp toolchain (~/export-esp.sh) and espflash. Usage: fw/tools/build-test-image.sh
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
out="$root/out"
name=e1003-fw-test-pattern.bin
# shellcheck source=/dev/null
. "$HOME/export-esp.sh"
(cd "$root/fw/e1003-fw" && cargo build --release --locked --features test-pattern)
mkdir -p "$out"
espflash save-image --chip esp32s3 --flash-size 16mb --merge \
  "$root/fw/e1003-fw/target/xtensa-esp32s3-espidf/release/e1003-fw" "$out/$name"
(cd "$out" && sha256sum "$name" > "$name.sha256")
cat "$out/$name.sha256"
