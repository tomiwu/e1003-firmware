# Core: Gray4 double framebuffer and damage regions

Order: 008. Size: M.

Labels: `needs-validation`, `priority: critical`

Blocked by #1

## Tool versions
Versions: stable Rust 1.99.1, edition 2024, embedded-graphics 0.8.2, embedded-graphics-core 0.4.0, image 0.25 (sim only).

## Task
`FrameBuffer` (1872x1404, 4bpp, 936 B/row, left pixel high nibble) implementing embedded-graphics `DrawTarget<Color=Gray4>` and `OriginDimensions`. Constructor takes a `&mut [u8]` or Box (alloc) so fw can place it in PSRAM. `Frames{front,back}`; `damage(&front,&back) -> Vec<Area>` merges rows into rectangles, x aligned down/up to 4, max N rectangles then bounding box. `commit()` copies back to front for given areas.

## Acceptance criteria
- [ ] Draw outside bounds is clipped, no panic.
- [ ] Damage tests: none, one pixel, two far areas, full screen.

## Test plan
- Unit tests + proptest (damage covers all changed pixels).

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
