# Driver: display modes and display area

Order: 006. Size: S.

Labels: `needs-validation`, `priority: critical`

Blocked by #5

## Tool versions
Versions: stable Rust 1.99.1 (host), edition 2024, embedded-hal 1.0.0, embedded-hal-mock 0.11.1 (dev), proptest 1.x (dev).

## Task
`Mode` newtype u16 with consts INIT=0, DU=1, GC16=2, GL16=3, GLR16=4, GLD16=5, A2=6, DU4=7 (10.3 inch LUT M841). `display_area(area, mode)` cmd 0x0034 (x,y,w,h,mode). `display_buf_area(area, mode, addr)` cmd 0x0037. `refresh(area, src, mode)` = load_area + display_area.

## Acceptance criteria
- [ ] Golden sequences per mode.
- [ ] Mode from unknown u16 allowed (no panic).

## Test plan
- Unit tests.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
