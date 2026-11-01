# Core: font atlas and text renderer

Order: 010. Size: M (generated atlas excluded).

Labels: `needs-validation`, `priority: critical`

Blocked by #9

## Tool versions
Versions: stable Rust 1.99.1, edition 2024, embedded-graphics 0.8.2, embedded-graphics-core 0.4.0, image 0.25 (sim only). fontdue 0.9.5 (xtask only).

## Task
Add DM Sans and IBM Plex Serif TTF + OFL.txt in `assets/fonts/`. `xtask fonts`: rasterise sizes from `layout` constants (start: 28, 36, 44, 52, 64, 96 px; serif 44, 64) for charset ASCII + ąćęłńóśźżĄĆĘŁŃÓŚŹŻ „ ” – — ° ✓ ‹ › « ». Output 4-bit coverage atlas + metrics as `include_bytes!` blob + generated Rust table. Text API: `draw_text(fb, font, pos, align, colour, text)`, `measure`, `fit_ellipsis(text, max_w)`. Missing glyph = box glyph (no panic). Report atlas size in PR.

## Acceptance criteria
- [ ] Snapshot with Polish sample text (invented: "Zażółć gęślą jaźń").
- [ ] Atlas < 1 MiB.
- [ ] Ellipsis tests.

## Test plan
- Unit + snapshot.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
