# Driver: busy and LUT timeouts, power-down sequence

Order: 007. Size: S.

Labels: `needs-validation`, `priority: high`

Blocked by #6

## Tool versions
Versions: stable Rust 1.99.1 (host), edition 2024, embedded-hal 1.0.0, embedded-hal-mock 0.11.1 (dev), proptest 1.x (dev).

## Task
Configurable `Timeouts{hrdy_ms:3000, lut_ms:30000, poll_ms:10}`. `wait_display_done()` polls LUTAFSR until 0 or `LutBusyTimeout`. `finish()` = wait_display_done + sleep. Driver docs (rustdoc) with an example using the mock. README in the crate with the command table and sources.

## Acceptance criteria
- [ ] Each stage has its own timeout error.
- [ ] Docs build without warnings (`cargo doc -D warnings`).

## Test plan
- Mock with LUT busy forever -> error after timeout (fake delay counts time).

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
