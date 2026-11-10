#!/usr/bin/env bash
# Writes the Wi-Fi credentials, the server URL and the OTA settings (issue 025) into the NVS partition of the device (issue 019).
#
# Usage: fw/provision/make-nvs.sh [--port /dev/cu.usbmodemXXXX] [--dry-run OUT.bin]
#
# The script asks for the SSID and the password (the password is not shown and is not in
# the shell history). It makes an NVS image with nvs_partition_gen from ESP-IDF 5.5 and
# writes it with espflash at the nvs offset of the partition table. --dry-run only writes
# the image to OUT.bin.
#
# Needs: python3 with esp-idf-nvs-partition-gen (pip install esp-idf-nvs-partition-gen),
# espflash 4.x. The image replaces the whole nvs partition: Wi-Fi calibration data is made
# again on the next boot.
set -euo pipefail

NVS_OFFSET=0x9000 # partitions.csv: nvs 24K after the bootloader and the table (ADR 0007)
NVS_SIZE=0x6000

port=()
out=""
while [ $# -gt 0 ]; do
  case "$1" in
    --port) port=(--port "$2"); shift 2 ;;
    --dry-run) out="$2"; shift 2 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

read -r -p "Wi-Fi SSID: " ssid
read -r -s -p "Wi-Fi password (empty for an open network): " pass
echo
read -r -p "Data server URL (http://host:port): " server_url
read -r -p "OTA base URL (http://host:port/path, empty for no OTA): " ota_base
ota_token=""
if [ -n "$ota_base" ]; then
  read -r -s -p "OTA token (not shown): " ota_token
  echo
fi

# Same rules as fw/e1003-fw/src/wifi_config.rs. Lengths are in bytes (UTF-8).
bytes() { local LC_ALL=C; echo "${#1}"; }
if [ -z "$ssid" ] || [ "$(bytes "$ssid")" -gt 32 ]; then
  echo "SSID must be 1 to 32 bytes" >&2; exit 1
fi
if [ -n "$pass" ] && { [ "$(bytes "$pass")" -lt 8 ] || [ "$(bytes "$pass")" -gt 63 ]; }; then
  echo "password must be empty or 8 to 63 bytes" >&2; exit 1
fi
case "$server_url" in
  http://[!/]*) ;;
  *) echo "server URL must start with http:// and a host" >&2; exit 1 ;;
esac
if [ "$(bytes "$server_url")" -gt 128 ] || [[ "$server_url" =~ [[:space:]] ]]; then
  echo "server URL must be at most 128 bytes, no spaces" >&2; exit 1
fi

if [ -n "$ota_base" ]; then
  case "$ota_base" in
    http://[!/]*) ;;
    *) echo "OTA base URL must start with http:// and a host" >&2; exit 1 ;;
  esac
  if [ "$(bytes "$ota_base")" -gt 128 ] || [[ "$ota_base" =~ [[:space:]] ]]; then
    echo "OTA base URL must be at most 128 bytes, no spaces" >&2; exit 1
  fi
  # Same rule as fw/e1003-fw/src/ota.rs: 1 to 128 printable ASCII bytes, no spaces.
  if [ -z "$ota_token" ] || [ "$(bytes "$ota_token")" -gt 128 ] \
    || LC_ALL=C grep -q '[^!-~]' <<< "$ota_token"; then
    echo "OTA token must be 1 to 128 printable ASCII bytes, no spaces" >&2; exit 1
  fi
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
chmod 700 "$tmp"

# CSV with quoted values: a quote in a value is doubled.
quote() { printf '"%s"' "${1//\"/\"\"}"; }
{
  echo "key,type,encoding,value"
  echo "e1003,namespace,,"
  echo "wifi_ssid,data,string,$(quote "$ssid")"
  echo "wifi_pass,data,string,$(quote "$pass")"
  echo "server_url,data,string,$(quote "$server_url")"
  if [ -n "$ota_base" ]; then
    echo "ota_base,data,string,$(quote "$ota_base")"
    echo "ota_token,data,string,$(quote "$ota_token")"
  fi
} > "$tmp/nvs.csv"

python3 -m esp_idf_nvs_partition_gen generate "$tmp/nvs.csv" "$tmp/nvs.bin" "$NVS_SIZE" > /dev/null

if [ -n "$out" ]; then
  cp "$tmp/nvs.bin" "$out"
  echo "NVS image written to $out (not flashed)"
  exit 0
fi
espflash write-bin "${port[@]}" "$NVS_OFFSET" "$tmp/nvs.bin"
echo "NVS written at $NVS_OFFSET. Reset the device."
