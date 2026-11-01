# Core: icons as primitives

Order: 011. Size: M.

Labels: `needs-validation`, `priority: high`

Blocked by #9

## Tool versions
Versions: stable Rust 1.99.1, edition 2024, embedded-graphics 0.8.2, embedded-graphics-core 0.4.0, image 0.25 (sim only).

## Task
Module `icons`: heart (M), star (A), triangle mark (T, planned), Wi-Fi bars 0-4, offline slash, stale (clock with !), battery with level, arrows ‹ ›, back ←, info ⓘ, close ✕, card, clock, check ✓, warning !, hand in ring with progress 0-100 %. Each `fn draw(fb, origin, size, style)`. Sizes from mockup v6 (88x88 buttons, 64 status).

## Acceptance criteria
- [ ] One snapshot sheet with all icons at 2 sizes.

## Test plan
- Snapshot + bounds unit tests.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
