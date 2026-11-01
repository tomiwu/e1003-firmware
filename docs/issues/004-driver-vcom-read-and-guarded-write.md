# Driver: VCOM read and guarded write

Order: 004. Size: S.

Labels: `needs-validation`, `priority: high`

Blocked by #3

## Tool versions
Versions: stable Rust 1.99.1 (host), edition 2024, embedded-hal 1.0.0, embedded-hal-mock 0.11.1 (dev), proptest 1.x (dev).

## Task
`vcom_read() -> u16` (cmd 0x0039, arg 0x0000). `vcom_write(mv, Confirm)` (0x0039, 0x0001, value) only with a `Confirm::Yes` token type; after write, read back and return `VcomMismatch{wrote,read}` if different. `temp_force(c)` (0x0040, 0x0001, value). No write in `init()` (ADR 0002, research 13.3).

## Acceptance criteria
- [ ] init never writes VCOM (test).
- [ ] Mismatch returns error.

## Test plan
- Golden sequences; mock read-back mismatch case.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
