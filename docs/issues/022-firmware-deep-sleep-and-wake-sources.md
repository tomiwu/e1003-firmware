# Firmware: deep sleep and wake sources

Order: 022. Size: S.

Labels: `needs-validation`, `priority: critical`

Blocked by #18
Blocked by #20

## Tool versions
Versions: toolchain `esp` (rustc 1.97.0-nightly esp fork via espup), esp-idf-svc 0.53.0, ESP-IDF v5.5.x, target xtensa-esp32s3-espidf, espflash 4.7.0, ldproxy latest.

## Task
Wake causes: timer 30 min, EXT1 ANY_LOW on GPIO3 and GPIO4 (GPIO5 after HW 029). RTC memory struct: shown hash, partials since full, last full date. Idle 120 s after last input, then `gpio_deep_sleep_hold_en`, controller sleep, EN off, deep sleep. Boot path: show cache if hash differs, skip draw if equal.

## Acceptance criteria
- [ ] Pure decision fn `boot_plan` in core with tests (mirror of boot_cache rules).
- [ ] Power-down order documented.

## Test plan
- Unit + HW 030.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
