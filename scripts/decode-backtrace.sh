#!/usr/bin/env bash
# Decodes the "Backtrace:" lines of an ESP32-S3 serial log with addr2line.
# Usage: scripts/decode-backtrace.sh <elf> <log>
set -euo pipefail

if [ "$#" -ne 2 ]; then
  echo "usage: $0 <elf> <log>" >&2
  exit 2
fi
elf=$1
log=$2
[ -f "$elf" ] || { echo "no such ELF: $elf" >&2; exit 1; }
[ -f "$log" ] || { echo "no such log: $log" >&2; exit 1; }

tool=${ADDR2LINE:-}
if [ -z "$tool" ]; then
  for c in xtensa-esp32s3-elf-addr2line llvm-addr2line addr2line; do
    if command -v "$c" >/dev/null; then tool=$c; break; fi
  done
fi
[ -n "$tool" ] || { echo "no addr2line tool found" >&2; exit 1; }

# Each backtrace entry is PC:SP. Only the PC goes to addr2line.
grep -h 'Backtrace:' "$log" | sed 's/.*Backtrace://' | tr ' ' '\n' |
  sed -n 's/^\(0x[0-9A-Fa-f]*\):0x[0-9A-Fa-f]*$/\1/p' |
  xargs -r "$tool" -pfiaC -e "$elf"
