# Core: day list with pages

Order: 014. Size: M.

Labels: `needs-validation`, `priority: critical`

Blocked by #13

## Tool versions
Versions: stable Rust 1.99.1, edition 2024, embedded-graphics 0.8.2, embedded-graphics-core 0.4.0, image 0.25 (sim only).

## Task
Day list in the right column top (60 %): all-day line first, then events: child mark, start bold, end small, title (ellipsis), location small. Current event highlight (grey fill + left bar) from `now`. Pager when more rows than fit: page dots, ‹ › hit areas. `day_list_hit`.

## Acceptance criteria
- [ ] Snapshots: 0, 3, 12 events, current event, long titles.
- [ ] Paging unit tests.

## Test plan
- Unit + snapshot.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
