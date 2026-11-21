# Provisioning: Wi-Fi credentials

The firmware reads the Wi-Fi credentials from NVS (issue 019). Nothing secret is in the
repository or in the firmware image.

| NVS namespace | Key | Type | Value |
|---|---|---|---|
| `e1003` | `wifi_ssid` | string | network name, 1 to 32 bytes |
| `e1003` | `wifi_pass` | string | WPA2 password, 8 to 63 bytes; empty for an open network |
| `e1003` | `server_url` | string | Data server base URL, `http://<host>:<port>`, at most 128 bytes (issue 021) |
| `e1003` | `ota_base` | string | OTA base URL, `http://<host>:<port>/<path>`, at most 128 bytes; optional (issue 025, see `docs/ota.md`) |
| `e1003` | `ota_token` | string | OTA Bearer token, 1 to 128 printable ASCII bytes; optional, never logged (issue 025) |
| `e1003` | `ask_token` | string | Bearer token of `POST <server_url>/ask`, 1 to 128 printable ASCII bytes; optional, never logged (issue 288) |
| `e1003` | `ask_silence_ms` | u32 | Silence stop of the voice ask, 600 to 2000 ms; optional, default 1000 (VA-T3) |

## Write the credentials (Mac)

1. Install the tools once:
   ```sh
   pip3 install esp-idf-nvs-partition-gen
   cargo install espflash@4.7.0
   ```
2. Connect the reTerminal E1003 with USB-C.
3. Run from the repository root:
   ```sh
   fw/provision/make-nvs.sh --port /dev/cu.usbmodemXXXX
   ```
   Type the SSID and the password at the prompts. The password is not shown and does not
   go into the shell history.
4. Reset the device. The boot log shows `wifi connected, rssi -NN dBm`.

`--dry-run nvs.bin` makes the image without flashing it.

## What the firmware does

- No credentials, bad credentials, a driver error, or no connection and IP address in
  15 s: offline mode. The screen shows the cached data and the offline icon.
- The log never contains the SSID or the password. It contains only the outcome and the
  RSSI.

## Data fetch and cache (issue 021)

After Wi-Fi and the clock, the firmware GETs `<server_url>/data.json?month=YYYY-MM` (10 s
timeout, body at most 16384 B), checks it with the core contract parser and saves it as one NVS
blob (namespace `cache`, key `data`) in the `storage` partition. The partition must have type
`data, nvs` (issue 025 writes the table). Without that partition, the fetch works but nothing is
cached. A connection error or timeout shows the offline icon; a bad status or bad JSON keeps
the old cache.

## Notes

- The image replaces the whole `nvs` partition (offset `0x9000`, size `0x6000`,
  ADR 0007). The Wi-Fi driver writes its calibration data again on the next boot.
- Later settings (server URL, issue 021) go into the same namespace. The script then gets
  more keys.
