# HW: OTA update and rollback test

Order: 032. Size: S.

Labels: `hardware`, `priority: high`

Blocked by #25
Blocked by #26

## Tool versions
espflash 4.7.0 (only for recovery). OTA host from PRD open item 6.

## Task
Device test of issue 025 (review finding 8). The bot puts the test in the device queue (`/workspace/contracts/device-queue.md`) and waits for a slot. Tomasz or the slot owner does the physical steps.
1. Publish a good image with a correct manifest. Long-press Refresh. The device downloads, checks SHA-256, reboots into the other slot and shows the calendar. Log shows the new version and the running slot.
2. Publish an image with a wrong SHA-256 in the manifest. The device aborts and stays on the current slot.
3. Publish an image that does not mark itself valid (test build that fails the first cycle). The bootloader rolls back to the previous slot after the reboot.

## Acceptance criteria
- [ ] Steps 1-3 pass. Log lines pasted on the issue (no LAN addresses, no tokens).
- [ ] Device runs the good image at the end.

## Test plan
- Checklist above.

## Rules
- No personal data. Invented test data only.
- Hardware issue: not for the Sandcastle loop. One device test at a time, only in a slot from the device queue.
