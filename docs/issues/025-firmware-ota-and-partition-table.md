# Firmware: OTA and partition table

Order: 025. Size: M.

Labels: `needs-validation`, `priority: high`

Blocked by #21

## Tool versions
Versions: toolchain `esp` (rustc 1.97.0-nightly esp fork via espup), esp-idf-svc 0.53.0, ESP-IDF v5.5.x, target xtensa-esp32s3-espidf, espflash 4.7.0, ldproxy latest.

## Task
`partitions.csv` per ADR 0007: the 16 MiB table is the default (ota_0 6M, ota_1 6M, storage 3968K). Add the 32 MiB table as `partitions-32mb.csv`, not used by default; use it only after the hardware read in HW 026. OTA pull once per day and on long Refresh press: GET `<ota_base>/e1003-fw.json` {version,size,sha256} with Bearer token (NVS `ota_base`, `ota_token`), stream to next slot with `EspOta`, verify SHA-256, reboot. Rollback: mark valid after one good cycle. Manifest parser + version compare in core with tests. `xtask release` makes `.bin` + manifest.

## Acceptance criteria
- [ ] Manifest parse tests.
- [ ] Bad sha -> abort, stay on current slot.

## Test plan
- HW test after OTA host exists (open item 6).

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
