# Sim: PNG snapshot harness

Order: 009. Size: S.

Labels: `needs-validation`, `priority: critical`

Blocked by #8

## Tool versions
Versions: stable Rust 1.99.1, edition 2024, embedded-graphics 0.8.2, embedded-graphics-core 0.4.0, image 0.25 (sim only). insta 1.x optional; own byte diff preferred.

## Task
`e1003-sim`: `render_png(&FrameBuffer) -> Vec<u8>` (8-bit grey PNG, value = n*17). `assert_snapshot(name, fb)`: compare with `crates/e1003-sim/snapshots/<name>.png`; on mismatch write `<name>.diff.png` (red changed pixels) and fail; `UPDATE_SNAPSHOTS=1` writes the golden. First snapshot: 16 grey bars test pattern (also used in HW 027).

## Acceptance criteria
- [ ] Snapshot of grey bars committed.
- [ ] Mismatch writes diff file (test).

## Test plan
- cargo test -p e1003-sim.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
