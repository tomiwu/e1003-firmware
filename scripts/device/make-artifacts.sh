#!/usr/bin/env bash
# Builds the release firmware and writes the files for scripts/device/flash-and-capture.sh
# (issue 133). Run this script on the build host.
#
# Usage: scripts/device/make-artifacts.sh [OUT_DIR]   (default: out/device)
#
# Output: boot.bin (the first 0x8000 bytes of the merged image), ptable.bin (0x8000-0x9000),
# app.bin (the app image for 0x20000) and SHA256SUMS.
# Needs the esp toolchain (~/export-esp.sh) and espflash 4.x.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
FW="$ROOT/fw/e1003-fw"
ELF="$FW/target/xtensa-esp32s3-espidf/release/e1003-fw"
BOOT_BYTES=$((0x8000))
PTABLE_BYTES=$((0x1000))
PTABLE_MAGIC=aa50 # each entry of an ESP-IDF partition table starts with the bytes AA 50

out="${1:-$ROOT/out/device}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# shellcheck source=/dev/null
. "$HOME/export-esp.sh"
# espflash reads the partition table from espflash.toml in the firmware directory.
cd "$FW"
cargo build --release --locked
espflash save-image --chip esp32s3 --flash-size 16mb --merge "$ELF" "$tmp/merged.bin"
espflash save-image --chip esp32s3 --flash-size 16mb "$ELF" "$tmp/app.bin"

head -c "$BOOT_BYTES" "$tmp/merged.bin" > "$tmp/boot.bin"
# Read bytes 0x8000-0x9000 without a pipe. `tail | head` can exit with SIGPIPE under `pipefail`.
dd if="$tmp/merged.bin" of="$tmp/ptable.bin" bs=1 skip="$BOOT_BYTES" count="$PTABLE_BYTES" status=none
magic=$(head -c 2 "$tmp/ptable.bin" | od -An -tx1 | tr -d ' \n')
if [ "$magic" != "$PTABLE_MAGIC" ]; then
  echo "make-artifacts: no partition table at 0x8000 of the merged image" >&2
  exit 1
fi

cp "$tmp/boot.bin" "$tmp/ptable.bin" "$tmp/app.bin" "$out/"
(cd "$out" && sha256sum boot.bin ptable.bin app.bin > SHA256SUMS)
echo "make-artifacts: files written to $out"
cat "$out/SHA256SUMS"
