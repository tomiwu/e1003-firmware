# HW: device smoke test after each UI merge (recurring)

Order: 030. Size: S.

Labels: `hardware`, `needs-validation`, `priority: high`

Blocked by #26

## Tool versions
None (physical test).

## Task
After each merge that changes UI or fw: flash (USB or OTA), photo of full screen, compare with snapshot PNG, tap each touch zone, press each button, wait for deep sleep and timer wake, check offline (Wi-Fi off) and stale icons. Tick items in PRD section 13 parity list.

## Acceptance criteria
- [ ] Checklist done per merge, result comment on the PR.

## Test plan
- Checklist.

## Rules
- No personal data. Invented test data only.
- Hardware issue: tomiwu does the physical steps. Not for the Sandcastle loop. Never read the terminal; tomiwu pastes results.
