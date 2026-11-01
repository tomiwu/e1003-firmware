# Firmware: SNTP and PCF8563 RTC

Order: 020. Size: S.

Labels: `needs-validation`, `priority: high`

Blocked by #19

## Tool versions
Versions: toolchain `esp` (rustc 1.97.0-nightly esp fork via espup), esp-idf-svc 0.53.0, ESP-IDF v5.5.x, target xtensa-esp32s3-espidf, espflash 4.7.0, ldproxy latest.

## Task
Own small PCF8563 module (I2C 0x51, embedded-hal I2c): read/write time, VL flag = invalid. Boot: read RTC; after Wi-Fi: SNTP (pool.ntp.org), TZ `CET-1CEST,M3.5.0,M10.5.0/3`, write RTC. BCD conversion in core-like pure functions with tests (host test inside a `no_std` helper module in core).

## Acceptance criteria
- [ ] BCD and VL tests on host.
- [ ] Time invalid -> no cache use (as boot_cache).

## Test plan
- Unit tests.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
