# Core: idle activity dot

Order: 037. Size: S.

Labels: `priority: medium`

Blocked by #12
Blocked by #13

## Tool versions
Versions: stable Rust 1.99.1 (host), edition 2024.

## Task
Parity row 26 of `docs/MIGRATION-GATES.md` (ESPHome `idle_dot.h`). While the device is awake after a touch or a button press, a small dot shows that the device is active. When the idle time ends (120 s, then deep sleep), the dot goes away.
In `e1003-core`, add a pure function that gives the dot state from the time since the last input and the idle limit, and draw the dot per UI spec v6 (position and size from the spec). The dot is a small damage region (DU refresh), not a full redraw. The dot is not part of the app state hash (issue 017), so it does not cause a full refresh.
Add `e1003-sim` snapshots: dot on, dot off.

## Acceptance criteria
- [ ] State tests: 0 s, 119 s, 120 s, no input since boot.
- [ ] Damage test: the dot area is the only damage region.
- [ ] Golden PNG snapshots for the 2 states, from invented fixtures with the `_note` marker.
- [ ] No unwrap/panic (clippy deny). Line coverage >= 80 %.

## Test plan
- Host unit tests in `e1003-core`. Snapshot tests in `e1003-sim`.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
