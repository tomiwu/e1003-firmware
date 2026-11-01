# HW: button and touch pin check

Order: 029. Size: S.

Labels: `hardware`, `needs-validation`, `priority: high`

Blocked by #26

## Tool versions
None (physical test).

## Task
Image logs each GPIO 3/4/5 press, touch raw and mapped x,y at 4 corners, and if GT911 INT wakes from deep sleep. Tomasz presses each button and taps 4 corners.

## Acceptance criteria
- [ ] Left/right buttons recorded.
- [ ] Touch mirror decided.
- [ ] Touch wake: yes/no.

## Test plan
- Log lines pasted by Tomasz.

## Rules
- No personal data. Invented test data only.
- Hardware issue: Tomasz does the physical steps. Not for the Sandcastle loop. Never read the terminal; Tomasz pastes results.
