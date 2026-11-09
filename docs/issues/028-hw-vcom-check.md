# HW: VCOM check

Order: 028. Size: S.

Labels: `hardware`, `needs-validation`, `priority: high`

Blocked by #26

## Tool versions
None (physical test).

## Task
tomiwu reads the VCOM value printed on the panel FPC if it is visible without opening the case (do not open the case). Compare with controller value from the 026 log. Write only if they differ AND tomiwu confirms.

## Acceptance criteria
- [ ] Value recorded in docs/measurements.md.

## Test plan
- Photo/text from tomiwu.

## Rules
- No personal data. Invented test data only.
- Hardware issue: tomiwu does the physical steps. Not for the Sandcastle loop. Never read the terminal; tomiwu pastes results.
