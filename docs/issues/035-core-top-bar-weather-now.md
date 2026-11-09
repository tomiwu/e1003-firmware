# Core: top bar current weather from weather.now

Order: 035. Size: S.

Labels: `priority: high`

Blocked by #12
Blocked by #13

## Tool versions
Versions: stable Rust 1.99.1 (host), edition 2024.

## Task
Parity row 4 of `docs/MIGRATION-GATES.md`. Add the optional contract field `weather.now` to the typed model (issue 012): WMO weather code and temperature in degrees Celsius (integer). Unknown fields stay ignored.
In `e1003-core`, draw the current weather in the top bar per UI spec v6: one weather icon from the WMO code (icons as primitives, issue 011) and the temperature (for example `-3°`). When `weather.now` is missing, draw nothing in that place. Do not move other top-bar items.
Add an `e1003-sim` snapshot for: sun, cloud, rain, snow, missing field.

## Acceptance criteria
- [ ] Parser tests: field present, missing, unknown WMO code (fallback icon), negative temperature.
- [ ] Map test: each WMO code group gives the correct icon.
- [ ] Golden PNG snapshots for the 5 states, from invented fixtures with the `_note` marker.
- [ ] No unwrap/panic (clippy deny). Line coverage >= 80 %.

## Test plan
- Host unit tests in `e1003-core`. Snapshot tests in `e1003-sim`.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
