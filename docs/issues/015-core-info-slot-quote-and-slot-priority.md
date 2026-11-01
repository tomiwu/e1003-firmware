# Core: info slot (quote and slot priority)

Order: 015. Size: M.

Labels: `needs-validation`, `priority: high`

Blocked by #14

## Tool versions
Versions: stable Rust 1.99.1, edition 2024, embedded-graphics 0.8.2, embedded-graphics-core 0.4.0, image 0.25 (sim only).

## Task
Slot 1120x500 at x716-1836, y888-1388, 4 px line above. Never empty. Priority: payment due/overdue > payments in 7 days > quote > weather (temporary) (v6 slot rules). This issue: priority function (pure, tested), quote view (serif bold, Polish quotes, author, ⓘ opens bio, ✕ closes), fallback view when no widgets (date + empty state icon). Payment views come in issue 016.

## Acceptance criteria
- [ ] Priority table test.
- [ ] Snapshots: quote, bio, fallback.

## Test plan
- Unit + snapshot.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
