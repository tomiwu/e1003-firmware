# ADR 0006: Fonts pre-rendered, icons as primitives
Status: Proposed. Date: 2026-11-01.
## Decision
- Fonts: DM Sans and IBM Plex Serif (SIL OFL 1.1), TTF files in `assets/fonts/` with OFL text. A host tool (`xtask fonts` or build.rs with fontdue 0.9.5) makes a 4-bit glyph atlas for fixed sizes and a fixed charset (ASCII, Polish letters, „ ” – — ° ✓ ›  ‹ « »). Output is a Rust source/binary blob included in `e1003-core`. Generated output is committed, so the device build needs no fontdue.
- Text renderer in core: kerning-free advance, alignment (left, centre, right), ellipsis cut to a width.
- Icons: drawn with embedded-graphics primitives (lines, circles, polygons), as ESPHome `status_icons.h` does today: heart (M), star (A), Wi-Fi bars, offline slash, stale, battery, arrows, info, close, back, card, clock, check, warning, hand-in-ring. No icon font in the first release.
## Consequences
Deterministic pixels for snapshots. Atlas size measured in issue 010; budget < 1 MiB.
