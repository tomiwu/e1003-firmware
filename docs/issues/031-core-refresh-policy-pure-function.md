# Core: refresh policy pure function (host-tested)

Order: 031. Size: M.

Labels: `priority: critical`

Blocked by #8
Blocked by #17

## Tool versions
Versions: stable Rust 1.99.1 (host), edition 2024, proptest 1.x (dev).

## Task
In `e1003-core`, add the module `refresh_policy` (ADR 0004, test decisions section 12.1). It is a pure function with no I/O:
`refresh_plan(damage: &[Area], counters: &RefreshCounters, reason: RefreshReason, now: LocalTime) -> RefreshPlan`.
Rules:
- Button or touch press: DU on the damaged areas.
- View change: GL16 partial on the damaged areas.
- Every 10th partial refresh: one full GC16. Reset the partial counter.
- Month change or new data: full GC16.
- First refresh after 03:00 local time on a new day: INIT, then full GC16.
- Same app state hash as the last frame: empty plan (no refresh).
`RefreshCounters` is a plain value (partials since full, last full day). The function returns the new counters in the plan. The firmware stores them (issue 024).
Review finding 2 (docs/REVIEW-architecture.md) requested this issue. Issue 024 keeps only the firmware integration.

## Acceptance criteria
- [ ] One table test for each rule above.
- [ ] Edge tests: 02:59 vs 03:00, day change at midnight, counter at 9 and 10.
- [ ] proptest: the plan never has more than 9 partials in a row without a full GC16.
- [ ] No unwrap/panic (clippy deny). Line coverage of the module >= 80 %.

## Test plan
- Host unit tests and proptest in `e1003-core`.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
