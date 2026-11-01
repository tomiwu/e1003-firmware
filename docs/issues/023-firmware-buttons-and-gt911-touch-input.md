# Firmware: buttons and GT911 touch input

Order: 023. Size: M.

Labels: `needs-validation`, `priority: high`

Blocked by #22
Blocked by #13
Blocked by #14

## Tool versions
Versions: toolchain `esp` (rustc 1.97.0-nightly esp fork via espup), esp-idf-svc 0.53.0, ESP-IDF v5.5.x, target xtensa-esp32s3-espidf, espflash 4.7.0, ldproxy latest. gt911 0.3.0 or own minimal reader (prefer own, I2C 0x5D, INT 2, RST 48).

## Task
Buttons GPIO3 Refresh (fetch now), GPIO4 (reset view to today + fetch), GPIO5 (TBD by HW 029). Touch: read points, apply mirror per HW 029, debounce, one tap queued during refresh, handled after if age < limit (touch_flow rules in core as pure state machine). Pressed button inverted, back after 3 s.

## Acceptance criteria
- [ ] Touch flow state machine tests in core.
- [ ] Hit-tests route to grid/day list/slot.

## Test plan
- Unit + HW 030.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
