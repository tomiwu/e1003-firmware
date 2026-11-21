#!/usr/bin/env bash
# Writes the Wi-Fi credentials, the server URL, the OTA settings (issue 025) and the voice-ask
# settings (issue 288) into the NVS partition of the device (issue 019).
#
# Usage: fw/provision/make-nvs.sh [--port /dev/cu.usbmodemXXXX] [--dry-run OUT.bin]
#        fw/provision/make-nvs.sh --from-file VALUES [--out OUT.bin]
#
# The script asks for the SSID and the password (the password is not shown and is not in
# the shell history). It makes an NVS image with nvs_partition_gen from ESP-IDF 5.5 and
# writes it with espflash at the nvs offset of the partition table. --dry-run only writes
# the image to OUT.bin.
#
# --from-file asks no questions and does not flash (issue 133). It reads the values from the
# file VALUES and writes the image to OUT.bin (default nvs.bin). The file has one KEY=VALUE
# line for each key: wifi_ssid, wifi_pass, server_url and, for OTA, ota_base and ota_token.
# Optional for voice ask: ask_token (the Bearer token of POST /ask) and ask_silence_ms.
# The value is all text after the first "=". Keep the file and the image outside the
# repository. The script prints no values. An image file always has mode 600.
#
# Needs: python3 with esp-idf-nvs-partition-gen (pip install esp-idf-nvs-partition-gen),
# espflash 4.x. The image replaces the whole nvs partition: Wi-Fi calibration data is made
# again on the next boot.
set -euo pipefail
umask 077

NVS_OFFSET=0x9000 # partitions.csv: nvs 24K after the bootloader and the table (ADR 0007)
NVS_SIZE=0x6000

port=()
out=""
from=""
while [ $# -gt 0 ]; do
  case "$1" in
    --port) port=(--port "$2"); shift 2 ;;
    --dry-run | --out) out="$2"; shift 2 ;;
    --from-file) from="$2"; shift 2 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

# Print the value of one key of the value file: the text after the first "=".
# When the key is not in the file, print nothing (an empty value).
value_of() { # file key
  local line
  while IFS= read -r line || [ -n "$line" ]; do
    case "$line" in
      "$2="*) printf '%s' "${line#*=}"; return 0 ;;
    esac
  done < "$1"
}

if [ -n "$from" ]; then
  [ -r "$from" ] || { echo "cannot read the value file" >&2; exit 1; }
  out="${out:-nvs.bin}"
  ssid=$(value_of "$from" wifi_ssid)
  pass=$(value_of "$from" wifi_pass)
  server_url=$(value_of "$from" server_url)
  ota_base=$(value_of "$from" ota_base)
  ota_token=$(value_of "$from" ota_token)
  ask_token=$(value_of "$from" ask_token)
  ask_silence_ms=$(value_of "$from" ask_silence_ms)
else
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
  read -r -s -p "Ask token (not shown, empty for no voice ask): " ask_token
  echo
  read -r -p "Ask silence in ms (600 to 2000, empty for the default): " ask_silence_ms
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

# Same rule as e1003_core::ask::client::token_ok: 1 to 128 printable ASCII bytes, no spaces.
if [ -n "$ask_token" ] && { [ "$(bytes "$ask_token")" -gt 128 ] \
  || LC_ALL=C grep -q '[^!-~]' <<< "$ask_token"; }; then
  echo "ask token must be 1 to 128 printable ASCII bytes, no spaces" >&2; exit 1
fi
# VA-T3: the range of e1003_core::ask::stop_rule::silence_ms.
if [ -n "$ask_silence_ms" ] && { ! [[ "$ask_silence_ms" =~ ^[0-9]{3,4}$ ]] \
  || [ "$((10#$ask_silence_ms))" -lt 600 ] || [ "$((10#$ask_silence_ms))" -gt 2000 ]; }; then
  echo "ask silence must be a number of ms from 600 to 2000" >&2; exit 1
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
  if [ -n "$ask_token" ]; then echo "ask_token,data,string,$(quote "$ask_token")"; fi
  if [ -n "$ask_silence_ms" ]; then echo "ask_silence_ms,data,u32,$((10#$ask_silence_ms))"; fi
} > "$tmp/nvs.csv"

# The output of the generator can hold values. Do not show it.
if ! python3 -m esp_idf_nvs_partition_gen generate "$tmp/nvs.csv" "$tmp/nvs.bin" "$NVS_SIZE" > /dev/null 2>&1; then
  echo "the NVS generator failed (python3 -m esp_idf_nvs_partition_gen)" >&2
  exit 1
fi

if [ -n "$out" ]; then
  cp "$tmp/nvs.bin" "$out"
  chmod 600 "$out"
  echo "NVS image written to $out (not flashed)"
  exit 0
fi
espflash write-bin "${port[@]}" "$NVS_OFFSET" "$tmp/nvs.bin"
echo "NVS written at $NVS_OFFSET. Reset the device."
