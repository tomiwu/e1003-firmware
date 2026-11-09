# Firmware: Wi-Fi STA and NVS provisioning

Order: 019. Size: S.

Labels: `needs-validation`, `priority: critical`

Blocked by #18

## Tool versions
Versions: toolchain `esp` (rustc 1.97.0-nightly esp fork via espup), esp-idf-svc 0.53.0, ESP-IDF v5.5.x, target xtensa-esp32s3-espidf, espflash 4.7.0, ldproxy latest.

## Task
Wi-Fi STA with credentials from NVS namespace `e1003` keys `wifi_ssid`, `wifi_pass`. Timeout 15 s, then offline mode. RSSI to status. `fw/provision/`: host script or `espflash`-based NVS image generator (`nvs_partition_gen.py` from ESP-IDF 5.5) so tomiwu writes credentials on the Mac. Never log SSID/password.

## Acceptance criteria
- [ ] Offline path tested on host through core state.
- [ ] Doc `docs/provisioning.md`.

## Test plan
- Device test in HW 030.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
