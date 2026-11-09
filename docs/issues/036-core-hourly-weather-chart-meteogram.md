# Core: hourly weather chart (meteogram) from weather.hourly

Order: 036. Size: M.

Labels: `priority: high`

Blocked by #12
Blocked by #13
Blocked by #15

## Tool versions
Versions: stable Rust 1.99.1 (host), edition 2024, proptest 1.x (dev).

## Task
Parity row 9 of `docs/MIGRATION-GATES.md`. Kalendarz Rodzinny needs this view for the migration.
Add the optional contract field `weather.hourly` to the typed model (issue 012): a list of hours with local time string `HH:MM`, temperature (degrees Celsius), precipitation (mm) and WMO code. Limit: 48 entries; ignore extra entries.
In `e1003-core`, draw the meteogram in the info slot (1120x500) per UI spec v6: temperature line, precipitation bars, hour labels, weather icons at a fixed step, min and max labels. Scale the axes from the data. The info slot priority (issue 015) uses this view as the last fallback when `weather.hourly` has data.
Add `e1003-sim` snapshots: normal day, all-negative temperatures, no rain, heavy rain, 1 entry, empty list (slot falls back to the next view).

## Acceptance criteria
- [ ] Parser tests: present, missing, more than 48 entries, bad time string (entry skipped).
- [ ] Scale tests: min equal to max, negative values, zero precipitation.
- [ ] proptest: every drawn point is inside the slot rectangle.
- [ ] Golden PNG snapshots for the 6 states, from invented fixtures with the `_note` marker.
- [ ] No unwrap/panic (clippy deny). Line coverage >= 80 %.

## Test plan
- Host unit tests and proptest in `e1003-core`. Snapshot tests in `e1003-sim`.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
