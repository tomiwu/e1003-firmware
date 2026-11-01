# Core: month grid

Order: 013. Size: M.

Labels: `needs-validation`, `priority: critical`

Blocked by #10
Blocked by #11
Blocked by #12

## Tool versions
Versions: stable Rust 1.99.1, edition 2024, embedded-graphics 0.8.2, embedded-graphics-core 0.4.0, image 0.25 (sim only).

## Task
Calendar maths (days in month, Monday-first weekday, ISO). `MonthGridView` from Data + today + selected day: header month name (Polish, serif), ‹ › buttons, weekday row P W Ś C P S N, 6x7 cells, today black circle, selected frame, weekend grey, child marks per day (heart/star/triangle), "today" button. Geometry constants in `layout.rs` (from mockup v6). Hit-test function `grid_hit(x,y) -> Option<GridTarget>`.

## Acceptance criteria
- [ ] Snapshots: invented month with events, empty month, leap February, month starting Sunday.
- [ ] Hit-test unit tests.

## Test plan
- Unit + snapshot.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
