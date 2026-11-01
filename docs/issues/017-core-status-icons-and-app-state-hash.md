# Core: status icons and app state hash

Order: 017. Size: S.

Labels: `needs-validation`, `priority: high`

Blocked by #11
Blocked by #12

## Tool versions
Versions: stable Rust 1.99.1, edition 2024, embedded-graphics 0.8.2, embedded-graphics-core 0.4.0, image 0.25 (sim only).

## Task
Status bar: Wi-Fi bars from RSSI, offline, stale, battery percent from voltage (curve as ESPHome `battery_percent`, re-implemented), low battery < 20 %. `AppState` (month, selected day, page, data hash, icons) and `state_hash()` (FNV-1a 64, battery excluded, as boot_cache rule).

## Acceptance criteria
- [ ] Battery curve table test.
- [ ] Hash changes on each field except battery.

## Test plan
- Unit + snapshot.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
