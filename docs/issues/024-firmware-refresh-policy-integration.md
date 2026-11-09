# Firmware: refresh policy integration

Order: 024. Size: M.

Labels: `needs-validation`, `priority: critical`

Blocked by #17
Blocked by #22
Blocked by #31

## Tool versions
Versions: toolchain `esp` (rustc 1.97.0-nightly esp fork via espup), esp-idf-svc 0.53.0, ESP-IDF v5.5.x, target xtensa-esp32s3-espidf, espflash 4.7.0, ldproxy latest.

## Task
Use the core function `refresh_plan` from issue 031 (ADR 0004). Do not add policy rules in `e1003-fw`. fw applies the plan with the driver, then `finish()`, commits frames, updates counters in RTC memory.

## Acceptance criteria
- [ ] Policy rules stay in core (issue 031).
- [ ] fw uses only the plan, no ad-hoc modes.

## Test plan
- Unit + HW 027 ghosting check.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
