# Core: data contract model and typed parser

Order: 012. Size: M.

Labels: `needs-validation`, `priority: critical`

Blocked by #1

## Tool versions
Versions: serde 1.0.x (no default features, derive, alloc), serde_json 1.0.x (alloc).

## Task
Types: `Month{year,month}`, `Event{date,start,end,all_day,title,child:Child,location}`, `Child{M,A,T,Other}`, `Data{v,month,events,stale,widgets:Option<Widgets>}`. Ignore unknown fields. `v` missing = 1; `v` > 1 gives `ContractError::Version`. Body > 16384 B rejected. Validate: date in month, HH:MM ranges, title 1-120 chars. `widgets` parsed per block; a bad block becomes `None` and a warning count. Copy INVENTED fixtures: valid (month with events, empty month, all-day, multi-day, stale) and invalid (bad month, bad time, too big).

## Acceptance criteria
- [ ] All valid fixtures parse; all invalid give typed errors.
- [ ] Unknown field test.
- [ ] No unwrap in code.

## Test plan
- Unit tests, proptest round-trip.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
