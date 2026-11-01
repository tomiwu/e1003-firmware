# ADR 0001: Firmware stack std + esp-idf-svc
Status: Proposed (veto allowed). Date: 2026-11-01.
## Context
Two Rust stacks exist for ESP32-S3: esp-hal 1.2.2 (no_std; Wi-Fi in esp-radio is beta) and esp-idf-svc 0.53.0 (std on ESP-IDF v5.5.x). The firmware needs Wi-Fi, HTTP, SNTP, OTA with rollback, NVS and deep sleep.
## Decision
The binary crate `e1003-fw` uses std + esp-idf-svc 0.53.0 on ESP-IDF v5.5.x, target `xtensa-esp32s3-espidf`, toolchain `esp` (installed with espup). Driver and core stay no_std and use embedded-hal 1.0 traits only.
## Consequences
- Mature Wi-Fi, TLS, OTA, sleep. Proven on E1003 by andymac4182/reterminal-e1003-rs.
- Bigger image and slower CI build (ESP-IDF download). We cache it in the container image.
- A later move to esp-hal changes only `e1003-fw`.
