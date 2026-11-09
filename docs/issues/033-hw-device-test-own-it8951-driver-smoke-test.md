# Device test: own IT8951 driver smoke test

Order: 033. Size: S.

Labels: `hardware`, `priority: critical`

Blocked by #7
Blocked by #18
Blocked by #26

## Tool versions
espflash 4.7.0 on Tomasz's Mac. Image from issue 018 (display bring-up with the own `it8951-driver`).

## Task
First real-device check of the own IT8951 driver (issues 002-007). The bot puts the test in the device queue (`/workspace/contracts/device-queue.md`) and waits for a slot. The bot never flashes or updates the device by itself.
1. Init: power on (EN, ITE_EN), reset, SYS_RUN, read device info. Log shows panel 1872x1404, the LUT version string and the image buffer address.
2. VCOM read: log shows the VCOM value. Do not write VCOM.
3. Full GC16 test pattern: 16 grey bars (left = black) and the orientation arrow top-left. Photo of the full screen.
4. Partial GL16: update one 400x200 area. Photo. The rest of the screen does not change.
5. Log the time of each step (ms) and any busy or LUT timeout.

## Acceptance criteria
- [ ] Steps 1-5 pass. Photos and log lines pasted on the issue.
- [ ] No timeout error in the log.
- [ ] After the test, the device runs the image that the slot owner expects (restore if necessary).

## Test plan
- Checklist above.

## Rules
- No personal data. Invented test data only.
- Hardware issue: not for the Sandcastle loop. One device test at a time, only in a slot from the device queue.
