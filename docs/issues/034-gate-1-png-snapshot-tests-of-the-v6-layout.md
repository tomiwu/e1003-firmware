# Gate 1: PNG snapshot tests of the v6 layout with invented fixtures

Order: 034. Size: M.

Labels: `priority: high`

Blocked by #9
Blocked by #13
Blocked by #14
Blocked by #15
Blocked by #16
Blocked by #17

## Tool versions
Versions: stable Rust 1.99.1 (host), edition 2024. `e1003-sim` from issue 009.

## Task
`e1003-sim` renders the full screen (1872x1404, 16 grey levels) from invented fixtures, one fixture for each v6 screen state: default without payment, pending QR, payment preview, weather in slot, slot states with 6 events, bio in slot, payment list, other day selected, payment QR.
Fixtures use invented data only: invented events, invented titles, no real names, no real places, no real amounts, no real bank data. Each fixture has the `_note` marker for invented data.
Commit the golden PNGs. The snapshot test fails when a rendered PNG is different from its golden PNG.
Compare the layout against the UI spec v6 of the bot Ocena UI Kalendarza (on the box: `/workspace/ui-review/widgets-v6/`, read-only, not in this repo). Write the result of the comparison per state in `docs/gate-1.md` (match, or the difference and the reason). Do not copy files from the spec folder into the repo.

## Acceptance criteria
- [ ] One golden PNG for each state above, rendered by `e1003-sim` from invented fixtures.
- [ ] `cargo test` runs the snapshot comparison and fails on a pixel difference.
- [ ] `docs/gate-1.md` has one row for each state with the v6 comparison result.
- [ ] `scripts/privacy-scan.sh` passes. No real names or real data in fixtures or PNGs.

## Test plan
- Host snapshot tests in `e1003-sim`.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
