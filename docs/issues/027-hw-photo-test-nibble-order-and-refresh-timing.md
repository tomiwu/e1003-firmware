# HW: photo test, nibble order and refresh timing

Order: 027. Size: S.

Labels: `hardware`, `needs-validation`, `priority: critical`

Blocked by #26

## Tool versions
espflash 4.7.0.

## Task
tomiwu photographs: grey bars (16 steps, left = black), orientation marker (arrow top-left), mode table run (INIT, DU, GC16, GL16, DU4 on full screen and 400x200 area). Bot reads the timing log. Then 50 GL16 partials + photo for ghosting. Result fills research section 6 and may change N in ADR 0004.

## Acceptance criteria
- [ ] Photos sent in chat.
- [ ] Timing table in docs/measurements.md.

## Test plan
- Checklist above.

## Rules
- No personal data. Invented test data only.
- Hardware issue: tomiwu does the physical steps. Not for the Sandcastle loop. Never read the terminal; tomiwu pastes results.
