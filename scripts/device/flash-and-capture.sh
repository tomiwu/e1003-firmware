#!/usr/bin/env bash
# Flashes the firmware files, captures the serial log until deep sleep and prints the timing
# table (issue 133). Run this script on the device host (macOS or Linux).
#
# Usage: scripts/device/flash-and-capture.sh --dir DIR --port PORT [--nvs NVS.bin] [--app-only]
#                                            [--log FILE] [--timeout SECONDS]
#
# DIR has boot.bin, ptable.bin, app.bin and SHA256SUMS (from scripts/device/make-artifacts.sh).
# The script checks each sha256 before any write. It erases otadata and makes one write-flash:
# boot 0x0, ptable 0x8000, nvs 0x9000 (only with --nvs) and app 0x20000 (partitions.csv).
# --app-only erases otadata and writes only the app.
# The baud is 921600. After an error the script tries 460800, then 230400.
# esptool checks the hash of the flash contents after each write.
# The log file (default DIR/capture.log) has mode 600. The script prints no Wi-Fi values.
# Exit codes: 0 deep sleep seen, 1 check or flash error, 2 usage error, 3 capture stopped at
# a panic, a reset loop or the timeout (default 240 s).
#
# Needs: bash, python3 with pyserial, esptool 5.x (pip3 install esptool).
# ESPTOOL sets another esptool command (default: python3 -m esptool).
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
BAUDS=(921600 460800 230400)
NVS_BYTES=24576 # partitions.csv: nvs 0x9000, size 0x6000
read -r -a ESPTOOL_CMD <<< "${ESPTOOL:-python3 -m esptool}"

usage() {
  echo "usage: $0 --dir DIR --port PORT [--nvs NVS.bin] [--app-only] [--log FILE] [--timeout SECONDS]" >&2
  exit 2
}

sha256_of() { # file
  if command -v sha256sum > /dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi |
    awk '{ print $1 }'
}

# Print the sha256 that the SHA256SUMS file has for one file name.
expected_sha() { # sums name
  awk -v name="$2" '{ f = $2; sub(/^\*/, "", f); if (f == name) { print $1; exit } }' "$1"
}

check_sha() { # dir name
  local want got
  [ -f "$1/$2" ] || { echo "flash: no file $2" >&2; return 1; }
  [ -f "$1/SHA256SUMS" ] || { echo "flash: no file SHA256SUMS" >&2; return 1; }
  want=$(expected_sha "$1/SHA256SUMS" "$2")
  [ -n "$want" ] || { echo "flash: SHA256SUMS has no sha256 for $2" >&2; return 1; }
  got=$(sha256_of "$1/$2")
  [ "$want" = "$got" ] || { echo "flash: sha256 mismatch for $2" >&2; return 1; }
  echo "flash: sha256 OK for $2"
}

# The stored nvs.bin has no entry in SHA256SUMS. A wrong size would damage otadata.
check_nvs() { # file
  [ -f "$1" ] || { echo "flash: no nvs file" >&2; return 1; }
  [ "$(wc -c < "$1")" -eq "$NVS_BYTES" ] || { echo "flash: the nvs file must have $NVS_BYTES bytes" >&2; return 1; }
}

run_esptool() { # baud command args...
  "${ESPTOOL_CMD[@]}" --chip esp32s3 --port "$port" --baud "$1" --after no-reset "${@:2}"
}

flash_at() { # baud
  run_esptool "$1" erase-region 0xF000 0x2000 && run_esptool "$1" write-flash "${images[@]}"
}

flash() {
  local baud
  for baud in "${BAUDS[@]}"; do
    echo "flash: baud $baud"
    if flash_at "$baud"; then return 0; fi
    echo "flash: error at baud $baud" >&2
  done
  echo "flash: all bauds failed" >&2
  return 1
}

dir="" port="" nvs="" log="" timeout=240 app_only=0
while [ $# -gt 0 ]; do
  case "$1" in
    --dir)
      [ $# -ge 2 ] || usage
      dir="$2"
      shift 2
      ;;
    --port)
      [ $# -ge 2 ] || usage
      port="$2"
      shift 2
      ;;
    --nvs)
      [ $# -ge 2 ] || usage
      nvs="$2"
      shift 2
      ;;
    --log)
      [ $# -ge 2 ] || usage
      log="$2"
      shift 2
      ;;
    --timeout)
      [ $# -ge 2 ] || usage
      timeout="$2"
      shift 2
      ;;
    --app-only) app_only=1; shift ;;
    *) usage ;;
  esac
done
if [ -z "$dir" ] || [ -z "$port" ]; then
  usage
fi
if [ "$app_only" -eq 1 ] && [ -n "$nvs" ]; then
  echo "flash: --app-only does not write nvs" >&2
  usage
fi
log="${log:-$dir/capture.log}"

if [ "$app_only" -eq 1 ]; then
  check_sha "$dir" app.bin || exit 1
  images=(0x20000 "$dir/app.bin")
else
  for name in boot.bin ptable.bin app.bin; do
    check_sha "$dir" "$name" || exit 1
  done
  images=(0x0 "$dir/boot.bin" 0x8000 "$dir/ptable.bin")
  if [ -n "$nvs" ]; then
    check_nvs "$nvs" || exit 1
    images+=(0x9000 "$nvs")
  fi
  images+=(0x20000 "$dir/app.bin")
fi

flash || exit 1

rc=0
python3 "$HERE/capture-serial.py" --port "$port" --log "$log" --timeout "$timeout" --reset || rc=$?
echo
python3 "$HERE/parse-boot-log.py" "$log"
exit "$rc"
